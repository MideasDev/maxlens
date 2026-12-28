// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! glTF 2.0: `.glb`, and `.gltf` with its `.bin` files.
use super::json::{self, J};
use super::*;

const DRACO: &str = "KHR_draco_mesh_compression";

struct R<'a> { j: J, bufs: Vec<Option<std::borrow::Cow<'a, [u8]>>>, budget: usize, /// Buffer views that were compressed.
    open: HashMap<usize, Vec<u8>>,
    /// Accessors and triangles that came out of a Draco mesh, the latter by buffer view.
    values: HashMap<usize, (Vec<f32>, usize)>, faces: HashMap<usize, Vec<u32>> }

fn data_uri(u: &str) -> Option<Vec<u8>> { let (h, b) = u.strip_prefix("data:")?.split_once(',')?; if h.ends_with("base64") { Some(base64(b.as_bytes())) } else { Some(percent(b)) } }
fn percent(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let (mut o, mut i) = (vec![], 0);
    while i < b.len() {
        if let Some(v) = b.get(i + 1..i + 3).filter(|_| b[i] == b'%').and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()) { o.push(v); i += 3 } else { o.push(b[i]); i += 1 }
    }
    o
}
fn name_of(u: &str) -> String { String::from_utf8_lossy(&percent(u)).into_owned() }

impl R<'_> {
    fn view(&self, i: usize) -> Option<&[u8]> {
        if let Some(v) = self.open.get(&i) { return Some(v) }
        self.part(self.j.get("bufferViews").at(i))
    }
    fn part(&self, v: &J) -> Option<&[u8]> {
        let b = self.bufs.get(v.get("buffer").idx()?)?.as_deref()?;
        let o = v.get("byteOffset").idx().unwrap_or(0);
        b.get(o..o.checked_add(v.get("byteLength").idx()?)?)
    }
    /// Read `n` values of `c` components each.
    fn raw(&self, view: &J, offset: usize, ty: usize, norm: bool, n: usize, c: usize, gap: usize, out: &mut Vec<f32>) -> Option<()> {
        let size = match ty { 5120 | 5121 => 1, 5122 | 5123 => 2, 5125 | 5126 => 4, _ => return None };
        let vi = view.idx()?;
        let d = self.view(vi)?;
        let stride = self.j.get("bufferViews").at(vi).get("byteStride").idx().filter(|s| *s > 0).unwrap_or(size * c + gap);
        for i in 0..n {
            let o = offset + i * stride;
            let e = d.get(o..o + size * c)?;
            for b in e.chunks_exact(size) {
                let (v, top) = match ty { 5120 => (b[0] as i8 as f32, 127.), 5121 => (b[0] as f32, 255.), 5122 => (i16::from_le_bytes([b[0], b[1]]) as f32, 32767.), 5123 => (u16::from_le_bytes([b[0], b[1]]) as f32, 65535.), 5125 => (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32, 4294967295.), _ => (f32::from_le_bytes([b[0], b[1], b[2], b[3]]), 1.) };
                out.push(if norm { (v / top).max(-1.) } else { v });
            }
        }
        Some(())
    }
    fn floats(&mut self, i: usize) -> Option<(Vec<f32>, usize)> {
        let a = self.j.get("accessors").at(i).clone();
        let c = match a.get("type").str()? { "SCALAR" => 1, "VEC2" => 2, "VEC3" => 3, "VEC4" | "MAT2" => 4, "MAT3" => 9, "MAT4" => 16, _ => return None };
        let (n, ty, norm) = (a.get("count").idx()?, a.get("componentType").idx()?, a.get("normalized").on());
        self.budget = self.budget.checked_sub(n.checked_mul(c)?)?;
        if let Some((v, c)) = self.values.get(&i) {
            let top = match (norm, ty) { (true, 5120) => 127., (true, 5121) => 255., (true, 5122) => 32767., (true, 5123) => 65535., _ => 1. };
            return Some((v.iter().map(|v| if v.is_finite() { (v / top).max(if norm { -1. } else { f32::MIN }) } else { 0. }).collect(), *c));
        }
        let mut out = Vec::new();
        if a.get("bufferView").some() { self.raw(a.get("bufferView"), a.get("byteOffset").idx().unwrap_or(0), ty, norm, n, c, 0, &mut out)? } else { out.resize(n * c, 0.) }
        let s = a.get("sparse");
        if s.some() {
            let k = s.get("count").idx()?.min(n);
            let (ix, vals) = (s.get("indices"), s.get("values"));
            let at = self.ints(ix.get("bufferView"), ix.get("byteOffset").idx().unwrap_or(0), ix.get("componentType").idx()?, k)?;
            let mut v = vec![];
            self.raw(vals.get("bufferView"), vals.get("byteOffset").idx().unwrap_or(0), ty, norm, k, c, 0, &mut v)?;
            for (q, i) in at.iter().enumerate() { if let Some(t) = out.get_mut(*i as usize * c..*i as usize * c + c) { t.copy_from_slice(&v[q * c..q * c + c]) } }
        }
        for v in &mut out { if !v.is_finite() { *v = 0. } }
        Some((out, c))
    }
    fn ints(&self, view: &J, offset: usize, ty: usize, n: usize) -> Option<Vec<u32>> {
        let vi = view.idx()?;
        let d = self.view(vi)?.get(offset..)?;
        let s = match ty { 5121 => 1, 5123 => 2, 5125 => 4, _ => return None };
        let step = self.j.get("bufferViews").at(vi).get("byteStride").idx().filter(|x| *x >= s).unwrap_or(s);
        if n > 0 && (n - 1).checked_mul(step)?.checked_add(s)? > d.len() { return None }
        Some((0..n).map(|i| { let b = &d[i * step..]; match s { 1 => b[0] as u32, 2 => u16::from_le_bytes([b[0], b[1]]) as u32, _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } }).collect())
    }
    fn indices(&mut self, i: usize) -> Option<Vec<u32>> {
        let a = self.j.get("accessors").at(i);
        let n = a.get("count").idx()?;
        self.budget = self.budget.checked_sub(n)?;
        self.ints(a.get("bufferView"), a.get("byteOffset").idx().unwrap_or(0), a.get("componentType").idx()?, n)
    }
    fn trio(&mut self, j: &J) -> Option<Vec<[f32; 3]>> { let (v, c) = self.floats(j.idx()?)?; if c < 3 { return None } Some(v.chunks_exact(c).map(|v| [v[0], v[1], v[2]]).collect()) }
}

fn mat16(m: &[f64; 16]) -> Mat { let mut r = Mat::ID; for c in 0..4 { for q in 0..3 { r.0[q][c] = m[c * 4 + q] } } r }

struct Skin { joints: Vec<Mat> }

/// Vertices of a primitive after morph targets and skin.
fn primitive(r: &mut R, p: &J, weights: &[f64], skin: Option<&Skin>) -> Option<(Vec<[f32; 3]>, Option<Vec<[f32; 3]>>)> {
    let at = p.get("attributes").clone();
    let mut pos = r.trio(at.get("POSITION"))?;
    let mut nrm = r.trio(at.get("NORMAL")).filter(|n| n.len() == pos.len());
    for (t, w) in p.get("targets").list().iter().zip(weights) {
        if w.abs() < 1e-6 { continue }
        let mut push = |key: &str, d: &mut Vec<[f32; 3]>| if let Some(x) = r.trio(t.get(key)) { for (a, b) in d.iter_mut().zip(&x) { for c in 0..3 { a[c] += b[c] * *w as f32 } } };
        push("POSITION", &mut pos);
        if let Some(n) = &mut nrm { push("NORMAL", n) }
    }
    if let Some(s) = skin {
        let mut sets = vec![];
        for k in 0..2 {
            let (Some(j), Some(w)) = (at.get(&format!("JOINTS_{k}")).idx(), at.get(&format!("WEIGHTS_{k}")).idx()) else { break };
            if let (Some((j, 4)), Some((w, 4))) = (r.floats(j), r.floats(w)) { sets.push((j, w)) }
        }
        let nm: Vec<Mat> = s.joints.iter().map(|m| m.normals()).collect();
        for i in 0..pos.len() {
            let (mut p, mut n, mut sum) = ([0.; 3], [0.; 3], 0.);
            for (j, w) in &sets { for q in 0..4 {
                let (Some(j), Some(w)) = (j.get(i * 4 + q), w.get(i * 4 + q)) else { continue };
                let (Some(m), Some(nm)) = (s.joints.get(*j as usize), nm.get(*j as usize)) else { continue };
                if *w <= 0. { continue }
                p = add(p, mul(m.pt(pos[i].map(|c| c as f64)), *w as f64));
                if let Some(v) = &nrm { n = add(n, mul(norm(nm.dir(v[i].map(|c| c as f64))), *w as f64)) }
                sum += *w as f64;
            } }
            if sum > 1e-6 { pos[i] = mul(p, 1. / sum).map(|c| c as f32); if let Some(v) = &mut nrm { v[i] = norm(n).map(|c| c as f32) } }
        }
    }
    Some((pos, nrm))
}

/// `uv` placement of a texture, baked into the coordinates of the mesh.
#[derive(Clone, Copy, PartialEq)]
struct Place { set: usize, m: [f64; 6] }
fn placement(t: &J) -> Place {
    let x = t.get("extensions").get("KHR_texture_transform");
    let set = x.get("texCoord").idx().or(t.get("texCoord").idx()).unwrap_or(0);
    if !x.some() { return Place { set, m: [1., 0., 0., 0., 1., 0.] } }
    let (o, s, a) = (x.get("offset").nums([0.; 2]), x.get("scale").nums([1.; 2]), x.get("rotation").num().unwrap_or(0.));
    let (sn, cs) = a.sin_cos();
    Place { set, m: [cs * s[0], sn * s[1], o[0], -sn * s[0], cs * s[1], o[1]] }
}

pub fn load(d: &[u8], o: &Open) -> Result<Scene, String> {
    let bad = || "damaged".to_string();
    let glb = d.starts_with(b"glTF");
    let mut k = Maker::new(if glb { "glb" } else { "gltf" });
    let (mut js, mut bin) = (if glb { &[][..] } else { text(d) }, None);
    if glb {
        if d.get(4..8) != Some(&[2, 0, 0, 0]) { return Err("old".into()) }
        let mut at = 12;
        while let Some(h) = d.get(at..at + 8) {
            let n = u32::from_le_bytes(h[..4].try_into().unwrap()) as usize;
            let c = d.get(at + 8..at + 8 + n).ok_or_else(bad)?;
            if &h[4..] == b"JSON" { js = c } else if &h[4..] == b"BIN\0" && bin.is_none() { bin = Some(c) }
            at += 8 + n;
        }
    }
    let j = json::parse(js).ok_or_else(bad)?;
    if j.get("asset").get("version").str().is_some_and(|v| v.starts_with('1')) { return Err("old".into()) }
    k.s.unit = Some(1.);
    k.s.y_up = true;
    if let Some(g) = j.get("asset").get("generator").str() { k.s.saved_by.push(g.into()) }
    let mut bufs = vec![];
    for (i, b) in j.get("buffers").list().iter().enumerate() {
        bufs.push(match b.get("uri").str() {
            None => if i == 0 { bin.map(std::borrow::Cow::Borrowed) } else { None },
            Some(u) => data_uri(u).map(std::borrow::Cow::Owned).or_else(|| { let n = name_of(u); let b = o.side.get(&n).map(|b| std::borrow::Cow::Owned(b.clone())); k.s.needs.push(n); b }),
        });
    }
    if !o.last && !k.s.needs.is_empty() { return Ok(k.s) }
    if k.s.needs.iter().any(|n| !o.side.contains_key(n)) { return Err("needs".into()) }
    let mut r = R { j, bufs, budget: d.len().max(1 << 24).saturating_mul(8), open: HashMap::new(), values: HashMap::new(), faces: HashMap::new() };
    let mut room = d.len().max(1 << 20).saturating_mul(64);
    for (i, v) in r.j.get("bufferViews").list().iter().enumerate() {
        let e = v.get("extensions");
        let m = [e.get("EXT_meshopt_compression"), e.get("KHR_meshopt_compression")].into_iter().find(|m| m.some());
        let Some(m) = m else { continue };
        let out = (|| {
            let (n, s) = (m.get("count").idx()?, m.get("byteStride").idx()?);
            room = room.checked_sub(n.checked_mul(s)?)?;
            meshopt::decode(r.part(m)?, n, s, m.get("mode").str()?, m.get("filter").str().unwrap_or("NONE"))
        })();
        match out { Some(o) => { r.open.insert(i, o); } None => k.note("compressed", "Meshopt") }
    }
    let j = r.j.clone();
    let mut failed = std::collections::HashSet::new();
    for p in j.get("meshes").list().iter().flat_map(|m| m.get("primitives").list()) {
        let e = p.get("extensions").get(DRACO);
        let Some(v) = e.get("bufferView").idx().filter(|v| !r.faces.contains_key(v) && !failed.contains(v)) else { continue };
        let Some(m) = r.view(v).and_then(draco::decode) else { failed.insert(v); k.note("compressed", "Draco"); continue };
        for (id, c, d) in m.attrs {
            for (name, a) in p.get("attributes").pairs() { if e.get("attributes").get(name).idx() == Some(id as usize) { if let Some(a) = a.idx() { r.values.insert(a, (d.clone(), c)); } } }
        }
        r.faces.insert(v, m.faces);
    }

    // ---- materials
    let mut tex: Vec<Option<TexRef>> = vec![];
    for (i, t) in j.get("textures").list().iter().enumerate() {
        let e = t.get("extensions");
        let src = t.get("source").idx().or(e.get("EXT_texture_webp").get("source").idx());
        if src.is_none() && e.get("KHR_texture_basisu").some() { k.note("compressed", "KTX2") }
        let im = src.map_or(&J::Null, |s| j.get("images").at(s));
        let ext = match im.get("mimeType").str() { Some("image/jpeg") => "jpg", Some("image/webp") => "webp", _ => "png" };
        let uri = im.get("uri").str();
        let name = match uri { Some(u) if !u.starts_with("data:") => name_of(u), _ => { let n = im.get("name").str().filter(|n| !n.trim().is_empty()).map(String::from).unwrap_or(format!("image_{}", src.unwrap_or(i) + 1)); if n.to_lowercase().ends_with(&format!(".{ext}")) { n } else { format!("{n}.{ext}") } } };
        let data = match uri { Some(u) => data_uri(u), None => im.get("bufferView").idx().and_then(|v| r.view(v)).map(|v| v.to_vec()) };
        if !im.some() { tex.push(None); continue }
        // Two different images may share a name.
        let name = if data.is_some() && k.s.textures.iter().zip(&k.s.images).any(|(n, d)| *n == name && *d != data) { format!("{}_{name}", src.unwrap_or(i) + 1) } else { name };
        let mut t2 = k.tex(&name, data);
        let s = t.get("sampler").idx().map_or(&J::Null, |s| j.get("samplers").at(s));
        for (q, key) in ["wrapS", "wrapT"].iter().enumerate() { match s.get(key).idx() { Some(33071) => t2.wrap[q] = false, Some(33648) => t2.mirror[q] = true, _ => {} } }
        tex.push(Some(t2));
    }
    let get = |t: &J| -> Option<TexRef> { tex.get(t.get("index").idx()?)?.clone() };
    let mut places = vec![];
    let mut ids = vec![];
    for (i, m) in j.get("materials").list().iter().enumerate() {
        let (p, x) = (m.get("pbrMetallicRoughness"), m.get("extensions"));
        let old = x.get("KHR_materials_pbrSpecularGlossiness");
        let mut q = Material { name: m.get("name").str().filter(|n| !n.is_empty()).map(String::from).unwrap_or(format!("Material {}", i + 1)), class: "PBR".into(), two_sided: m.get("doubleSided").on(), roughness: p.get("roughnessFactor").num().unwrap_or(1.), metallic: p.get("metallicFactor").num().unwrap_or(1.), ..Default::default() };
        let (mut c, mut b) = (p.get("baseColorFactor").nums([1.; 4]), p.get("baseColorTexture"));
        if old.some() && !p.some() || (old.some() && !b.some()) {
            c = old.get("diffuseFactor").nums([1.; 4]);
            b = old.get("diffuseTexture");
            q.metallic = 0.;
            q.roughness = 1. - old.get("glossinessFactor").num().unwrap_or(1.);
            if old.get("specularGlossinessTexture").some() { q.roughness = 0.6 }
        }
        q.color = [c[0], c[1], c[2]];
        q.plain = q.color;
        q.base = get(b);
        let mr = p.get("metallicRoughnessTexture");
        if let Some(t) = get(mr) { q.rough = Some(TexRef { pick: 2, ..t.clone() }); q.metal = Some(TexRef { pick: 3, ..t }) }
        let nt = m.get("normalTexture");
        q.normal = get(nt);
        q.glow = get(m.get("emissiveTexture"));
        let s = x.get("KHR_materials_emissive_strength").get("emissiveStrength").num().unwrap_or(1.);
        q.emissive = m.get("emissiveFactor").nums([0.; 3]).map(|v| v * s);
        if x.get("KHR_materials_unlit").some() { q.roughness = 1.; q.metallic = 0. }
        if m.get("alphaMode").str().is_some_and(|a| a != "OPAQUE") {
            if m.get("alphaMode").str() == Some("BLEND") { q.opacity = c[3] }
            q.alpha = q.base.clone().map(|t| TexRef { pick: 4, ..t });
        }
        let main = [b, nt, mr, m.get("emissiveTexture")].into_iter().find(|t| t.some()).unwrap_or(&J::Null);
        places.push(placement(main));
        ids.push(k.mat(q));
    }

    // ---- hierarchy
    let nodes = j.get("nodes").list();
    let mut map = vec![usize::MAX; nodes.len()];
    let scene = j.get("scenes").at(j.get("scene").idx().unwrap_or(0)).get("nodes");
    let mut stack: Vec<(usize, Option<usize>)> = if scene.some() { scene.list().iter().rev().filter_map(|n| Some((n.idx()?, None))).collect() } else {
        let kids: std::collections::HashSet<usize> = nodes.iter().flat_map(|n| n.get("children").list()).filter_map(|c| c.idx()).collect();
        (0..nodes.len()).rev().filter(|i| !kids.contains(i)).map(|i| (i, None)).collect()
    };
    while let Some((i, up)) = stack.pop() {
        if i >= nodes.len() || map[i] != usize::MAX { continue }
        let n = &nodes[i];
        let mut m = if n.get("matrix").some() { mat16(&n.get("matrix").nums(std::array::from_fn(|i| if i % 5 == 0 { 1. } else { 0. }))) } else { Mat::translate(n.get("translation").nums([0.; 3])).mul(&Mat::quat(n.get("rotation").nums([0., 0., 0., 1.]))).mul(&Mat::scale(n.get("scale").nums([1.; 3]))) };
        if up.is_none() { m = Z_UP.mul(&m) }
        let name = n.get("name").str().filter(|n| !n.is_empty()).map(String::from).unwrap_or_else(|| n.get("mesh").idx().and_then(|m| j.get("meshes").at(m).get("name").str()).filter(|n| !n.is_empty()).map(String::from).unwrap_or(format!("Node {}", i + 1)));
        map[i] = k.node(&name, up, m, Kind::Group, if n.get("mesh").some() { "Mesh" } else { "Node" });
        for c in n.get("children").list().iter().rev() { if let Some(c) = c.idx() { stack.push((c, Some(map[i]))) } }
    }
    settle(&mut k.s.nodes);
    let skins: Vec<Skin> = j.get("skins").list().iter().map(|s| {
        let joints = s.get("joints").list();
        let inv = s.get("inverseBindMatrices").idx().and_then(|i| r.floats(i)).filter(|x| x.1 == 16).map(|x| x.0).unwrap_or_default();
        Skin { joints: joints.iter().enumerate().map(|(i, n)| {
            let w = n.idx().and_then(|n| map.get(n)).filter(|n| **n != usize::MAX).map_or(Mat::ID, |n| k.s.nodes[*n].world);
            inv.get(i * 16..i * 16 + 16).map_or(w, |m| w.mul(&mat16(&std::array::from_fn(|q| m[q] as f64))))
        }).collect() }
    }).collect();

    // ---- meshes, one per use of the same data
    let coloured = j.get("meshes").list().iter().flat_map(|m| m.get("primitives").list()).any(|p| p.get("attributes").get("COLOR_0").some());
    let mut made: HashMap<(usize, Option<usize>, Vec<u64>), Option<usize>> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if map[i] == usize::MAX { continue }
        if let Some(c) = n.get("camera").idx() {
            let p = j.get("cameras").at(c).get("perspective");
            if let Some(y) = p.get("yfov").num() { k.s.nodes[map[i]].camera = Some(Camera { hfov: 2. * ((y / 2.).tan() / 0.75).atan(), distance: 1., ortho: false }); k.s.nodes[map[i]].kind = Kind::Camera }
        }
        if let Some(l) = n.get("extensions").get("KHR_lights_punctual").get("light").idx() {
            let l = j.get("extensions").get("KHR_lights_punctual").get("lights").at(l);
            let s = l.get("spot");
            let (kind, pw) = match l.get("type").str() { Some("directional") => ("directional", 3.), Some("spot") => ("spot", 50.), _ => ("omni", 50.) };
            k.s.nodes[map[i]].light = Some(Light { kind, color: l.get("color").nums([1.; 3]), power: l.get("intensity").num().unwrap_or(1.) / pw, hot: s.get("innerConeAngle").num().unwrap_or(0.).to_degrees() * 2., fall: s.get("outerConeAngle").num().unwrap_or(0.785).to_degrees() * 2., on: true });
            k.s.nodes[map[i]].kind = Kind::Light;
        }
        let Some(mi) = n.get("mesh").idx() else { continue };
        let me = j.get("meshes").at(mi);
        let skin = n.get("skin").idx().filter(|s| *s < skins.len());
        let w: Vec<f64> = (if n.get("weights").some() { n.get("weights") } else { me.get("weights") }).list().iter().map(|w| w.num().unwrap_or(0.)).collect();
        let key = (mi, skin, w.iter().map(|w| w.to_bits()).collect());
        let id = match made.get(&key) { Some(m) => *m, None => {
            let name = me.get("name").str().unwrap_or("Mesh").to_string();
            let m = mesh(&mut r, me, &name, &w, skin.map(|s| &skins[s]), coloured, &ids, &places, &mut k);
            let id = m.and_then(|m| k.add(m));
            made.insert(key, id);
            id
        } };
        k.s.nodes[map[i]].mesh = id;
        if skin.is_some() {
            // The bones already place the vertices in the scene; the node's own transform does not count.
            let n = &mut k.s.nodes[map[i]];
            n.parent = None;
            n.local = Mat::ID;
        }
    }
    k.s.colors = coloured;
    if j.get("animations").list().iter().any(|a| !a.get("channels").list().is_empty()) { k.note("animation", "") }
    if k.s.nodes.iter().all(|n| n.mesh.is_none()) && k.s.issues.iter().any(|i| i.code == "compressed" && i.what != "KTX2") { return Err("compressed".into()) }
    k.done()
}

fn mesh(r: &mut R, me: &J, name: &str, w: &[f64], skin: Option<&Skin>, coloured: bool, ids: &[usize], places: &[Place], k: &mut Maker) -> Option<Mesh> {
    let prims = me.get("primitives").list();
    let with_uv = prims.iter().any(|p| p.get("attributes").get("TEXCOORD_0").some() || p.get("attributes").get("TEXCOORD_1").some());
    let mut t = TriMesh { uv: with_uv.then(Vec::new), col: coloured.then(Vec::new), ..Default::default() };
    let mut by: std::collections::BTreeMap<usize, Vec<u32>> = Default::default();
    for p in prims {
        let Some((pos, nrm)) = primitive(r, p, w, skin) else { continue };
        let n = pos.len() as u32;
        let packed = p.get("extensions").get(DRACO).get("bufferView").idx().and_then(|v| r.faces.get(&v)).cloned();
        let mode = if packed.is_some() { 4 } else { p.get("mode").idx().unwrap_or(4) };
        let ix = if let Some(f) = packed { f } else { match p.get("indices").idx() { Some(i) => match r.indices(i) { Some(i) => i, None => continue }, None => (0..n).collect() } };
        let mut tri: Vec<u32> = match mode {
            4 => { let mut i = ix; i.truncate(i.len() / 3 * 3); i }
            5 => ix.windows(3).enumerate().flat_map(|(i, t)| if i % 2 == 0 { [t[0], t[1], t[2]] } else { [t[1], t[0], t[2]] }).collect(),
            6 => ix.windows(2).skip(1).flat_map(|t| [ix[0], t[0], t[1]]).collect(),
            _ => continue,
        };
        if tri.iter().any(|i| *i >= n) { tri = tri.chunks_exact(3).filter(|t| t.iter().all(|i| *i < n)).flatten().copied().collect() }
        if tri.is_empty() { continue }
        let mi = p.get("material").idx().filter(|m| *m < ids.len());
        let place = mi.map_or(Place { set: 0, m: [1., 0., 0., 0., 1., 0.] }, |m| places[m]);
        let at = p.get("attributes");
        let uv = if with_uv { [place.set, 0, 1].iter().find_map(|s| at.get(&format!("TEXCOORD_{s}")).idx().and_then(|i| r.floats(i)).filter(|x| x.1 == 2)) } else { None };
        let col = if coloured { at.get("COLOR_0").idx().and_then(|i| r.floats(i)).filter(|x| x.1 >= 3) } else { None };
        let base = t.pos.len() as u32;
        // Without normals every triangle is flat, so its corners cannot be shared.
        let (order, flat): (Vec<u32>, bool) = if nrm.is_some() { ((0..n).collect(), false) } else { (std::mem::take(&mut tri), true) };
        for i in &order {
            let i = *i as usize;
            t.pos.push(pos[i]);
            if let Some(v) = &nrm { t.nrm.push(v[i]) }
            if let Some(u) = &mut t.uv { let (x, y) = uv.as_ref().and_then(|v| Some((*v.0.get(i * 2)? as f64, *v.0.get(i * 2 + 1)? as f64))).unwrap_or((0., 0.)); let m = place.m; u.push([(m[0] * x + m[1] * y + m[2]) as f32, (1. - (m[3] * x + m[4] * y + m[5])) as f32]) }
            if let Some(c) = &mut t.col { c.push(col.as_ref().and_then(|v| v.0.get(i * v.1..i * v.1 + 3)).map_or([1.; 3], |v| [v[0], v[1], v[2]].map(|v| v.clamp(0., 1.)))) }
        }
        if flat {
            for f in t.pos[base as usize..].chunks_exact(3) { let q = [f[0], f[1], f[2]].map(|p| p.map(|c| c as f64)); let n = norm(cross(sub(q[1], q[0]), sub(q[2], q[0]))).map(|c| c as f32); t.nrm.extend([n; 3]) }
            tri = (0..order.len() as u32).collect();
        }
        by.entry(match mi { Some(m) => ids[m], None => k.grey() }).or_default().extend(tri.iter().map(|i| i + base));
    }
    if by.is_empty() { return None }
    let mats = by.keys().copied().collect();
    t.groups = by.into_iter().map(|(m, idx)| Group { mat_id: m as u16, idx, faces: vec![] }).collect();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &t.pos { for c in 0..3 { lo[c] = lo[c].min(p[c]); hi[c] = hi[c].max(p[c]) } }
    Some(Mesh { name: name.into(), polys: t.tri_count(), tri: t, mats, lo, hi })
}
