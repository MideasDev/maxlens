// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Readers for the other formats. Each one produces the same `Scene` as a `.max` file,
//! so the viewer, the thumbnails and every exporter work without knowing where it came from.
use crate::build::*;
use crate::materials::*;
use crate::math::*;
use crate::mesh::*;
use std::collections::HashMap;

pub mod draco;
mod fbx;
mod gltf;
mod json;
pub mod meshopt;
mod obj;
mod ply;
mod stl;
mod tds;
mod tmf;
mod unzip;

/// Turns Y-up coordinates into the Z-up ones used inside.
pub(crate) const Z_UP: Mat = Mat([[1., 0., 0., 0.], [0., 0., -1., 0.], [0., 1., 0., 0.]]);

#[derive(Default)]
pub struct Open {
    /// Contents of the files listed in `Scene::needs`.
    pub side: HashMap<String, Vec<u8>>,
    /// Up axis for the formats that do not declare it.
    pub y_up: Option<bool>,
    /// The host has already supplied everything it could find.
    pub last: bool,
}

/// What the contents look like, whatever the file is called.
pub fn sniff(d: &[u8]) -> Option<&'static str> {
    if d.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) { return Some("max") }
    if d.starts_with(b"glTF") { return Some("glb") }
    if d.starts_with(b"Kaydara FBX Binary") { return Some("fbx") }
    if d.starts_with(b"ply\n") || d.starts_with(b"ply\r") || d.starts_with(b"ply ") { return Some("ply") }
    if d.starts_with(&[0x4D, 0x4D]) && d.len() >= 16 && u32::from_le_bytes([d[2], d[3], d[4], d[5]]) >= 16 { return Some("3ds") }
    if tmf::is(d) { return Some("3mf") }
    if stl::is_binary(d) { return Some("stl") }
    let t = text(d);
    let head = &t[..t.len().min(1 << 20)];
    let has = |s: &[u8]| head.windows(s.len()).any(|w| w == s);
    let first = head.iter().position(|c| !c.is_ascii_whitespace()).map_or(&[][..], |i| &head[i..]);
    if first.starts_with(b"{") { return if has(b"\"asset\"") { Some("gltf") } else { None } }
    if first.starts_with(b"; FBX") || (head.len() > 40 && head[..head.len().min(8192)].windows(18).any(|w| w == b"FBXHeaderExtension")) { return Some("fbx") }
    if first.len() > 5 && first[..5].eq_ignore_ascii_case(b"solid") && (has(b"facet") || has(b"FACET") || has(b"endsolid")) { return Some("stl") }
    let vertex = |l: &[u8]| l.len() > 2 && l[0] == b'v' && matches!(l[1], b' ' | b'\t') && l[2..].iter().find(|c| !matches!(c, b' ' | b'\t')).is_some_and(|c| matches!(c, b'0'..=b'9' | b'-' | b'+' | b'.'));
    let refers = |l: &[u8]| l.starts_with(b"mtllib ");
    if !head.contains(&0) && head.split(|c| matches!(c, b'\n' | b'\r')).any(|l| vertex(l.trim_ascii_start()) || refers(l)) { return Some("obj") }
    // A binary STL cut short: still worth a proper message.
    None
}
pub(crate) fn text(d: &[u8]) -> &[u8] { d.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(d) }

/// Open any supported file. Errors: `unknown`, `damaged`, `empty`, `points` (nothing but points), `needs` (a required file is missing), `old`.
pub fn load(d: &[u8], o: &Open) -> Result<Scene, String> {
    match sniff(d) {
        Some("max") => crate::build::load(d),
        Some("glb" | "gltf") => gltf::load(d, o),
        Some("fbx") => fbx::load(d),
        Some("ply") => ply::load(d, o),
        Some("3ds") => tds::load(d),
        Some("3mf") => tmf::load(d),
        Some("stl") => stl::load(d, o),
        Some("obj") => obj::load(d, o),
        _ => Err("unknown".into()),
    }
}

/// Builds a scene piece by piece.
pub(crate) struct Maker { pub s: Scene, grey: Option<usize> }
impl Maker {
    pub fn new(format: &'static str) -> Maker { Maker { s: Scene { format, ..Default::default() }, grey: None } }
    pub fn mat(&mut self, m: Material) -> usize { self.s.materials.push(m); self.s.materials.len() - 1 }
    /// Shared neutral look for whatever has no material.
    pub fn grey(&mut self) -> usize {
        if let Some(g) = self.grey { return g }
        let g = self.mat(Material { name: "Default".into(), class: "Wire".into(), ..Default::default() });
        self.grey = Some(g);
        g
    }
    pub fn tex(&mut self, name: &str, data: Option<Vec<u8>>) -> TexRef {
        if let Some(i) = self.s.textures.iter().position(|t| t == name) { if data.is_some() && self.s.images[i].is_none() { self.s.images[i] = data } return TexRef::new(i) }
        self.s.textures.push(name.into());
        self.s.images.push(data.filter(|d| !d.is_empty()));
        TexRef::new(self.s.textures.len() - 1)
    }
    pub fn node(&mut self, name: &str, parent: Option<usize>, local: Mat, kind: Kind, class: &str) -> usize {
        let local = if local.finite() { local } else { Mat::ID };
        self.s.nodes.push(Node { name: name.into(), parent, local, world: local, kind, class: class.into(), modifiers: vec![], layer: String::new(), hidden: false, wire: [150; 3], mesh: None, lines: vec![], camera: None, light: None, issues: vec![] });
        self.s.nodes.len() - 1
    }
    /// `ids` gives the material of every face material number.
    pub fn mesh(&mut self, name: &str, mut p: PMesh, ids: &[usize]) -> Option<usize> {
        p.sanitize();
        let g = if ids.is_empty() { self.grey() } else { ids[0] };
        let slots = Slots::Multi(ids.iter().enumerate().map(|(i, m)| (i as u16, *m)).collect(), 0);
        let m = finish(name, &p, Some(&slots), g, &self.s.materials);
        self.add(m)
    }
    pub fn add(&mut self, m: Mesh) -> Option<usize> {
        if m.tri.tri_count() == 0 { return None }
        self.s.meshes.push(m);
        Some(self.s.meshes.len() - 1)
    }
    pub fn note(&mut self, code: &'static str, what: &str) {
        let i = Issue { code, what: what.into() };
        if !self.s.issues.contains(&i) { self.s.issues.push(i) }
    }
    pub fn done(mut self) -> Result<Scene, String> {
        for n in &mut self.s.nodes { if n.mesh.is_some() { n.kind = Kind::Mesh } }
        // Drop the neutral look when nothing ended up using it.
        if let Some(g) = self.grey.filter(|g| !self.s.meshes.iter().any(|m| m.mats.contains(g))) {
            self.s.materials.remove(g);
            for m in self.s.meshes.iter_mut().flat_map(|m| m.mats.iter_mut()) { if *m > g { *m -= 1 } }
        }
        settle(&mut self.s.nodes);
        if self.s.nodes.iter().all(|n| n.mesh.is_none()) { return Err("empty".into()) }
        Ok(self.s)
    }
}

/// Display colours (sRGB-like) to linear, with the same curve the exporters use.
pub(crate) fn linear(c: [f64; 3]) -> [f64; 3] { c.map(|v| v.max(0.).powf(2.2)) }

pub(crate) fn number(b: &[u8]) -> Option<f64> { std::str::from_utf8(b).ok()?.parse::<f64>().ok().filter(|v| v.is_finite()) }

pub(crate) fn base64(s: &[u8]) -> Vec<u8> {
    let (mut out, mut acc, mut n) = (Vec::with_capacity(s.len() / 4 * 3), 0u32, 0);
    for c in s {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => continue };
        acc = acc << 6 | v as u32;
        n += 6;
        if n >= 8 { n -= 8; out.push((acc >> n) as u8) }
    }
    out
}
