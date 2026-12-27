// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! C interface shared by the macOS app (static library) and the web app (WebAssembly).
use crate::build::{self, *};
use crate::export::{self, json_str, Options};
use crate::images::*;
use std::fmt::Write;
use std::sync::Arc;

pub struct Doc { scene: Scene, json: Vec<u8>, prepared: Vec<Prepared>, out: Vec<(String, Vec<u8>)>, cache: Cache }

#[no_mangle]
pub extern "C" fn ml_alloc(n: usize) -> *mut u8 { let mut v = Vec::<u8>::with_capacity(n.max(1)); let p = v.as_mut_ptr(); std::mem::forget(v); p }
/// # Safety: `p` must come from `ml_alloc` with the same size.
#[no_mangle]
pub unsafe extern "C" fn ml_dealloc(p: *mut u8, n: usize) { drop(Vec::from_raw_parts(p, 0, n.max(1))) }

fn slice<'a>(p: *const u8, n: usize) -> &'a [u8] { if p.is_null() || n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(p, n) } } }

/// Returns a document, or null with an error code in `err`:
/// 1 not a .max file, 2 incomplete or damaged, 3 empty scene.
#[no_mangle]
pub extern "C" fn ml_open(p: *const u8, n: usize, err: *mut i32) -> *mut Doc {
    let r = std::panic::catch_unwind(|| build::load(slice(p, n))).unwrap_or_else(|_| Err("damaged".into()));
    let code = match r {
        Ok(scene) => { let mut d = Doc { scene, json: vec![], prepared: vec![], out: vec![], cache: Cache::default() }; d.json = describe(&d.scene).into_bytes(); return Box::into_raw(Box::new(d)) }
        Err(e) => match e.as_str() { "not-ole" => 1, "empty" => 3, _ => 2 },
    };
    if !err.is_null() { unsafe { *err = code } }
    std::ptr::null_mut()
}
/// # Safety: `d` must come from `ml_open` and not be used afterwards.
#[no_mangle]
pub unsafe extern "C" fn ml_close(d: *mut Doc) { if !d.is_null() { drop(Box::from_raw(d)) } }

fn out<T>(v: &[T], n: *mut usize) -> *const T { unsafe { *n = v.len() } if v.is_empty() { std::ptr::null() } else { v.as_ptr() } }

/// UTF-8 JSON describing nodes, meshes, materials and textures.
#[no_mangle]
pub extern "C" fn ml_json(d: &Doc, n: *mut usize) -> *const u8 { out(&d.json, n) }

/// Attribute: 0 positions, 1 normals, 2 UVs, 3 colours. `n` counts floats.
#[no_mangle]
pub extern "C" fn ml_attr(d: &Doc, mesh: usize, a: i32, n: *mut usize) -> *const f32 {
    let e: &[f32] = &[];
    let Some(m) = d.scene.meshes.get(mesh) else { return out(e, n) };
    let t = &m.tri;
    out(match a { 0 => t.pos.as_flattened(), 1 => t.nrm.as_flattened(), 2 => t.uv.as_ref().map_or(e, |u| u.as_flattened()), 3 => t.col.as_ref().map_or(e, |u| u.as_flattened()), _ => e }, n)
}
#[no_mangle]
pub extern "C" fn ml_index(d: &Doc, mesh: usize, group: usize, n: *mut usize) -> *const u32 {
    out(d.scene.meshes.get(mesh).and_then(|m| m.tri.groups.get(group)).map_or(&[], |g| &g.idx[..]), n)
}
/// Supply the contents of a texture file.
#[no_mangle]
pub extern "C" fn ml_set_texture(d: &mut Doc, i: usize, p: *const u8, n: usize) {
    if let Some(s) = d.scene.images.get_mut(i) { *s = Some(slice(p, n).to_vec()); d.prepared.clear(); d.cache = Cache::default() }
}
/// Find and load the scene's textures on disk. `extra` holds newline-separated folders. Returns how many were found.
#[cfg(not(target_arch = "wasm32"))]
#[no_mangle]
pub extern "C" fn ml_find_textures(d: &mut Doc, path: *const u8, n: usize, extra: *const u8, en: usize) -> i32 {
    let p = String::from_utf8_lossy(slice(path, n)).to_string();
    let e: Vec<std::path::PathBuf> = String::from_utf8_lossy(slice(extra, en)).lines().filter(|l| !l.is_empty()).map(Into::into).collect();
    d.prepared.clear();
    d.cache = Cache::default();
    crate::locate::attach(&mut d.scene, std::path::Path::new(&p), &e) as i32
}
#[no_mangle]
pub extern "C" fn ml_has_texture(d: &Doc, i: usize) -> bool { d.scene.images.get(i).is_some_and(|i| i.is_some()) }
/// Image ready to display. Slot: 0 base (with alpha), 1 normal, 2 occlusion–roughness–metal, 3 emissive.
#[no_mangle]
pub extern "C" fn ml_image(d: &mut Doc, mat: usize, slot: i32, n: *mut usize) -> *const u8 {
    if d.prepared.is_empty() {
        let Doc { scene, prepared, cache, .. } = d;
        *prepared = scene.materials.iter().map(|m| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scene.prepare(m, cache))).unwrap_or_default()).collect();
    }
    let i: Option<&Arc<Img>> = d.prepared.get(mat).and_then(|p| match slot { 0 => p.base.as_ref(), 1 => p.normal.as_ref(), 2 => p.orm.as_ref(), _ => p.glow.as_ref() });
    out(i.map_or(&[], |i| &i.data[..]), n)
}
/// Colour factor given the textures that were found: r, g, b and whether the base image has alpha.
#[no_mangle]
pub extern "C" fn ml_factor(d: &Doc, mat: usize, o: *mut f32) {
    if let Some(m) = d.scene.materials.get(mat) { let c = d.scene.factor(m); for k in 0..3 { unsafe { *o.add(k) = c[k] as f32 } } unsafe { *o.add(3) = d.prepared.get(mat).is_some_and(|p| p.has_alpha) as u8 as f32 } }
}

/// Convert. `up`: 0 automatic, 1 Y up, 2 Z up. `flags`: 1 include hidden, 2 no textures, 4 pack several files as one ZIP.
/// `only` lists node indices when `only_n` is not zero. Returns the number of files, or a negative error.
#[no_mangle]
pub extern "C" fn ml_export(d: &mut Doc, fmt: *const u8, fmt_n: usize, stem: *const u8, stem_n: usize, unit: f64, up: i32, flags: u32, only: *const u32, only_n: usize) -> i32 {
    let (f, s) = (String::from_utf8_lossy(slice(fmt, fmt_n)).to_string(), String::from_utf8_lossy(slice(stem, stem_n)).to_string());
    let list = if only_n > 0 && !only.is_null() { Some(unsafe { std::slice::from_raw_parts(only, only_n) }.iter().map(|i| *i as usize).collect()) } else { None };
    let o = Options { unit: if unit > 0. { unit } else { 0.0254 }, y_up: match up { 1 => Some(true), 2 => Some(false), _ => None }, hidden: flags & 1 != 0, only: list, textures: flags & 2 == 0, lines: false };
    d.out.clear();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| export::export(&d.scene, &f, &s, &o))) {
        Ok(Ok(mut v)) => {
            if flags & 4 != 0 && v.len() > 1 { v = vec![(format!("{s} {}.zip", f.to_uppercase()), export::zip(&v, 1))] }
            d.out = v;
            d.out.len() as i32
        }
        Ok(Err(e)) => if e == "nothing" { -1 } else { -2 },
        Err(_) => -3,
    }
}
#[no_mangle]
pub extern "C" fn ml_out_name(d: &Doc, i: usize, n: *mut usize) -> *const u8 { out(d.out.get(i).map_or(&[], |f| f.0.as_bytes()), n) }
#[no_mangle]
pub extern "C" fn ml_out_data(d: &Doc, i: usize, n: *mut usize) -> *const u8 { out(d.out.get(i).map_or(&[], |f| &f.1[..]), n) }
#[no_mangle]
pub extern "C" fn ml_out_clear(d: &mut Doc) { d.out = vec![] }

fn f(v: f64) -> String { if v.is_finite() { format!("{}", v as f32) } else { "0".into() } }
fn list<T>(i: impl Iterator<Item = T>, g: impl Fn(T) -> String) -> String { i.map(g).collect::<Vec<_>>().join(",") }

pub fn describe(s: &Scene) -> String {
    let mut j = format!("{{\"version\":{},\"textures\":[{}],\"meshes\":[", json_str(&s.version), list(s.textures.iter(), |t| json_str(t)));
    j += &list(s.meshes.iter(), |m| format!("{{\"name\":{},\"tris\":{},\"polys\":{},\"verts\":{},\"min\":[{}],\"max\":[{}],\"mats\":[{}]}}", json_str(&m.name), m.tri.tri_count(), m.polys, m.tri.pos.len(), list(m.lo.iter(), |v| f(*v as f64)), list(m.hi.iter(), |v| f(*v as f64)), list(m.mats.iter(), |v| v.to_string())));
    j += "],\"materials\":[";
    j += &list(s.materials.iter(), |m| {
        let t = |t: &Option<crate::materials::TexRef>| t.as_ref().map_or("null".into(), |t| format!("{{\"tex\":{},\"mirror\":[{},{}],\"wrap\":[{},{}],\"amount\":{}}}", t.tex, t.mirror[0], t.mirror[1], t.wrap[0], t.wrap[1], f(t.amount)));
        format!("{{\"name\":{},\"class\":{},\"color\":[{}],\"opacity\":{},\"metallic\":{},\"roughness\":{},\"emissive\":[{}],\"twoSided\":{},\"known\":{},\"base\":{},\"normal\":{},\"bump\":{},\"alpha\":{},\"rough\":{},\"metal\":{},\"glow\":{}}}", json_str(&m.name), json_str(&m.class), list(m.color.iter(), |v| f(*v)), f(m.opacity), f(m.metallic), f(m.roughness), list(m.emissive.iter(), |v| f(*v)), m.two_sided, m.known, t(&m.base), t(&m.normal), t(&m.bump), t(&m.alpha), t(&m.rough), t(&m.metal), t(&m.glow))
    });
    j += "],\"nodes\":[";
    for (i, n) in s.nodes.iter().enumerate() {
        if i > 0 { j.push(',') }
        let kind = match n.kind { Kind::Group => "group", Kind::Mesh => "mesh", Kind::Shape => "shape", Kind::Camera => "camera", Kind::Light => "light", Kind::Helper => "helper" };
        let _ = write!(j, "{{\"name\":{},\"parent\":{},\"kind\":\"{kind}\",\"class\":{},\"layer\":{},\"hidden\":{},\"mesh\":{},\"world\":[{}],\"modifiers\":[{}],\"issues\":[{}]", json_str(&n.name), n.parent.map_or(-1, |p| p as i64), json_str(&n.class), json_str(&n.layer), n.hidden, n.mesh.map_or(-1, |p| p as i64), list(n.world.cols16().iter(), |v| f(*v)), list(n.modifiers.iter(), |v| json_str(v)), list(n.issues.iter(), |i| format!("{{\"code\":\"{}\",\"what\":{}}}", i.code, json_str(&i.what))));
        if let Some(c) = &n.camera { let _ = write!(j, ",\"camera\":{{\"hfov\":{},\"distance\":{}}}", f(c.hfov), f(c.distance)); }
        if let Some(l) = &n.light { let _ = write!(j, ",\"light\":{{\"kind\":\"{}\",\"color\":[{}],\"power\":{},\"on\":{}}}", l.kind, list(l.color.iter(), |v| f(*v)), f(l.power), l.on); }
        if n.mesh.is_none() && !n.lines.is_empty() { let _ = write!(j, ",\"lines\":[{}]", list(n.lines.iter(), |l| format!("{{\"closed\":{},\"p\":[{}]}}", l.1, list(l.0.iter().flatten(), |v| f(*v as f64))))); }
        j.push('}');
    }
    j += "]}";
    j
}
