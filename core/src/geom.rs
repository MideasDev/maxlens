// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-FileCopyrightText: 2023-2026 Sebastian Schrand
// SPDX-FileCopyrightText: 2017-2022 Jens M. Plonka
// SPDX-FileCopyrightText: 2005-2018 Philippe Lagadec
// SPDX-FileCopyrightText: 2026 BlenderMax contributors
// SPDX-FileCopyrightText: 2026 FengLvv/io_scene_max contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Stored geometry: Editable Mesh, Editable Poly and cached meshes.
use crate::chunk::*;
use crate::mesh::*;
use crate::ole::*;

fn points(d: &[u8]) -> Vec<[f32; 3]> {
    let n = u32le(d, 0).unwrap_or(0) as usize;
    d.get(4..).unwrap_or(&[]).chunks_exact(12).take(n).map(|c| [0, 4, 8].map(|o| f32le(c, o).unwrap())).collect()
}

/// Decode a `0x08FE` geometry container of either flavour.
pub fn stored(g: &Chunk, notes: &mut Vec<String>) -> Option<PMesh> {
    let has = |id: u16| g.first(id).is_some_and(|c| u32le(c.data, 0).unwrap_or(0) > 0);
    let mut m = if has(0x0914) && has(0x0912) { tri(g)? } else if has(0x0100) && has(0x011A) { poly(g, notes)? } else { return None };
    let spec = g.first(0x23A0).map(|s| (s, false)).or_else(|| g.first(0x0300).map(|s| (s, true)));
    if let Some((s, p)) = spec { m.normals = normal_spec(&s, p, &m) }
    m.sanitize();
    Some(m)
}

fn tri(g: &Chunk) -> Option<PMesh> {
    let mut m = PMesh::default();
    m.v = points(g.first(0x0914)?.data).into_iter().map(|p| p.map(|c| c as f64)).collect();
    let d = g.first(0x0912)?.data;
    let n = (u32le(d, 0)? as usize).min((d.len() - 4) / 20);
    for r in d[4..].chunks_exact(20).take(n) {
        let i = [0, 4, 8].map(|o| u32le(r, o).unwrap());
        m.push(&i, u32le(r, 12).unwrap(), u16le(r, 18).unwrap());
        m.vis.push(r[16] & 7);
    }
    let nf = m.nf();
    let faces = |c: &Chunk| -> Vec<u32> {
        let v = c.u32s();
        let s = if v.len() == nf * 3 { 0 } else { 1 };
        v.get(s..s + nf * 3).map(|x| x.to_vec()).unwrap_or_default()
    };
    let mut put = |ch: i32, tv: &Chunk, f: &Chunk| {
        let l = faces(f);
        if l.len() == nf * 3 { m.maps.insert(ch, MapCh { tv: points(tv.data), loops: l }); }
    };
    for (ch, a, b) in [(1, 0x0916, 0x0918), (0, 0x0938, 0x0942)] {
        if let (Some(a), Some(b)) = (g.first(a), g.first(b)) { put(ch, &a, &b) }
    }
    let mut gr: Vec<(Option<i32>, Option<Chunk>, Option<Chunk>)> = vec![];
    for c in g.kids() {
        match c.id {
            0x0959 => gr.push((i32le(c.data, 0), None, None)),
            0x2398 | 0x2394 => {
                if gr.last().map_or(true, |x| x.1.is_some()) { gr.push((None, None, None)) }
                if c.id == 0x2394 { gr.last_mut().unwrap().1 = Some(c) }
            }
            0x2396 => if let Some(l) = gr.last_mut() { l.2 = Some(c) },
            _ => {}
        }
    }
    let total = g.first(0x0956).and_then(|c| c.u32()).unwrap_or(0) as i32;
    let un = gr.iter().filter(|x| x.0.is_none()).count() as i32;
    let mut next = total - un;
    for (ch, a, b) in gr {
        let ch = ch.unwrap_or_else(|| { next += 1; next - 1 });
        if let (Some(a), Some(b)) = (a, b) { if ch >= -2 { put(ch, &a, &b) } }
    }
    Some(m)
}

fn poly(g: &Chunk, notes: &mut Vec<String>) -> Option<PMesh> {
    let mut m = PMesh::default();
    let d = g.first(0x0100)?.data;
    let n = u32le(d, 0)? as usize;
    let full = d.len() == 4 + n.checked_mul(16)?;
    let mut o = 4;
    for _ in 0..n {
        let Some(fl) = u32le(d, o) else { break };
        o += 4;
        if fl & 2 != 0 && !full { m.v.push([0.; 3]); continue }
        let Some(z) = f32le(d, o + 8) else { break };
        m.v.push([f32le(d, o)? as f64, f32le(d, o + 4)? as f64, z as f64]);
        o += 12;
    }
    let d = g.first(0x011A)?.data;
    let count = u32le(d, 0)? as usize;
    // The map channels list every face, dead ones included, so keep them for now.
    let mut o = 4;
    let mut read = 0;
    while read < count && o + 6 <= d.len() {
        let deg = u32le(d, o)? as usize;
        let at = match deg.checked_mul(4).and_then(|x| x.checked_add(o + 4)) { Some(a) if a + 2 <= d.len() => a, _ => break };
        let c: Vec<u32> = d[o + 4..at].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        let fl = u16le(d, at)?;
        o = at + 2;
        if fl & 1 != 0 { o += 4 }
        let mat = if fl & 8 != 0 { o += 2; u16le(d, o - 2).unwrap_or(0) } else { 0 };
        let smg = if fl & 16 != 0 { o += 4; u32le(d, o - 4).unwrap_or(0) } else { 0 };
        if fl & 32 != 0 {
            if deg < 3 { break }
            let k = 8 * (deg - 3);
            let Some(x) = d.get(o..o + k) else { break };
            if k > 0 { m.diag.insert(m.nf() as u32, x.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()); }
            o += k;
        }
        if o > d.len() { break }
        m.push(&c, smg, mat);
        read += 1;
    }
    if read < count { notes.push(format!("damaged-faces:{}", count - read)) }
    let (mut ch, mut tv): (Option<i32>, Option<Chunk>) = (None, None);
    for c in g.kids() {
        match c.id {
            0x0124 => { ch = i32le(c.data, 0); tv = None }
            0x0128 => tv = Some(c),
            0x012B => if let (Some(n), Some(t)) = (ch, tv) {
                let d = c.data;
                for start in [0usize, 4] {
                    // Some versions write a leading face count.
                    let mut l = Vec::with_capacity(m.loops.len());
                    let mut o = start;
                    let mut f = 0;
                    while f < m.nf() {
                        let Some(k) = u32le(d, o) else { break };
                        let Some(s) = d.get(o + 4..(o + 4).saturating_add(k as usize * 4)) else { break };
                        o += 4 + s.len();
                        let want = m.range(f).len();
                        if want == 0 && k > 0 { f += 1; if f >= m.nf() || m.range(f).len() != k as usize { continue } }
                        if m.range(f).len() != k as usize { break }
                        l.extend(s.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())));
                        f += 1;
                    }
                    if l.len() == m.loops.len() { m.maps.insert(n, MapCh { tv: points(t.data), loops: l }); break }
                }
            },
            _ => {}
        }
    }
    Some(m)
}

/// `MeshNormalSpec` / `MNNormalSpec`.
pub fn normal_spec(s: &Chunk, poly: bool, m: &PMesh) -> Option<Vec<[f32; 3]>> {
    let nv = points(s.first(0x0110)?.data);
    let flags = s.first(0x0100).and_then(|c| c.u32()).unwrap_or(0);
    let bits = s.path(&[0x0114, 0x2700]).map(|c| c.data.get(4..).unwrap_or(&[]).to_vec()).unwrap_or_default();
    let explicit = |i: usize| bits.get(i / 8).is_some_and(|b| b >> (i % 8) & 1 == 1);
    let mut out = vec![[0f32; 3]; m.loops.len()];
    let mut any = false;
    let mut f = None;
    for c in s.first(0x0120).map(|_| s.kids()).into_iter().flatten() {
        match c.id {
            0x0124 => f = c.u32(),
            0x0128 => {
                let d = c.first(0x0200)?.data;
                let ids = d.get(if poly { 4 } else { 0 }..)?;
                let f = f? as usize;
                if f >= m.nf() { return None }
                let r = m.range(f);
                if ids.len() / 4 != r.len() { continue }
                for (k, l) in r.enumerate() {
                    let i = i32le(ids, k * 4)?;
                    if i < 0 || i as usize >= nv.len() { continue }
                    if explicit(i as usize) || (flags & 3 == 3 && !bits.is_empty()) {
                        out[l] = nv[i as usize];
                        any |= explicit(i as usize);
                    }
                }
            }
            _ => {}
        }
    }
    any.then_some(out)
}
