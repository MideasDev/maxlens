// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Writers: GLB, FBX, OBJ, USDZ, STL, PLY and 3MF.
use crate::build::*;
use crate::images::*;
use crate::math::*;
use crate::mesh::Group;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;
use std::io::Write as _;
use std::sync::Arc;

#[derive(Clone)]
pub struct Options {
    /// Metres per scene unit.
    pub unit: f64,
    /// Metres per unit in OBJ and PLY, which do not say theirs. `None`: see `flat_unit`.
    pub flat: Option<f64>,
    /// `None` = whatever the format expects.
    pub y_up: Option<bool>,
    pub hidden: bool,
    /// Only these nodes (and nothing else) when present.
    pub only: Option<BTreeSet<usize>>,
    pub textures: bool,
    pub lines: bool,
}
impl Default for Options { fn default() -> Self { Options { unit: 0.0254, flat: None, y_up: None, hidden: false, only: None, textures: true, lines: false } } }

pub type Files = Vec<(String, Vec<u8>)>;

const Y_UP: Mat = Mat([[1., 0., 0., 0.], [0., 0., 1., 0.], [0., -1., 0., 0.]]);

fn json(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), c if (c as u32) < 32 => { let _ = write!(o, "\\u{:04x}", c as u32); } c => o.push(c) } }
    o.push('"');
    o
}
pub fn json_str(s: &str) -> String { json(s) }
fn num(v: f64) -> String { if !v.is_finite() { return "0".into() } let s = format!("{}", v as f32); s }
fn arr(v: &[f64]) -> String { format!("[{}]", v.iter().map(|v| num(*v)).collect::<Vec<_>>().join(",")) }

pub fn export(s: &Scene, fmt: &str, stem: &str, o: &Options) -> Result<Files, String> {
    let f = match fmt {
        "glb" => vec![(format!("{stem}.glb"), glb(s, o))],
        "fbx" => vec![(format!("{stem}.fbx"), fbx(s, stem, o))],
        "obj" => obj(s, stem, o),
        "usdz" => vec![(format!("{stem}.usdz"), usdz(s, o))],
        "stl" => vec![(format!("{stem}.stl"), stl(s, o))],
        "ply" => vec![(format!("{stem}.ply"), ply(s, o))],
        "3mf" => vec![(format!("{stem}.3mf"), tmf(s, stem, o))],
        _ => return Err("format".into()),
    };
    if !s.nodes.iter().enumerate().any(|(i, n)| n.mesh.is_some() && wanted(s, o, i)) { return Err("nothing".into()) }
    Ok(f)
}

/// Scale for OBJ and PLY. From a format that is also just numbers, or made for printing, the numbers stay
/// as they are: 20 is still 20 for whoever opens the result. The rest comes out in metres.
fn flat_unit(s: &Scene, o: &Options) -> (f64, &'static str) {
    let u = o.flat.filter(|u| *u > 0.).unwrap_or(if matches!(s.format, "stl" | "3mf" | "obj" | "ply") { o.unit } else { 1. });
    let name = [(0.001, "millimetres"), (0.01, "centimetres"), (1., "metres"), (0.0254, "inches"), (0.3048, "feet")].iter().find(|n| (n.0 / u - 1.).abs() < 1e-6).map_or("custom", |n| n.1);
    (o.unit / u, name)
}

fn wanted(s: &Scene, o: &Options, i: usize) -> bool {
    match &o.only { Some(l) => l.contains(&i), None => o.hidden || !s.nodes[i].hidden }
}
/// Nodes to write: the wanted ones and their ancestors, so the hierarchy survives.
fn keep(s: &Scene, o: &Options, extras: bool) -> Vec<bool> {
    let mut k = vec![false; s.nodes.len()];
    for i in 0..k.len() {
        let n = &s.nodes[i];
        if !wanted(s, o, i) || !(n.mesh.is_some() || (extras && (n.camera.is_some() || n.light.is_some())) || (o.lines && !n.lines.is_empty())) { continue }
        let mut c = Some(i);
        while let Some(p) = c { if k[p] { break } k[p] = true; c = s.nodes[p].parent }
    }
    k
}

/// Every mesh instance with its final placement, for formats without a hierarchy.
fn baked<'a>(s: &'a Scene, o: &'a Options, y_up: bool, scale: f64) -> impl Iterator<Item = (&'a Node, &'a Mesh, Mat, bool)> + 'a {
    let root = Mat::scale([scale; 3]).mul(if y_up { &Y_UP } else { &Mat::ID });
    s.nodes.iter().enumerate().filter(move |(i, _)| wanted(s, o, *i)).filter_map(move |(_, n)| {
        let m = &s.meshes[n.mesh?];
        let w = root.mul(&n.world);
        Some((n, m, w, w.det() < 0.))
    })
}
fn nmat(w: &Mat) -> Mat { w.normals() }

// ---------------------------------------------------------------- GLB

pub fn glb(s: &Scene, o: &Options) -> Vec<u8> {
    let mut bin: Vec<u8> = vec![];
    let (mut views, mut accs) = (vec![], vec![]);
    let mut view = |bin: &mut Vec<u8>, d: &[u8], target: u32| {
        while bin.len() % 4 != 0 { bin.push(0) }
        let t = if target > 0 { format!(",\"target\":{target}") } else { String::new() };
        views.push(format!("{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}{t}}}", bin.len(), d.len()));
        bin.extend_from_slice(d);
        views.len() - 1
    };
    let bytes = |v: &[f32]| -> Vec<u8> { v.iter().flat_map(|f| f.to_le_bytes()).collect() };
    let kp = keep(s, o, true);
    let mut used_mesh: Vec<Option<usize>> = vec![None; s.meshes.len()];
    let mut mats: Vec<usize> = vec![];
    let mut meshes = vec![];
    let mut acc = |a: String| { accs.push(a); accs.len() - 1 };
    for (i, n) in s.nodes.iter().enumerate() {
        let Some(mi) = n.mesh.filter(|_| kp[i] && wanted(s, o, i)) else { continue };
        if used_mesh[mi].is_some() { continue }
        let m = &s.meshes[mi];
        let t = &m.tri;
        let nv = t.pos.len();
        let v = view(&mut bin, &bytes(t.pos.as_flattened()), 34962);
        let mut at = format!("\"POSITION\":{}", acc(format!("{{\"bufferView\":{v},\"componentType\":5126,\"count\":{nv},\"type\":\"VEC3\",\"min\":{},\"max\":{}}}", arr(&m.lo.map(|v| v as f64)), arr(&m.hi.map(|v| v as f64)))));
        let nr: Vec<f32> = t.nrm.iter().flat_map(|n| { let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt(); if l > 1e-6 { [n[0] / l, n[1] / l, n[2] / l] } else { [0., 0., 1.] } }).collect();
        let v = view(&mut bin, &bytes(&nr), 34962);
        let _ = write!(at, ",\"NORMAL\":{}", acc(format!("{{\"bufferView\":{v},\"componentType\":5126,\"count\":{nv},\"type\":\"VEC3\"}}")));
        if let Some(u) = &t.uv {
            let f: Vec<f32> = u.iter().flat_map(|u| [u[0], 1. - u[1]]).collect();
            let v = view(&mut bin, &bytes(&f), 34962);
            let _ = write!(at, ",\"TEXCOORD_0\":{}", acc(format!("{{\"bufferView\":{v},\"componentType\":5126,\"count\":{nv},\"type\":\"VEC2\"}}")));
        }
        if let Some(c) = &t.col {
            let v = view(&mut bin, &bytes(c.as_flattened()), 34962);
            let _ = write!(at, ",\"COLOR_0\":{}", acc(format!("{{\"bufferView\":{v},\"componentType\":5126,\"count\":{nv},\"type\":\"VEC3\"}}")));
        }
        let mut prims = vec![];
        for (g, mat) in t.groups.iter().zip(&m.mats) {
            let small = nv < 65535;
            let d: Vec<u8> = if small { g.idx.iter().flat_map(|i| (*i as u16).to_le_bytes()).collect() } else { g.idx.iter().flat_map(|i| i.to_le_bytes()).collect() };
            let v = view(&mut bin, &d, 34963);
            let a = acc(format!("{{\"bufferView\":{v},\"componentType\":{},\"count\":{},\"type\":\"SCALAR\"}}", if small { 5123 } else { 5125 }, g.idx.len()));
            let k = mats.iter().position(|x| x == mat).unwrap_or_else(|| { mats.push(*mat); mats.len() - 1 });
            prims.push(format!("{{\"attributes\":{{{at}}},\"indices\":{a},\"material\":{k}}}"));
        }
        meshes.push(format!("{{\"name\":{},\"primitives\":[{}]}}", json(&m.name), prims.join(",")));
        used_mesh[mi] = Some(meshes.len() - 1);
    }
    // Materials and images
    let mut cache = Cache::default();
    let (mut images, mut samplers, mut texs): (Vec<String>, Vec<String>, Vec<String>) = (vec![], vec![], vec![]);
    let mut img_of: HashMap<*const Img, usize> = HashMap::new();
    let mut mat_json = vec![];
    for mi in &mats {
        let m = &s.materials[*mi];
        let p = if o.textures { s.prepare(m, &mut cache) } else { Prepared::default() };
        let mut tex = |i: &Arc<Img>, r: Option<&crate::materials::TexRef>, bin: &mut Vec<u8>| -> usize {
            let im = *img_of.entry(Arc::as_ptr(i)).or_insert_with(|| {
                let v = view(bin, &i.data, 0);
                images.push(format!("{{\"bufferView\":{v},\"mimeType\":\"image/{}\"}}", if i.png { "png" } else { "jpeg" }));
                images.len() - 1
            });
            let w = |k: usize| r.map_or(10497, |r| if r.mirror[k] { 33648 } else if r.wrap[k] { 10497 } else { 33071 });
            let sm = format!("{{\"magFilter\":9729,\"minFilter\":9987,\"wrapS\":{},\"wrapT\":{}}}", w(0), w(1));
            let si = samplers.iter().position(|x| *x == sm).unwrap_or_else(|| { samplers.push(sm); samplers.len() - 1 });
            let t = format!("{{\"source\":{im},\"sampler\":{si}}}");
            texs.iter().position(|x| *x == t).unwrap_or_else(|| { texs.push(t); texs.len() - 1 })
        };
        let c = s.factor(m);
        let mut pbr = format!("\"baseColorFactor\":{},\"metallicFactor\":{},\"roughnessFactor\":{}", arr(&[c[0], c[1], c[2], m.opacity.clamp(0., 1.)]),
            num(if s.has_image(&m.metal) && p.orm.is_some() { 1. } else { m.metallic.clamp(0., 1.) }), num(if s.has_image(&m.rough) && p.orm.is_some() { 1. } else { m.roughness.clamp(0., 1.) }));
        if let Some(i) = &p.base { let _ = write!(pbr, ",\"baseColorTexture\":{{\"index\":{}}}", tex(i, m.base.as_ref().or(m.alpha.as_ref()), &mut bin)); }
        if let Some(i) = &p.orm { let _ = write!(pbr, ",\"metallicRoughnessTexture\":{{\"index\":{}}}", tex(i, m.rough.as_ref().or(m.metal.as_ref()), &mut bin)); }
        let mut j = format!("{{\"name\":{},\"pbrMetallicRoughness\":{{{pbr}}}", json(&m.name));
        if let Some(i) = &p.normal { let _ = write!(j, ",\"normalTexture\":{{\"index\":{}}}", tex(i, m.normal.as_ref().or(m.bump.as_ref()), &mut bin)); }
        let em = if m.glow.is_some() && p.glow.is_none() { [0.; 3] } else { m.emissive };
        if em.iter().any(|c| *c > 1e-4) {
            let _ = write!(j, ",\"emissiveFactor\":{}", arr(&em.map(|c| c.clamp(0., 1.))));
            if let Some(i) = &p.glow { let _ = write!(j, ",\"emissiveTexture\":{{\"index\":{}}}", tex(i, m.glow.as_ref(), &mut bin)); }
        }
        if p.has_alpha || m.opacity < 0.999 { j.push_str(",\"alphaMode\":\"BLEND\"") }
        // 3ds Max shows both sides in its viewport for two-sided materials only, but many scenes rely on it.
        if m.two_sided || p.has_alpha { j.push_str(",\"doubleSided\":true") }
        j.push('}');
        mat_json.push(j);
    }
    // Nodes
    let mut map = vec![usize::MAX; s.nodes.len()];
    let mut n = 1;
    for i in 0..kp.len() { if kp[i] { map[i] = n; n += 1 } }
    let (mut nodes, mut cams, mut lights) = (vec![String::new()], vec![], vec![]);
    let mut roots = vec![];
    let mut kids: Vec<Vec<usize>> = vec![vec![]; s.nodes.len()];
    for i in 0..kp.len() { if kp[i] { match s.nodes[i].parent.filter(|p| kp[*p]) { Some(p) => kids[p].push(map[i]), None => roots.push(map[i]) } } }
    let list = |v: &[usize]| v.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",");
    for (i, d) in s.nodes.iter().enumerate() {
        if !kp[i] { continue }
        let mut j = format!("{{\"name\":{}", json(&d.name));
        if !d.local.is_id() {
            match d.local.trs() {
                Some((t, q, sc)) => { let _ = write!(j, ",\"translation\":{},\"rotation\":{},\"scale\":{}", arr(&t), arr(&q), arr(&sc)); }
                None => { let _ = write!(j, ",\"matrix\":{}", arr(&d.local.cols16())); }
            }
        }
        if wanted(s, o, i) {
            if let Some(m) = d.mesh.and_then(|m| used_mesh[m]) { let _ = write!(j, ",\"mesh\":{m}"); }
            if let Some(c) = &d.camera {
                let y = 2. * ((c.hfov / 2.).tan() * 0.75).atan();
                cams.push(format!("{{\"type\":\"perspective\",\"name\":{},\"perspective\":{{\"yfov\":{},\"znear\":0.01}}}}", json(&d.name), num(y)));
                let _ = write!(j, ",\"camera\":{}", cams.len() - 1);
            }
            if let Some(l) = d.light.as_ref().filter(|l| l.on && matches!(l.kind, "omni" | "spot" | "directional")) {
                let (k, pw) = match l.kind { "omni" => ("point", 50.), "spot" => ("spot", 50.), _ => ("directional", 3.) };
                let sp = if k == "spot" { let f = (l.fall / 2.).clamp(1., 89.).to_radians(); format!(",\"spot\":{{\"innerConeAngle\":{},\"outerConeAngle\":{}}}", num(((l.hot / 2.).to_radians()).min(f * 0.98).max(0.)), num(f)) } else { String::new() };
                lights.push(format!("{{\"type\":\"{k}\",\"name\":{},\"color\":{},\"intensity\":{}{sp}}}", json(&d.name), arr(&l.color), num(l.power * pw)));
                let _ = write!(j, ",\"extensions\":{{\"KHR_lights_punctual\":{{\"light\":{}}}}}", lights.len() - 1);
            }
        }
        if !kids[i].is_empty() { let _ = write!(j, ",\"children\":[{}]", list(&kids[i])); }
        j.push('}');
        nodes.push(j);
    }
    let r = Mat::scale([o.unit; 3]).mul(if o.y_up.unwrap_or(true) { &Y_UP } else { &Mat::ID });
    nodes[0] = format!("{{\"name\":\"Scene\",\"matrix\":{},\"children\":[{}]}}", arr(&r.cols16()), list(&roots));
    if roots.is_empty() { nodes[0] = "{\"name\":\"Scene\"}".into() }
    while bin.len() % 4 != 0 { bin.push(0) }
    let mut j = String::from("{\"asset\":{\"version\":\"2.0\",\"generator\":\"MaxLens\"},\"scene\":0,\"scenes\":[{\"nodes\":[0]}]");
    let mut put = |k: &str, v: &[String]| if !v.is_empty() { let _ = write!(j, ",\"{k}\":[{}]", v.join(",")); };
    put("nodes", &nodes); put("meshes", &meshes); put("materials", &mat_json); put("textures", &texs); put("images", &images); put("samplers", &samplers); put("cameras", &cams); put("accessors", &accs); put("bufferViews", &views);
    if !bin.is_empty() { let _ = write!(j, ",\"buffers\":[{{\"byteLength\":{}}}]", bin.len()); }
    if !lights.is_empty() { let _ = write!(j, ",\"extensionsUsed\":[\"KHR_lights_punctual\"],\"extensions\":{{\"KHR_lights_punctual\":{{\"lights\":[{}]}}}}", lights.join(",")); }
    j.push('}');
    while j.len() % 4 != 0 { j.push(' ') }
    let mut out = Vec::with_capacity(28 + j.len() + bin.len());
    let total = 12 + 8 + j.len() + if bin.is_empty() { 0 } else { 8 + bin.len() };
    out.extend(b"glTF"); out.extend(2u32.to_le_bytes()); out.extend((total as u32).to_le_bytes());
    out.extend((j.len() as u32).to_le_bytes()); out.extend(b"JSON"); out.extend(j.as_bytes());
    if !bin.is_empty() { out.extend((bin.len() as u32).to_le_bytes()); out.extend(b"BIN\0"); out.extend(bin) }
    out
}

// ---------------------------------------------------------------- shared polygon view

/// Welded positions plus polygons with their corners, for formats that keep n-gons.
struct Polys { pos: Vec<[f32; 3]>, id: Vec<u32> }
fn weld(p: &[[f32; 3]]) -> Polys {
    let mut m: HashMap<[u32; 3], u32> = HashMap::with_capacity(p.len());
    let mut pos = vec![];
    let id = p.iter().map(|v| *m.entry(v.map(|c| (c + 0.).to_bits())).or_insert_with(|| { pos.push(*v); pos.len() as u32 - 1 })).collect();
    Polys { pos, id }
}
fn polygons<'a>(g: &'a Group) -> Box<dyn Iterator<Item = &'a [u32]> + 'a> {
    if g.faces.is_empty() { return Box::new(g.idx.chunks_exact(3)) }
    let mut o = 0;
    Box::new(std::iter::from_fn(move || { let n = *g.faces.get(o)? as usize; let r = &g.faces[o + 1..o + 1 + n]; o += 1 + n; Some(r) }))
}
/// Polygons over welded positions: for every group, faces of `(position, corner)`.
/// Faces lying back to back get their own vertices, because most importers drop them otherwise.
fn topology(m: &Mesh) -> (Vec<[f32; 3]>, Vec<Vec<Vec<(u32, u32)>>>) {
    let mut p = weld(&m.tri.pos);
    let mut seen = std::collections::HashSet::new();
    let out = m.tri.groups.iter().map(|g| polygons(g).map(|f| {
        let mut k: Vec<u32> = f.iter().map(|i| p.id[*i as usize]).collect();
        k.sort_unstable();
        let fresh = seen.insert(k);
        f.iter().map(|i| { let q = p.id[*i as usize]; if fresh { (q, *i) } else { p.pos.push(p.pos[q as usize]); (p.pos.len() as u32 - 1, *i) } }).collect()
    }).collect()).collect();
    (p.pos, out)
}
fn safe(s: &str, fallback: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect();
    if t.trim_matches('_').is_empty() { fallback.into() } else { t }
}
fn unique(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen: HashMap<String, u32> = HashMap::new();
    names.map(|n| { let k = seen.entry(n.to_lowercase()).or_insert(0); *k += 1; if *k == 1 { n } else { let mut c = *k; loop { let t = format!("{n}_{c}"); if !seen.contains_key(&t.to_lowercase()) { seen.insert(t.to_lowercase(), 1); break t } c += 1 } } }).collect()
}

struct TexFiles { files: Files, of: HashMap<*const Img, String>, keep: Vec<Arc<Img>> }
impl TexFiles {
    fn new() -> Self { TexFiles { files: vec![], of: HashMap::new(), keep: vec![] } }
    fn add(&mut self, i: &Arc<Img>, hint: &str) -> String {
        if let Some(n) = self.of.get(&Arc::as_ptr(i)) { return n.clone() }
        let ext = if i.png { "png" } else { "jpg" };
        let stem = safe(hint, "texture");
        let mut n = format!("{stem}.{ext}");
        let mut k = 2;
        while self.files.iter().any(|f| f.0.eq_ignore_ascii_case(&n)) { n = format!("{stem}_{k}.{ext}"); k += 1 }
        self.files.push((n.clone(), i.data.clone()));
        self.of.insert(Arc::as_ptr(i), n.clone());
        self.keep.push(i.clone());
        n
    }
}
pub fn base_name(p: &str) -> &str { p.rsplit(['\\', '/']).next().unwrap_or(p) }
fn hint(s: &Scene, t: Option<&crate::materials::TexRef>, suffix: &str) -> String {
    let n = t.map(|t| base_name(&s.textures[t.tex])).unwrap_or("texture");
    format!("{}{suffix}", n.rsplit_once('.').map_or(n, |x| x.0))
}

// ---------------------------------------------------------------- OBJ

fn obj(s: &Scene, stem: &str, o: &Options) -> Files {
    let (scale, unit) = flat_unit(s, o);
    let mut t = format!("# MaxLens\n# Units: {unit}\nmtllib {}.mtl\n", safe(stem, "scene"));
    let names = unique(s.materials.iter().map(|m| safe(&m.name, "material")));
    let (mut bv, mut bt, mut bn) = (1usize, 1usize, 1usize);
    let mut used = BTreeSet::new();
    for (n, m, w, flip) in baked(s, o, o.y_up.unwrap_or(true), scale) {
        let _ = writeln!(t, "o {}", safe(&n.name, "object"));
        let (pos, faces) = topology(m);
        // Widely understood extension: a colour after each position.
        let mut tint: Vec<[f32; 3]> = vec![];
        if let Some(c) = m.tri.col.as_ref().filter(|_| s.colors) { tint = vec![[1.; 3]; pos.len()]; for (v, i) in faces.iter().flatten().flatten() { tint[*v as usize] = c[*i as usize].map(|c| c.max(0.).powf(1. / 2.2)) } }
        for (k, v) in pos.iter().enumerate() {
            let v = w.pt(v.map(|c| c as f64));
            let _ = write!(t, "v {} {} {}", v[0] as f32, v[1] as f32, v[2] as f32);
            if let Some(c) = tint.get(k) { let _ = write!(t, " {:.4} {:.4} {:.4}", c[0], c[1], c[2]); }
            t.push('\n');
        }
        if let Some(u) = &m.tri.uv { for u in u { let _ = writeln!(t, "vt {} {}", u[0], u[1]); } }
        let nm = nmat(&w);
        for v in &m.tri.nrm { let v = norm(nm.dir(v.map(|c| c as f64))); let _ = writeln!(t, "vn {:.5} {:.5} {:.5}", v[0], v[1], v[2]); }
        for (g, mi) in faces.iter().zip(&m.mats) {
            used.insert(*mi);
            let _ = writeln!(t, "usemtl {}", names[*mi]);
            for f in g {
                t.push('f');
                let mut put = |i: (u32, u32)| { let v = i.0 as usize + bv; let i = i.1 as usize; let _ = if m.tri.uv.is_some() { write!(t, " {v}/{}/{}", i + bt, i + bn) } else { write!(t, " {v}//{}", i + bn) }; };
                if flip { f.iter().rev().for_each(|i| put(*i)) } else { f.iter().for_each(|i| put(*i)) }
                t.push('\n');
            }
        }
        bv += pos.len();
        if m.tri.uv.is_some() { bt += m.tri.pos.len() }
        bn += m.tri.pos.len();
    }
    let mut mt = String::from("# MaxLens\n");
    let mut cache = Cache::default();
    let mut tf = TexFiles::new();
    for i in used {
        let m = &s.materials[i];
        let c = s.factor(m);
        let k = (1. - m.roughness).clamp(0., 1.);
        let _ = write!(mt, "newmtl {}\nKd {} {} {}\nKs {k:.3} {k:.3} {k:.3}\nNs {:.1}\nd {}\nPr {:.3}\nPm {:.3}\n", names[i], num(c[0]), num(c[1]), num(c[2]), 2. / (m.roughness.max(0.05).powi(4)) - 2. + 2., num(m.opacity), m.roughness, m.metallic);
        if m.emissive.iter().any(|c| *c > 1e-4) { let _ = writeln!(mt, "Ke {} {} {}", num(m.emissive[0]), num(m.emissive[1]), num(m.emissive[2])); }
        if o.textures {
            let p = s.prepare(m, &mut cache);
            if let Some(i) = &p.base { let n = tf.add(i, &hint(s, m.base.as_ref().or(m.alpha.as_ref()), "")); let _ = writeln!(mt, "map_Kd textures/{n}"); if p.has_alpha { let _ = writeln!(mt, "map_d -imfchan m textures/{n}"); } }
            if let Some(i) = &p.normal { let n = tf.add(i, &hint(s, m.normal.as_ref().or(m.bump.as_ref()), "_normal")); let _ = writeln!(mt, "norm textures/{n}"); }
        }
        mt.push('\n');
    }
    let st = safe(stem, "scene");
    let mut f = vec![(format!("{stem}.obj"), t.into_bytes()), (format!("{st}.mtl"), mt.into_bytes())];
    f.extend(tf.files.into_iter().map(|x| (format!("textures/{}", x.0), x.1)));
    f
}

// ---------------------------------------------------------------- STL and PLY

fn stl(s: &Scene, o: &Options) -> Vec<u8> {
    // Slicers read STL as millimetres, Z up.
    let mut b = vec![0u8; 84];
    b[..14].copy_from_slice(b"MaxLens binary");
    let mut n = 0u32;
    for (_, m, w, flip) in baked(s, o, o.y_up.unwrap_or(false), o.unit * 1000.) {
        let p: Vec<V3> = m.tri.pos.iter().map(|v| w.pt(v.map(|c| c as f64))).collect();
        for g in &m.tri.groups { for t in g.idx.chunks_exact(3) {
            let mut c = [p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]];
            if flip { c.swap(1, 2) }
            let nn = norm(cross(sub(c[1], c[0]), sub(c[2], c[0])));
            for v in [nn, c[0], c[1], c[2]] { for x in v { b.extend((x as f32).to_le_bytes()) } }
            b.extend([0, 0]);
            n += 1;
        } }
    }
    b[80..84].copy_from_slice(&n.to_le_bytes());
    b
}

fn ply(s: &Scene, o: &Options) -> Vec<u8> {
    let (scale, unit) = flat_unit(s, o);
    let (mut v, mut f) = (vec![], vec![]);
    let (mut nv, mut nf) = (0u32, 0u32);
    for (_, m, w, flip) in baked(s, o, o.y_up.unwrap_or(false), scale) {
        let nm = nmat(&w);
        for (g, mi) in m.tri.groups.iter().zip(&m.mats) {
            let f0 = s.factor(&s.materials[*mi]);
            let tint = m.tri.col.as_ref().filter(|_| s.colors);
            let mut map = HashMap::new();
            for t in g.idx.chunks_exact(3) {
                f.push(3u8);
                let q = if flip { [t[0], t[2], t[1]] } else { [t[0], t[1], t[2]] };
                for i in q {
                    let k = *map.entry(i).or_insert_with(|| {
                        let p = w.pt(m.tri.pos[i as usize].map(|c| c as f64));
                        let n = norm(nm.dir(m.tri.nrm[i as usize].map(|c| c as f64)));
                        for x in p.iter().chain(&n) { v.extend((*x as f32).to_le_bytes()) }
                        let c = tint.map_or([1.; 3], |t| t[i as usize].map(|c| c as f64));
                        v.extend([0, 1, 2].map(|k| ((f0[k] * c[k]).clamp(0., 1.).powf(1. / 2.2) * 255.).round() as u8));
                        nv += 1;
                        nv - 1
                    });
                    f.extend(k.to_le_bytes());
                }
                nf += 1;
            }
        }
    }
    let mut b = format!("ply\nformat binary_little_endian 1.0\ncomment MaxLens\ncomment Units: {unit}\nelement vertex {nv}\nproperty float x\nproperty float y\nproperty float z\nproperty float nx\nproperty float ny\nproperty float nz\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nelement face {nf}\nproperty list uchar uint vertex_indices\nend_header\n").into_bytes();
    b.extend(v); b.extend(f);
    b
}

// ---------------------------------------------------------------- ZIP (stored)

pub fn zip(files: &[(String, Vec<u8>)], align: usize) -> Vec<u8> { pack(files, align, false) }
/// `squeeze` compresses the text files.
fn pack(files: &[(String, Vec<u8>)], align: usize, squeeze: bool) -> Vec<u8> {
    let mut b: Vec<u8> = vec![];
    let mut dir = vec![];
    for (n, d) in files {
        let mut crc = flate2::Crc::new();
        crc.update(d);
        let small = (squeeze && d.starts_with(b"<")).then(|| { let mut e = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::new(4)); e.write_all(d).and_then(|_| e.finish()).unwrap_or_default() }).filter(|c| !c.is_empty() && c.len() < d.len());
        let (body, method) = match &small { Some(c) => (c, 8), None => (d, 0) };
        let off = b.len();
        let mut pad = 0;
        if align > 1 { let e = off + 30 + n.len(); pad = (align - e % align) % align; if pad > 0 && pad < 4 { pad += align } }
        let head = |v: &mut Vec<u8>| {
            v.extend(0x0800u16.to_le_bytes()); // UTF-8 names
            v.extend([method, 0, 0, 0, 0x21, 0x5A]);
            v.extend(crc.sum().to_le_bytes());
            v.extend((body.len() as u32).to_le_bytes()); v.extend((d.len() as u32).to_le_bytes());
            v.extend((n.len() as u16).to_le_bytes());
        };
        b.extend([0x50, 0x4B, 3, 4, 20, 0]); head(&mut b);
        b.extend((pad as u16).to_le_bytes()); b.extend(n.as_bytes());
        if pad > 0 { b.extend(0x1986u16.to_le_bytes()); b.extend(((pad - 4) as u16).to_le_bytes()); b.extend(vec![0; pad - 4]) }
        b.extend(body);
        dir.extend([0x50u8, 0x4B, 1, 2, 20, 0, 20, 0]); head(&mut dir);
        dir.extend([0; 12]);
        dir.extend((off as u32).to_le_bytes()); dir.extend(n.as_bytes());
    }
    let st = b.len() as u32;
    b.extend(&dir);
    b.extend([0x50, 0x4B, 5, 6, 0, 0, 0, 0]);
    for _ in 0..2 { b.extend((files.len() as u16).to_le_bytes()) }
    b.extend((dir.len() as u32).to_le_bytes()); b.extend(st.to_le_bytes()); b.extend([0, 0]);
    b
}

// ---------------------------------------------------------------- 3MF

fn xml(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() { match c { '&' => o.push_str("&amp;"), '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"), '"' => o.push_str("&quot;"), c if (c as u32) < 32 => o.push(' '), c => o.push(c) } }
    o
}
fn hex(c: [f64; 3], a: f64) -> String {
    let b = c.map(|v| (v.clamp(0., 1.).powf(1. / 2.2) * 255.).round() as u8);
    let mut s = format!("#{:02X}{:02X}{:02X}", b[0], b[1], b[2]);
    if a < 0.998 { let _ = write!(s, "{:02X}", (a.clamp(0., 1.) * 255.).round() as u8); }
    s
}
/// Entries of a property group, each one written once.
#[derive(Default)]
struct Pool<K> { of: HashMap<K, u32>, text: String }
impl<K: std::hash::Hash + Eq> Pool<K> {
    fn add(&mut self, k: K, f: impl FnOnce(&mut String)) -> u32 { let n = self.of.len() as u32; let t = &mut self.text; *self.of.entry(k).or_insert_with(|| { f(t); n }) }
}

/// Millimetres and Z up, as slicers expect. A scene goes in as one object made of parts, so that it stays
/// together on the print bed; what came from a 3MF keeps its separate objects.
fn tmf(s: &Scene, stem: &str, o: &Options) -> Vec<u8> {
    let root = Mat::scale([o.unit * 1000.; 3]).mul(if o.y_up.unwrap_or(false) { &Y_UP } else { &Mat::ID });
    let (mut cache, mut tf) = (Cache::default(), TexFiles::new());
    // Resource numbers: 1 plain materials, 2 vertex colours, 3 metals, then three for each picture, and the objects.
    let mut plain: Pool<usize> = Pool::default();
    let mut shine = String::new();
    let mut metal = false;
    let mut colours: Pool<String> = Pool::default();
    struct Picture { id: usize, file: String, tile: [&'static str; 2], tint: Option<String>, uv: Pool<[u32; 2]> }
    let mut pictures: Vec<Picture> = vec![];
    let mut picture_of: HashMap<usize, Option<usize>> = HashMap::new();
    let first = 4 + 3 * s.materials.len();
    let mut objects = String::new();
    let mut made: HashMap<(usize, [u32; 9]), usize> = HashMap::new();
    let mut next = first;
    let mut parts: std::collections::BTreeMap<usize, Vec<(usize, V3)>> = Default::default();
    for (i, n) in s.nodes.iter().enumerate() {
        let Some(mi) = n.mesh.filter(|_| wanted(s, o, i)) else { continue };
        let (m, w) = (&s.meshes[mi], root.mul(&n.world));
        // Copies that only differ in where they are share their mesh.
        let key = (mi, std::array::from_fn(|k| (w.0[k / 3][k % 3] as f32 + 0.).to_bits()));
        let at = w.col(3);
        let id = match made.get(&key) { Some(id) => *id, None => {
            let flip = w.det() < 0.;
            let (mut v, mut t) = (String::new(), String::new());
            let mut weld: HashMap<[u32; 3], u32> = HashMap::new();
            let ix: Vec<u32> = m.tri.pos.iter().map(|p| {
                let q = w.dir(p.map(|c| c as f64)).map(|c| c as f32 + 0.);
                let n = weld.len() as u32;
                *weld.entry(q.map(f32::to_bits)).or_insert_with(|| { let _ = writeln!(v, "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", q[0], q[1], q[2]); n })
            }).collect();
            let tint = m.tri.col.as_ref().filter(|_| s.colors);
            let mut own: Option<(usize, u32)> = None;
            for (g, mi) in m.tri.groups.iter().zip(&m.mats) {
                let q = &s.materials[*mi];
                let c = s.factor(q);
                let pic = picture_of.entry(*mi).or_insert_with(|| {
                    let uv = m.tri.uv.is_some() && o.textures;
                    let i = if uv { s.prepare(q, &mut cache).base } else { None }?;
                    let r = q.base.as_ref().or(q.alpha.as_ref());
                    let tile = |k: usize| r.map_or("wrap", |r| if r.mirror[k] { "mirror" } else if r.wrap[k] { "wrap" } else { "clamp" });
                    let white = c.iter().all(|c| *c > 0.996) && q.opacity > 0.998;
                    pictures.push(Picture { id: 4 + 3 * pictures.len(), file: tf.add(&i, &hint(s, r, "")), tile: [tile(0), tile(1)], tint: (!white).then(|| hex(c, q.opacity)), uv: Pool::default() });
                    Some(pictures.len() - 1)
                }).filter(|_| m.tri.uv.is_some());
                let flat = plain.of.get(mi).copied();
                // The property of every corner.
                let mut look = |i: u32| -> (usize, u32) {
                    let i = i as usize;
                    if let Some(p) = pic {
                        let (p, u) = (&mut pictures[p], m.tri.uv.as_ref().unwrap()[i]);
                        let k = p.uv.add(u.map(|c| (c + 0.).to_bits()), |t| { let _ = writeln!(t, "<m:tex2coord u=\"{}\" v=\"{}\"/>", u[0], u[1]); });
                        return (if p.tint.is_some() { p.id + 2 } else { p.id + 1 }, k);
                    }
                    if let Some(t) = tint { let h = hex([0, 1, 2].map(|k| c[k] * t[i][k] as f64), q.opacity); return (2, colours.add(h.clone(), |t| { let _ = writeln!(t, "<m:color color=\"{h}\"/>"); })) }
                    (1, flat.unwrap_or_else(|| plain.add(*mi, |t| { let _ = writeln!(t, "<base name=\"{}\" displaycolor=\"{}\"/>", xml(&q.name), hex(c, q.opacity)); let _ = writeln!(shine, "<m:pbmetallic name=\"{}\" metallicness=\"{}\" roughness=\"{}\"/>", xml(&q.name), num(q.metallic.clamp(0., 1.)), num(q.roughness.clamp(0., 1.))); metal |= q.metallic > 0.01 || q.roughness < 0.5; })))
                };
                for f in g.idx.chunks_exact(3) {
                    let f = if flip { [f[0], f[2], f[1]] } else { [f[0], f[1], f[2]] };
                    let a = f.map(|i| ix[i as usize]);
                    if a[0] == a[1] || a[1] == a[2] || a[0] == a[2] { continue }
                    let p = f.map(&mut look);
                    let d = *own.get_or_insert(p[0]);
                    let _ = write!(t, "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"", a[0], a[1], a[2]);
                    let same = p[0] == p[1] && p[0] == p[2];
                    if !same || p[0] != d {
                        if p[0].0 != d.0 { let _ = write!(t, " pid=\"{}\"", p[0].0); }
                        let _ = write!(t, " p1=\"{}\"", p[0].1);
                        if !same { let _ = write!(t, " p2=\"{}\" p3=\"{}\"", p[1].1, p[2].1); }
                    }
                    t.push_str("/>\n");
                }
            }
            // Nothing left after joining equal points.
            let Some(d) = own else { continue };
            next += 1;
            let _ = write!(objects, "<object id=\"{}\" type=\"model\" name=\"{}\" pid=\"{}\" pindex=\"{}\">\n<mesh>\n<vertices>\n{v}</vertices>\n<triangles>\n{t}</triangles>\n</mesh>\n</object>\n", next - 1, xml(&n.name), d.0, d.1);
            made.insert(key, next - 1);
            next - 1
        } };
        let mut top = 0;
        if s.format == "3mf" { top = i; while let Some(p) = s.nodes[top].parent { top = p } }
        parts.entry(top).or_default().push((id, at));
    }
    let place = |p: V3| if p == [0.; 3] { String::new() } else { format!(" transform=\"1 0 0 0 1 0 0 0 1 {} {} {}\"", num(p[0]), num(p[1]), num(p[2])) };
    let mut build = String::new();
    for (top, l) in &parts {
        if let [(id, at)] = l[..] { let _ = writeln!(build, "<item objectid=\"{id}\"{}/>", place(at)); continue }
        let name = if s.format == "3mf" { &s.nodes[*top].name } else { stem };
        let _ = write!(objects, "<object id=\"{next}\" type=\"model\" name=\"{}\">\n<components>\n", xml(name));
        for (id, at) in l { let _ = writeln!(objects, "<component objectid=\"{id}\"{}/>", place(*at)); }
        objects.push_str("</components>\n</object>\n");
        let _ = writeln!(build, "<item objectid=\"{next}\"/>");
        next += 1;
    }
    let mut res = String::new();
    if metal { let _ = write!(res, "<m:pbmetallicdisplayproperties id=\"3\">\n{shine}</m:pbmetallicdisplayproperties>\n"); }
    if !plain.of.is_empty() { let _ = write!(res, "<basematerials id=\"1\"{}>\n{}</basematerials>\n", if metal { " displaypropertiesid=\"3\"" } else { "" }, plain.text); }
    if !colours.of.is_empty() { let _ = write!(res, "<m:colorgroup id=\"2\">\n{}</m:colorgroup>\n", colours.text); }
    let kind = |f: &str| if f.ends_with(".png") { "png" } else { "jpeg" };
    for (k, p) in pictures.iter().enumerate() {
        let _ = write!(res, "<m:texture2d id=\"{}\" path=\"/3D/Textures/{}\" contenttype=\"image/{}\" tilestyleu=\"{}\" tilestylev=\"{}\"/>\n<m:texture2dgroup id=\"{}\" texid=\"{0}\">\n{}</m:texture2dgroup>\n", p.id, xml(&p.file), kind(&p.file), p.tile[0], p.tile[1], p.id + 1, p.uv.text);
        // A tinted picture is multiplied by a colour of its own.
        if let Some(t) = &p.tint {
            let own = next + k;
            let _ = write!(res, "<m:colorgroup id=\"{own}\">\n<m:color color=\"{t}\"/>\n</m:colorgroup>\n<m:multiproperties id=\"{}\" pids=\"{own} {}\" blendmethods=\"multiply\">\n", p.id + 2, p.id + 1);
            for i in 0..p.uv.of.len() { let _ = writeln!(res, "<m:multi pindices=\"0 {i}\"/>"); }
            res.push_str("</m:multiproperties>\n");
        }
    }
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
    let model = format!("{head}<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\" xmlns:m=\"http://schemas.microsoft.com/3dmanufacturing/material/2015/02\">\n<metadata name=\"Title\">{}</metadata>\n<metadata name=\"Application\">MaxLens</metadata>\n<resources>\n{res}{objects}</resources>\n<build>\n{build}</build>\n</model>\n", xml(stem));
    let rel = |l: String| format!("{head}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{l}</Relationships>").into_bytes();
    let mut f = vec![
        ("[Content_Types].xml".to_string(), format!("{head}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/></Types>").into_bytes()),
        ("_rels/.rels".to_string(), rel("<Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/>".into())),
        ("3D/3dmodel.model".to_string(), model.into_bytes()),
    ];
    if !tf.files.is_empty() { f.push(("3D/_rels/3dmodel.model.rels".into(), rel(tf.files.iter().enumerate().map(|(i, x)| format!("<Relationship Target=\"/3D/Textures/{}\" Id=\"tex{i}\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dtexture\"/>", xml(&x.0))).collect()))) }
    f.extend(tf.files.into_iter().map(|x| (format!("3D/Textures/{}", x.0), x.1)));
    pack(&f, 1, true)
}

// ---------------------------------------------------------------- USDZ

fn usdz(s: &Scene, o: &Options) -> Vec<u8> {
    let mut t = String::from("#usda 1.0\n(\n    defaultPrim = \"Scene\"\n    metersPerUnit = 1\n    upAxis = \"Y\"\n)\n\ndef Xform \"Scene\" (\n    kind = \"component\"\n)\n{\n");
    let id = |s: &str, f: &str| { let mut t: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect(); if t.trim_matches('_').is_empty() { t = f.into() } if t.as_bytes()[0].is_ascii_digit() { t.insert(0, '_') } t };
    let mn = unique(s.materials.iter().map(|m| id(&m.name, "Material")));
    let inst: Vec<_> = baked(s, o, o.y_up.unwrap_or(true), o.unit).collect();
    let nn = unique(inst.iter().map(|i| id(&i.0.name, "Object")));
    let mut used = BTreeSet::new();
    let v3 = |v: [f64; 3]| format!("({}, {}, {})", v[0] as f32, v[1] as f32, v[2] as f32);
    for ((_, m, w, flip), name) in inst.iter().zip(&nn) {
        let _ = write!(t, "    def Xform \"{name}\"\n    {{\n");
        for (k, (g, mi)) in m.tri.groups.iter().zip(&m.mats).enumerate() {
            used.insert(*mi);
            let mut map: HashMap<u32, usize> = HashMap::new();
            let (mut order, mut idx) = (vec![], String::new());
            for (q, i) in g.idx.iter().enumerate() { let e = *map.entry(*i).or_insert_with(|| { order.push(*i as usize); order.len() - 1 }); if q > 0 { idx.push_str(", ") } let _ = write!(idx, "{e}"); }
            let nm = nmat(w);
            let join = |f: &dyn Fn(usize) -> String| order.iter().map(|i| f(*i)).collect::<Vec<_>>().join(", ");
            let c = s.factor(&s.materials[*mi]);
            let _ = write!(t, "        def Mesh \"Part_{k}\" (\n            prepend apiSchemas = [\"MaterialBindingAPI\"]\n        )\n        {{\n            uniform token subdivisionScheme = \"none\"\n            uniform token orientation = \"{}\"\n            int[] faceVertexCounts = [{}]\n            int[] faceVertexIndices = [{idx}]\n            point3f[] points = [{}]\n            normal3f[] normals = [{}] (\n                interpolation = \"vertex\"\n            )\n            color3f[] primvars:displayColor = [{}]\n            rel material:binding = </Scene/Materials/{}>\n",
                if *flip { "leftHanded" } else { "rightHanded" }, vec!["3"; g.idx.len() / 3].join(", "), join(&|i| v3(w.pt(m.tri.pos[i].map(|c| c as f64)))), join(&|i| v3(norm(nm.dir(m.tri.nrm[i].map(|c| c as f64))))), v3(c), mn[*mi]);
            if s.materials[*mi].two_sided { t.push_str("            uniform bool doubleSided = 1\n") }
            if let Some(u) = &m.tri.uv { let _ = write!(t, "            texCoord2f[] primvars:st = [{}] (\n                interpolation = \"vertex\"\n            )\n", join(&|i| format!("({}, {})", u[i][0], u[i][1]))); }
            t.push_str("        }\n");
        }
        t.push_str("    }\n");
    }
    t.push_str("    def Scope \"Materials\"\n    {\n");
    let mut cache = Cache::default();
    let mut tf = TexFiles::new();
    for mi in used {
        let m = &s.materials[mi];
        let p = if o.textures { s.prepare(m, &mut cache) } else { Prepared::default() };
        let c = s.factor(m);
        let base = format!("/Scene/Materials/{}", mn[mi]);
        let (mut inp, mut nodes) = (String::new(), String::new());
        let mut tex = |i: &Arc<Img>, nm: &str, h: String, r: Option<&crate::materials::TexRef>, srgb: bool, extra: &str, outs: &str| {
            let f = tf.add(i, &h);
            let w = |k: usize| r.map_or("repeat", |r| if r.mirror[k] { "mirror" } else if r.wrap[k] { "repeat" } else { "clamp" });
            let _ = write!(nodes, "            def Shader \"{nm}\"\n            {{\n                uniform token info:id = \"UsdUVTexture\"\n                asset inputs:file = @textures/{f}@\n                float2 inputs:st.connect = <{base}/uv.outputs:result>\n                token inputs:wrapS = \"{}\"\n                token inputs:wrapT = \"{}\"\n                token inputs:sourceColorSpace = \"{}\"\n{extra}{outs}            }}\n", w(0), w(1), if srgb { "sRGB" } else { "raw" });
        };
        let rgb = "                float3 outputs:rgb\n";
        if let Some(i) = &p.base {
            tex(i, "diffuse", hint(s, m.base.as_ref().or(m.alpha.as_ref()), ""), m.base.as_ref().or(m.alpha.as_ref()), true, &format!("                float4 inputs:scale = ({}, {}, {}, 1)\n", num(c[0]), num(c[1]), num(c[2])), "                float3 outputs:rgb\n                float outputs:a\n");
            let _ = write!(inp, "                color3f inputs:diffuseColor.connect = <{base}/diffuse.outputs:rgb>\n");
        } else { let _ = write!(inp, "                color3f inputs:diffuseColor = {}\n", v3(c)); }
        if p.has_alpha { let _ = write!(inp, "                float inputs:opacity.connect = <{base}/diffuse.outputs:a>\n"); } else { let _ = write!(inp, "                float inputs:opacity = {}\n", num(m.opacity)); }
        if let Some(i) = &p.normal { tex(i, "normal", hint(s, m.normal.as_ref().or(m.bump.as_ref()), "_normal"), m.normal.as_ref().or(m.bump.as_ref()), false, "                float4 inputs:scale = (2, 2, 2, 1)\n                float4 inputs:bias = (-1, -1, -1, 0)\n", rgb); let _ = write!(inp, "                normal3f inputs:normal.connect = <{base}/normal.outputs:rgb>\n"); }
        if let Some(i) = &p.orm { tex(i, "orm", hint(s, m.rough.as_ref().or(m.metal.as_ref()), "_orm"), m.rough.as_ref().or(m.metal.as_ref()), false, "", "                float outputs:g\n                float outputs:b\n"); }
        if p.orm.is_some() && s.has_image(&m.rough) { let _ = write!(inp, "                float inputs:roughness.connect = <{base}/orm.outputs:g>\n"); } else { let _ = write!(inp, "                float inputs:roughness = {}\n", num(m.roughness)); }
        if p.orm.is_some() && s.has_image(&m.metal) { let _ = write!(inp, "                float inputs:metallic.connect = <{base}/orm.outputs:b>\n"); } else { let _ = write!(inp, "                float inputs:metallic = {}\n", num(m.metallic)); }
        if let Some(i) = &p.glow { tex(i, "glow", hint(s, m.glow.as_ref(), ""), m.glow.as_ref(), true, "", rgb); let _ = write!(inp, "                color3f inputs:emissiveColor.connect = <{base}/glow.outputs:rgb>\n"); }
        else if m.glow.is_none() && m.emissive.iter().any(|c| *c > 1e-4) { let _ = write!(inp, "                color3f inputs:emissiveColor = {}\n", v3(m.emissive)); }
        let _ = write!(t, "        def Material \"{}\"\n        {{\n            token outputs:surface.connect = <{base}/surface.outputs:surface>\n            def Shader \"surface\"\n            {{\n                uniform token info:id = \"UsdPreviewSurface\"\n{inp}                token outputs:surface\n            }}\n            def Shader \"uv\"\n            {{\n                uniform token info:id = \"UsdPrimvarReader_float2\"\n                string inputs:varname = \"st\"\n                float2 outputs:result\n            }}\n{nodes}        }}\n", mn[mi]);
    }
    t.push_str("    }\n}\n");
    let mut f = vec![("scene.usda".to_string(), t.into_bytes())];
    f.extend(tf.files.into_iter().map(|x| (format!("textures/{}", x.0), x.1)));
    zip(&f, 64)
}

// ---------------------------------------------------------------- FBX 7.4 binary

enum P { S(String), I(i32), L(i64), D(f64), C(bool), Ds(Vec<f64>), Is(Vec<i32>), R(Vec<u8>), Y(i16) }
struct N { n: &'static str, p: Vec<P>, k: Vec<N> }
fn n(name: &'static str, p: Vec<P>, k: Vec<N>) -> N { N { n: name, p, k } }
fn st(s: &str) -> P { P::S(s.into()) }

impl N {
    fn write(&self, b: &mut Vec<u8>) {
        let at = b.len();
        b.extend([0; 12]);
        b.push(self.n.len() as u8);
        b.extend(self.n.as_bytes());
        let ps = b.len();
        for p in &self.p {
            let mut array = |t: u8, len: usize, raw: Vec<u8>| {
                b.push(t);
                b.extend((len as u32).to_le_bytes());
                let mut e = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast());
                let _ = std::io::Write::write_all(&mut e, &raw);
                let z = e.finish().unwrap_or_default();
                let (enc, d) = if raw.len() > 128 && z.len() < raw.len() { (1u32, z) } else { (0, raw) };
                b.extend(enc.to_le_bytes()); b.extend((d.len() as u32).to_le_bytes()); b.extend(d);
            };
            match p {
                P::S(s) => { b.push(b'S'); b.extend((s.len() as u32).to_le_bytes()); b.extend(s.as_bytes()) }
                P::R(s) => { b.push(b'R'); b.extend((s.len() as u32).to_le_bytes()); b.extend(s) }
                P::I(v) => { b.push(b'I'); b.extend(v.to_le_bytes()) }
                P::Y(v) => { b.push(b'Y'); b.extend(v.to_le_bytes()) }
                P::L(v) => { b.push(b'L'); b.extend(v.to_le_bytes()) }
                P::D(v) => { b.push(b'D'); b.extend(v.to_le_bytes()) }
                P::C(v) => { b.push(b'C'); b.push(*v as u8) }
                P::Ds(v) => array(b'd', v.len(), v.iter().flat_map(|x| x.to_le_bytes()).collect()),
                P::Is(v) => array(b'i', v.len(), v.iter().flat_map(|x| x.to_le_bytes()).collect()),
            }
        }
        let pl = b.len() - ps;
        for k in &self.k { k.write(b) }
        if !self.k.is_empty() || self.p.is_empty() { b.extend([0; 13]) }
        let end = b.len() as u32;
        b[at..at + 4].copy_from_slice(&end.to_le_bytes());
        b[at + 4..at + 8].copy_from_slice(&(self.p.len() as u32).to_le_bytes());
        b[at + 8..at + 12].copy_from_slice(&(pl as u32).to_le_bytes());
    }
}
fn prop(name: &str, a: &str, b: &str, c: &str, v: Vec<P>) -> N { let mut p = vec![st(name), st(a), st(b), st(c)]; p.extend(v); n("P", p, vec![]) }
fn fname(a: &str, c: &str) -> P { P::S(format!("{a}\0\u{1}{c}")) }

/// Euler XYZ in degrees from a quaternion.
fn euler(q: [f64; 4]) -> V3 {
    let m = Mat::quat(q).0;
    let y = (-m[2][0]).clamp(-1., 1.).asin();
    let (x, z) = if m[2][0].abs() < 0.9999999 { (m[2][1].atan2(m[2][2]), m[1][0].atan2(m[0][0])) } else { ((-m[1][2]).atan2(m[1][1]), 0.) };
    [x, y, z].map(f64::to_degrees)
}

fn fbx(s: &Scene, stem: &str, o: &Options) -> Vec<u8> {
    let kp = keep(s, o, false);
    let mut objs = vec![];
    let mut con = vec![];
    let link = |a: i64, b: i64| n("C", vec![st("OO"), P::L(a), P::L(b)], vec![]);
    let (geo, model, mat, tex, vid) = (1_000_000i64, 2_000_000i64, 3_000_000i64, 4_000_000i64, 5_000_000i64);
    let yup = o.y_up.unwrap_or(false);
    let mut used_mat = BTreeSet::new();
    let mut counts = [0i32; 5];
    for (i, d) in s.nodes.iter().enumerate() {
        if !kp[i] { continue }
        let me = d.mesh.filter(|_| wanted(s, o, i));
        // A sheared node cannot be written as T·R·S: move its matrix into the geometry.
        let trs = d.local.trs();
        let (t, q, sc) = trs.unwrap_or((d.local.col(3), [0., 0., 0., 1.], [1.; 3]));
        let e = euler(q);
        let v = |v: V3| v.iter().map(|x| P::D(*x)).collect::<Vec<_>>();
        let ps = vec![prop("RotationActive", "bool", "", "", vec![P::I(1)]), prop("InheritType", "enum", "", "", vec![P::I(1)]), prop("Lcl Translation", "Lcl Translation", "", "A", v(t)), prop("Lcl Rotation", "Lcl Rotation", "", "A", v(e)), prop("Lcl Scaling", "Lcl Scaling", "", "A", v(sc)), prop("DefaultAttributeIndex", "int", "Integer", "", vec![P::I(0)])];
        objs.push(n("Model", vec![P::L(model + i as i64), fname(&d.name, "Model"), st(if me.is_some() { "Mesh" } else { "Null" })], vec![n("Version", vec![P::I(232)], vec![]), n("Properties70", vec![], ps), n("Shading", vec![P::C(true)], vec![]), n("Culling", vec![st("CullingOff")], vec![])]));
        counts[1] += 1;
        con.push(link(model + i as i64, d.parent.filter(|p| kp[*p]).map_or(0, |p| model + p as i64)));
        let Some(mi) = me else { continue };
        let m = &s.meshes[mi];
        let bake = if trs.is_none() { let mut b = d.local; for r in 0..3 { b.0[r][3] = 0. } Some(b) } else { None };
        let gid = if bake.is_some() { geo + (s.meshes.len() + i) as i64 } else { geo + mi as i64 };
        con.push(link(gid, model + i as i64));
        for x in &m.mats { used_mat.insert(*x); con.push(link(mat + *x as i64, model + i as i64)) }
        if objs.iter().any(|g| g.n == "Geometry" && matches!(g.p[0], P::L(v) if v == gid)) { continue }
        let (mut pos, faces) = topology(m);
        let mut nm = Mat::ID;
        let mut flip = false;
        if let Some(b) = &bake { for v in &mut pos { *v = b.pt(v.map(|c| c as f64)).map(|c| c as f32) } nm = nmat(b); flip = b.det() < 0. }
        let (mut idx, mut nr, mut ui, mut ms) = (vec![], vec![], vec![], vec![]);
        for (k, g) in faces.iter().enumerate() { for f in g {
            let f: Vec<(u32, u32)> = if flip { f.iter().rev().copied().collect() } else { f.to_vec() };
            for (q, (v, i)) in f.iter().enumerate() {
                let v = *v as i32;
                idx.push(if q + 1 == f.len() { !v } else { v });
                nr.extend(norm(nm.dir(m.tri.nrm[*i as usize].map(|c| c as f64))));
                ui.push(*i as i32);
            }
            ms.push(k as i32);
        } }
        let layer = |t: &'static str| n("LayerElement", vec![], vec![n("Type", vec![st(t)], vec![]), n("TypedIndex", vec![P::I(0)], vec![])]);
        let head = |a: &str, b: &str| vec![n("Version", vec![P::I(101)], vec![]), n("Name", vec![st("")], vec![]), n("MappingInformationType", vec![st(a)], vec![]), n("ReferenceInformationType", vec![st(b)], vec![])];
        let mut k = vec![n("Properties70", vec![], vec![]), n("GeometryVersion", vec![P::I(124)], vec![]), n("Vertices", vec![P::Ds(pos.iter().flatten().map(|v| *v as f64).collect())], vec![]), n("PolygonVertexIndex", vec![P::Is(idx)], vec![])];
        let mut h = head("ByPolygonVertex", "Direct"); h.push(n("Normals", vec![P::Ds(nr)], vec![])); k.push(n("LayerElementNormal", vec![P::I(0)], h));
        let mut ls = vec![n("Version", vec![P::I(100)], vec![]), layer("LayerElementNormal")];
        if let Some(u) = &m.tri.uv { let mut h = head("ByPolygonVertex", "IndexToDirect"); h[1] = n("Name", vec![st("UVMap")], vec![]); h.push(n("UV", vec![P::Ds(u.iter().flatten().map(|v| *v as f64).collect())], vec![])); h.push(n("UVIndex", vec![P::Is(ui.clone())], vec![])); k.push(n("LayerElementUV", vec![P::I(0)], h)); ls.push(layer("LayerElementUV")) }
        if let Some(c) = &m.tri.col { let mut h = head("ByPolygonVertex", "IndexToDirect"); h.push(n("Colors", vec![P::Ds(c.iter().flat_map(|c| [c[0] as f64, c[1] as f64, c[2] as f64, 1.]).collect())], vec![])); h.push(n("ColorIndex", vec![P::Is(ui)], vec![])); k.push(n("LayerElementColor", vec![P::I(0)], h)); ls.push(layer("LayerElementColor")) }
        let single = m.mats.len() == 1;
        let mut h = head(if single { "AllSame" } else { "ByPolygon" }, "IndexToDirect"); h.push(n("Materials", vec![P::Is(if single { vec![0] } else { ms })], vec![])); k.push(n("LayerElementMaterial", vec![P::I(0)], h)); ls.push(layer("LayerElementMaterial"));
        k.push(n("Layer", vec![P::I(0)], ls));
        objs.push(n("Geometry", vec![P::L(gid), fname(&m.name, "Geometry"), st("Mesh")], k));
        counts[0] += 1;
    }
    let mut cache = Cache::default();
    let mut tf = TexFiles::new();
    let mut nt = 0;
    for mi in used_mat {
        let m = &s.materials[mi];
        let c = s.factor(m);
        let v = |v: [f64; 3]| v.iter().map(|x| P::D(*x)).collect::<Vec<_>>();
        let sp = (1. - m.roughness).clamp(0., 1.);
        let sh = (1. - m.roughness).powi(2) * 100.;
        let em = if m.glow.is_some() && !s.has_image(&m.glow) { [0.; 3] } else { m.emissive };
        objs.push(n("Material", vec![P::L(mat + mi as i64), fname(&m.name, "Material"), st("")], vec![n("Version", vec![P::I(102)], vec![]), n("ShadingModel", vec![st("phong")], vec![]), n("MultiLayer", vec![P::I(0)], vec![]), n("Properties70", vec![], vec![
            prop("DiffuseColor", "Color", "", "A", v(c)), prop("DiffuseFactor", "Number", "", "A", vec![P::D(1.)]), prop("SpecularColor", "Color", "", "A", v([sp * 0.5; 3])), prop("SpecularFactor", "Number", "", "A", vec![P::D(0.5)]), prop("Shininess", "Number", "", "A", vec![P::D(sh)]), prop("ShininessExponent", "Number", "", "A", vec![P::D(sh)]),
            prop("ReflectionFactor", "Number", "", "A", vec![P::D(m.metallic)]), prop("EmissiveColor", "Color", "", "A", v(em)), prop("EmissiveFactor", "Number", "", "A", vec![P::D(1.)]), prop("TransparencyFactor", "Number", "", "A", vec![P::D(1. - m.opacity)]), prop("TransparentColor", "Color", "", "A", v([1. - m.opacity; 3])), prop("Opacity", "double", "Number", "", vec![P::D(m.opacity)])])]));
        counts[2] += 1;
        if !o.textures { continue }
        let p = s.prepare(m, &mut cache);
        for (im, r, sfx, slot) in [(&p.base, m.base.as_ref().or(m.alpha.as_ref()), "", "DiffuseColor"), (&p.normal, m.normal.as_ref().or(m.bump.as_ref()), "_normal", "NormalMap"), (&p.glow, m.glow.as_ref(), "", "EmissiveColor")] {
            let Some(im) = im else { continue };
            let before = tf.files.len();
            let f = tf.add(im, &hint(s, r, sfx));
            let vi = tf.files.iter().position(|x| x.0 == f).unwrap() as i64;
            let path = format!("{}.fbm/{f}", safe(stem, "scene"));
            if tf.files.len() > before {
                objs.push(n("Video", vec![P::L(vid + vi), fname(&f, "Video"), st("Clip")], vec![n("Type", vec![st("Clip")], vec![]), n("Properties70", vec![], vec![prop("Path", "KString", "XRefUrl", "", vec![st(&path)])]), n("UseMipMap", vec![P::I(0)], vec![]), n("Filename", vec![st(&path)], vec![]), n("RelativeFilename", vec![st(&path)], vec![]), n("Content", vec![P::R(im.data.clone())], vec![])]));
                counts[4] += 1;
            }
            let wr = |k: usize| P::I(r.map_or(0, |r| if r.wrap[k] { 0 } else { 1 }));
            objs.push(n("Texture", vec![P::L(tex + nt), fname(&f, "Texture"), st("")], vec![n("Type", vec![st("TextureVideoClip")], vec![]), n("Version", vec![P::I(202)], vec![]), n("TextureName", vec![fname(&f, "Texture")], vec![]), n("Properties70", vec![], vec![prop("UVSet", "KString", "", "", vec![st("UVMap")]), prop("UseMaterial", "bool", "", "", vec![P::I(1)]), prop("WrapModeU", "enum", "", "", vec![wr(0)]), prop("WrapModeV", "enum", "", "", vec![wr(1)])]), n("Media", vec![fname(&f, "Video")], vec![]), n("FileName", vec![st(&path)], vec![]), n("RelativeFilename", vec![st(&path)], vec![]), n("ModelUVTranslation", vec![P::D(0.), P::D(0.)], vec![]), n("ModelUVScaling", vec![P::D(1.), P::D(1.)], vec![])]));
            counts[3] += 1;
            con.push(n("C", vec![st("OP"), P::L(tex + nt), P::L(mat + mi as i64), st(slot)], vec![]));
            con.push(link(vid + vi, tex + nt));
            if slot == "DiffuseColor" && p.has_alpha { con.push(n("C", vec![st("OP"), P::L(tex + nt), P::L(mat + mi as i64), st("TransparentColor")], vec![])) }
            nt += 1;
        }
    }
    // Y-up output rotates the roots instead of touching geometry.
    if yup { for b in objs.iter_mut().filter(|b| b.n == "Model") {
        let P::L(id) = b.p[0] else { continue };
        let i = (id - model) as usize;
        if s.nodes[i].parent.is_some_and(|p| kp[p]) { continue }
        if let Some((t, q, sc)) = Y_UP.mul(&s.nodes[i].local).trs() { let e = euler(q); for (k, v) in [(2, t), (3, e), (4, sc)] { let pr = &mut b.k[1].k[k].p; pr.truncate(4); pr.extend(v.iter().map(|x| P::D(*x))) } }
    } }
    let ax = |k: &str, v: i32| prop(k, "int", "Integer", "", vec![P::I(v)]);
    let cm = o.unit * 100.;
    let settings = n("GlobalSettings", vec![], vec![n("Version", vec![P::I(1000)], vec![]), n("Properties70", vec![], vec![
        ax("UpAxis", if yup { 1 } else { 2 }), ax("UpAxisSign", 1), ax("FrontAxis", if yup { 2 } else { 1 }), ax("FrontAxisSign", if yup { 1 } else { -1 }), ax("CoordAxis", 0), ax("CoordAxisSign", 1), ax("OriginalUpAxis", 2), ax("OriginalUpAxisSign", 1),
        prop("UnitScaleFactor", "double", "Number", "", vec![P::D(cm)]), prop("OriginalUnitScaleFactor", "double", "Number", "", vec![P::D(cm)]), prop("TimeMode", "enum", "", "", vec![P::I(6)])])]);
    let mut defs = vec![n("Version", vec![P::I(100)], vec![]), n("Count", vec![P::I(1 + counts.iter().sum::<i32>())], vec![]), n("ObjectType", vec![st("GlobalSettings")], vec![n("Count", vec![P::I(1)], vec![])])];
    for (t, c) in ["Geometry", "Model", "Material", "Texture", "Video"].iter().zip(counts) { if c > 0 { defs.push(n("ObjectType", vec![st(t)], vec![n("Count", vec![P::I(c)], vec![])])) } }
    let stamp = n("CreationTimeStamp", vec![], [("Version", 1000), ("Year", 2026), ("Month", 1), ("Day", 1), ("Hour", 0), ("Minute", 0), ("Second", 0), ("Millisecond", 0)].map(|(k, v)| n(k, vec![P::I(v)], vec![])).into());
    let top = vec![
        n("FBXHeaderExtension", vec![], vec![n("FBXHeaderVersion", vec![P::I(1003)], vec![]), n("FBXVersion", vec![P::I(7400)], vec![]), n("EncryptionType", vec![P::I(0)], vec![]), stamp, n("Creator", vec![st("MaxLens")], vec![])]),
        n("FileId", vec![P::R(vec![0x28, 0xB3, 0x2A, 0xEB, 0xB6, 0x24, 0xCC, 0xC2, 0xBF, 0xC8, 0xB0, 0x2A, 0xA9, 0x2B, 0xFC, 0xF1])], vec![]),
        n("CreationTime", vec![st("1970-01-01 10:00:00:000")], vec![]), n("Creator", vec![st("MaxLens")], vec![]), settings,
        n("Documents", vec![], vec![n("Count", vec![P::I(1)], vec![]), n("Document", vec![P::L(9_000_000), st("Scene"), st("Scene")], vec![n("RootNode", vec![P::L(0)], vec![])])]),
        n("References", vec![], vec![]), n("Definitions", vec![], defs), n("Objects", vec![], objs), n("Connections", vec![], con), n("Takes", vec![], vec![n("Current", vec![st("")], vec![])]),
    ];
    let mut b = b"Kaydara FBX Binary  \0\x1a\0".to_vec();
    b.extend(7400u32.to_le_bytes());
    for t in &top { t.write(&mut b) }
    b.extend([0; 13]);
    b.extend([0xFA, 0xBC, 0xAB, 0x09, 0xD0, 0xC8, 0xD4, 0x66, 0xB1, 0x76, 0xFB, 0x83, 0x1C, 0xF7, 0x26, 0x7E, 0, 0, 0, 0]);
    let pad = 16 - b.len() % 16;
    b.extend(vec![0; pad]);
    b.extend(7400u32.to_le_bytes());
    b.extend([0; 120]);
    b.extend([0xF8, 0x5A, 0x8C, 0x6A, 0xDE, 0xF5, 0xD9, 0x7E, 0xEC, 0xE9, 0x0C, 0xE3, 0x75, 0x8F, 0x29, 0x0B]);
    let _ = P::Y(0);
    b
}
