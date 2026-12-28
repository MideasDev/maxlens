// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! PLY, text and binary of either byte order.
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum T { I8, U8, I16, U16, I32, U32, F32, F64 }
impl T {
    fn of(s: &str) -> Option<T> { Some(match s { "char" | "int8" => T::I8, "uchar" | "uint8" => T::U8, "short" | "int16" => T::I16, "ushort" | "uint16" => T::U16, "int" | "int32" => T::I32, "uint" | "uint32" => T::U32, "float" | "float32" => T::F32, "double" | "float64" => T::F64, _ => return None }) }
    fn size(self) -> usize { match self { T::I8 | T::U8 => 1, T::I16 | T::U16 => 2, T::I32 | T::U32 | T::F32 => 4, T::F64 => 8 } }
    /// Largest colour value.
    fn top(self) -> f64 { match self { T::U8 | T::I8 => 255., T::U16 | T::I16 => 65535., T::F32 | T::F64 => 1., _ => 255. } }
}
struct Prop { name: String, ty: T, list: Option<T> }
struct Elem { name: String, n: usize, p: Vec<Prop> }

struct Src<'a> { d: &'a [u8], o: usize, mode: u8 }
impl Src<'_> {
    fn get(&mut self, t: T) -> Option<f64> {
        if self.mode == 0 {
            while self.d.get(self.o)?.is_ascii_whitespace() { self.o += 1 }
            let s = self.o;
            while self.d.get(self.o).is_some_and(|c| !c.is_ascii_whitespace()) { self.o += 1 }
            return Some(number(&self.d[s..self.o]).unwrap_or(0.));
        }
        let n = t.size();
        let mut b = [0u8; 8];
        b[..n].copy_from_slice(self.d.get(self.o..self.o + n)?);
        self.o += n;
        if self.mode == 2 { b[..n].reverse() }
        Some(match t {
            T::I8 => b[0] as i8 as f64, T::U8 => b[0] as f64, T::I16 => i16::from_le_bytes([b[0], b[1]]) as f64, T::U16 => u16::from_le_bytes([b[0], b[1]]) as f64,
            T::I32 => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64, T::U32 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64, T::F32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64, T::F64 => f64::from_le_bytes(b),
        })
    }
}

pub fn load(d: &[u8], o: &Open) -> Result<Scene, String> {
    let bad = || "damaged".to_string();
    let mut k = Maker::new("ply");
    let (mut at, mut mode, mut elems, mut images): (usize, Option<u8>, Vec<Elem>, Vec<String>) = (0, None, vec![], vec![]);
    loop {
        let e = d[at..].iter().position(|c| *c == b'\n').or_else(|| d[at..].iter().position(|c| *c == b'\r')).ok_or_else(bad)? + at;
        // Old Mac line ends: a header that is a single "line" up to the data.
        let e = d[at..e].iter().position(|c| *c == b'\r').map_or(e, |p| if at + p + 1 == e { e } else { at + p });
        let line = String::from_utf8_lossy(&d[at..e]).trim().to_string();
        at = e + 1;
        let w: Vec<&str> = line.split_whitespace().collect();
        match w.first().copied() {
            Some("format") => mode = match w.get(1).copied() { Some("ascii") => Some(0), Some("binary_little_endian") => Some(1), Some("binary_big_endian") => Some(2), _ => return Err(bad()) },
            Some("comment") if w.len() > 2 && w[1].eq_ignore_ascii_case("TextureFile") => images.push(w[2..].join(" ")),
            Some("element") if w.len() > 2 => elems.push(Elem { name: w[1].into(), n: w[2].parse().map_err(|_| bad())?, p: vec![] }),
            Some("property") => {
                let p = if w.get(1) == Some(&"list") && w.len() > 4 { Prop { name: w[4].to_lowercase(), ty: T::of(w[3]).ok_or_else(bad)?, list: Some(T::of(w[2]).ok_or_else(bad)?) } } else if w.len() > 2 { Prop { name: w[2].to_lowercase(), ty: T::of(w[1]).ok_or_else(bad)?, list: None } } else { return Err(bad()) };
                elems.last_mut().ok_or_else(bad)?.p.push(p)
            }
            Some("end_header") => break,
            _ => {}
        }
    }
    let mut s = Src { d, o: at, mode: mode.ok_or_else(bad)? };
    k.s.guess_up = true;
    k.s.y_up = o.y_up.unwrap_or(false);
    let up = k.s.y_up;
    let mut m = PMesh::default();
    let (mut nrm, mut col, mut uv): (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 3]>) = (vec![], vec![], vec![]);
    let (mut face_col, mut face_uv): (Vec<[f32; 3]>, Vec<[f32; 3]>) = (vec![], vec![]);
    let colour = |c: [f64; 3], t: T| linear(c.map(|v| v / t.top())).map(|v| v as f32);
    for e in &elems {
        let find = |names: &[&str]| e.p.iter().position(|p| p.list.is_none() && names.contains(&p.name.as_str()));
        let trio = |a: [&[&str]; 3]| -> Option<[usize; 3]> { Some([find(a[0])?, find(a[1])?, find(a[2])?]) };
        let rgb = trio([&["red", "r", "diffuse_red"], &["green", "g", "diffuse_green"], &["blue", "b", "diffuse_blue"]]);
        let mut row = vec![0f64; e.p.len()];
        if e.name == "vertex" {
            let xyz = trio([&["x"], &["y"], &["z"]]).ok_or_else(bad)?;
            let n = trio([&["nx", "normal_x"], &["ny", "normal_y"], &["nz", "normal_z"]]);
            let st = find(&["s", "u", "texture_u", "tx"]).zip(find(&["t", "v", "texture_v", "ty"]));
            for _ in 0..e.n {
                for (i, p) in e.p.iter().enumerate() {
                    if let Some(c) = p.list { for _ in 0..s.get(c).ok_or_else(bad)? as usize { s.get(p.ty).ok_or_else(bad)?; } } else { row[i] = s.get(p.ty).ok_or_else(bad)? }
                }
                let p = xyz.map(|i| row[i]);
                m.v.push(if up { Z_UP.pt(p) } else { p });
                if let Some(n) = n { let p = n.map(|i| row[i]); nrm.push(if up { Z_UP.dir(p) } else { p }.map(|v| v as f32)) }
                if let Some(c) = rgb { col.push(colour(c.map(|i| row[i]), e.p[c[0]].ty)) }
                if let Some((a, b)) = st { uv.push([row[a] as f32, row[b] as f32, 0.]) }
            }
        } else if e.name == "face" || e.name == "tristrips" {
            let strip = e.name == "tristrips";
            let number_at = e.p.iter().position(|p| p.name == "texnumber" && p.list.is_none());
            let (mut f, mut st, mut skip): (Vec<i64>, Vec<f64>, Vec<f64>) = (vec![], vec![], vec![]);
            for _ in 0..e.n {
                f.clear(); st.clear();
                for (i, p) in e.p.iter().enumerate() {
                    let Some(c) = p.list else { row[i] = s.get(p.ty).ok_or_else(bad)?; continue };
                    let n = s.get(c).ok_or_else(bad)?;
                    let is_face = p.name.starts_with("vertex_ind") || p.name == "vertex_index";
                    let is_uv = p.name == "texcoord";
                    skip.clear();
                    for _ in 0..n.max(0.) as usize {
                        let v = s.get(p.ty).ok_or_else(bad)?;
                        if is_face { f.push(v as i64) } else if is_uv { st.push(v) } else { skip.push(v) }
                    }
                }
                let c = rgb.map(|c| colour(c.map(|i| row[i]), e.p[c[0]].ty));
                let mut add = |g: &[i64]| {
                    if g.iter().any(|i| *i < 0 || *i > u32::MAX as i64) || g.len() < 3 { return }
                    let g: Vec<u32> = g.iter().map(|i| *i as u32).collect();
                    m.push(&g, 1, number_at.map_or(0, |i| row[i].clamp(0., 60000.) as u16));
                    if let Some(c) = c { face_col.extend(g.iter().map(|_| c)) }
                    if st.len() == g.len() * 2 { face_uv.extend(st.chunks_exact(2).map(|t| [t[0] as f32, t[1] as f32, 0.])) } else if !face_uv.is_empty() { face_uv.extend(g.iter().map(|_| [0.; 3])) }
                };
                if strip {
                    for r in f.split(|i| *i < 0) { for (i, t) in r.windows(3).enumerate() { if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] { add(&if i % 2 == 0 { [t[0], t[1], t[2]] } else { [t[1], t[0], t[2]] }) } } }
                } else { add(&f) }
            }
        } else {
            for _ in 0..e.n { for p in &e.p { let n = match p.list { Some(c) => s.get(c).ok_or_else(bad)?.max(0.) as usize, None => 1 }; for _ in 0..n { s.get(p.ty).ok_or_else(bad)?; } } }
        }
    }
    if m.nf() == 0 { return Err(if m.v.is_empty() { "empty" } else { "points" }.into()) }
    let nv = m.v.len();
    if m.loops.iter().any(|i| *i as usize >= nv) { let bad: Vec<bool> = (0..m.nf()).map(|f| m.face(f).iter().any(|i| *i as usize >= nv)).collect(); if bad.iter().all(|b| *b) { return Err(bad_file()) } face_col.clear(); face_uv.clear(); m.retain_faces(|f| !bad[f]) }
    if nrm.len() == nv { m.normals = Some(m.loops.iter().map(|i| nrm[*i as usize]).collect()) }
    let nl = m.loops.len();
    let each = |tv: Vec<[f32; 3]>| MapCh { tv, loops: (0..nl as u32).collect() };
    if col.len() == nv { m.maps.insert(0, MapCh { tv: col, loops: m.loops.clone() }); } else if face_col.len() == nl { m.maps.insert(0, each(face_col)); }
    if face_uv.len() == nl { m.maps.insert(1, each(face_uv)); } else if uv.len() == nv { m.maps.insert(1, MapCh { tv: uv, loops: m.loops.clone() }); }
    k.s.colors = m.maps.contains_key(&0);
    let white = if k.s.colors || !images.is_empty() { [1.; 3] } else { [0.6; 3] };
    let mut ids = vec![];
    for (i, f) in images.iter().enumerate() { let t = k.tex(f, None); ids.push(k.mat(Material { name: format!("Texture {}", i + 1), class: "PLY".into(), color: white, plain: [0.6; 3], base: Some(t), roughness: 0.8, ..Default::default() })) }
    if ids.is_empty() { let g = k.grey(); k.s.materials[g].color = white; k.s.materials[g].plain = white; ids.push(g) }
    if let Some(i) = k.mesh("Model", m, &ids) { let n = k.node("Model", None, Mat::ID, Kind::Mesh, "Mesh"); k.s.nodes[n].mesh = Some(i) }
    k.done()
}
fn bad_file() -> String { "damaged".into() }
