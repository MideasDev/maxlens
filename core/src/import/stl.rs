// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! STL, binary and text.
use super::*;

fn count(d: &[u8]) -> Option<usize> { Some(u32::from_le_bytes(d.get(80..84)?.try_into().ok()?) as usize) }
/// The size settles it: some binary files also start with the word `solid`.
pub fn is_binary(d: &[u8]) -> bool {
    let Some(n) = count(d) else { return false };
    let size = 84 + n as u64 * 50;
    if d.len() as u64 == size { return true }
    let text = d.len() > 5 && d[..5].eq_ignore_ascii_case(b"solid");
    // Trailing bytes are common, and so are headers without text.
    !text && n > 0 && d.len() as u64 > size && d.len() as u64 - size < 4096 && f32s(&d[84..134]).iter().all(|v| v.is_finite())
}
fn f32s(b: &[u8]) -> [f32; 12] { std::array::from_fn(|i| f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap())) }

#[derive(Default)]
struct Weld { at: HashMap<[u32; 3], u32>, m: PMesh }
impl Weld {
    fn tri(&mut self, t: [[f64; 3]; 3], up: bool) {
        let f = t.map(|p| {
            let k = p.map(|c| (c as f32 + 0.).to_bits());
            *self.at.entry(k).or_insert_with(|| { self.m.v.push(if up { Z_UP.pt(p) } else { p }); self.m.v.len() as u32 - 1 })
        });
        if f[0] != f[1] && f[1] != f[2] && f[0] != f[2] { self.m.push(&f, 0, 0) }
    }
}

pub fn load(d: &[u8], o: &Open) -> Result<Scene, String> {
    let mut k = Maker::new("stl");
    // Slicers and CAD programs use millimetres, Z up.
    k.s.unit = Some(0.001);
    k.s.guess_up = true;
    k.s.y_up = o.y_up.unwrap_or(false);
    let up = k.s.y_up;
    let mut parts: Vec<(String, PMesh)> = vec![];
    if is_binary(d) {
        let mut w = Weld::default();
        for t in d[84..].chunks_exact(50).take(count(d).unwrap_or(0)) {
            let f = f32s(t);
            w.tri([1, 2, 3].map(|v| [0, 1, 2].map(|c| f[v * 3 + c] as f64)), up);
        }
        parts.push((String::new(), w.m));
    } else {
        let (mut w, mut name, mut tri) = (Weld::default(), String::new(), vec![]);
        for l in text(d).split(|c| matches!(c, b'\n' | b'\r')) {
            let l = l.trim_ascii();
            let is = |k: &[u8]| l.len() >= k.len() && l[..k.len()].eq_ignore_ascii_case(k);
            if is(b"vertex") {
                let p: Vec<f64> = l[6..].split(|c| c.is_ascii_whitespace()).filter(|t| !t.is_empty()).filter_map(number).collect();
                if p.len() >= 3 { tri.push([p[0], p[1], p[2]]) }
            } else if is(b"endfacet") || is(b"end facet") {
                if tri.len() == 3 { w.tri([tri[0], tri[1], tri[2]], up) }
                tri.clear();
            } else if is(b"solid") {
                if w.m.nf() > 0 { parts.push((std::mem::take(&mut name), std::mem::take(&mut w).m)) }
                name = crate::scene::ansi(l[5..].trim_ascii());
            }
        }
        parts.push((name, w.m));
    }
    for (name, m) in parts {
        let name = if name.is_empty() { "Model".to_string() } else { name };
        if let Some(i) = k.mesh(&name, m, &[]) { let n = k.node(&name, None, Mat::ID, Kind::Mesh, "Mesh"); k.s.nodes[n].mesh = Some(i) }
    }
    k.done()
}
