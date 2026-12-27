// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-FileCopyrightText: 2023-2026 Sebastian Schrand
// SPDX-FileCopyrightText: 2017-2022 Jens M. Plonka
// SPDX-FileCopyrightText: 2005-2018 Philippe Lagadec
// SPDX-FileCopyrightText: 2026 BlenderMax contributors
// SPDX-FileCopyrightText: 2026 FengLvv/io_scene_max contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Mesh modifiers evaluated from the bottom of the stack to the top.
use crate::chunk::*;
use crate::math::*;
use crate::mesh::*;
use crate::ole::*;
use crate::params::*;
use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, TAU};

pub enum Outcome { Done, Approx, Skipped }
use Outcome::*;

pub fn context(app: Option<&Chunk>) -> Mat {
    app.and_then(|a| a.first(0x2510)).map(|c| c.f32s()).filter(|f| f.len() >= 12).map(|f| Mat::from_rows(&f)).filter(|m| m.finite() && m.det().abs() > 1e-12).unwrap_or(Mat::ID)
}

pub fn uvw_map(m: &mut PMesh, p: &Params, gizmo: Mat, ctx: Mat) -> Outcome {
    let kind = p.i(0).unwrap_or(0);
    let ch = match p.i(8).unwrap_or(0) { 0 => p.i(13).filter(|c| *c > 0 && *c < 100).unwrap_or(1), _ => 0 };
    let ic = if kind == 1 || kind == 2 { PI / 2. } else { PI };
    let mut t = gizmo.mul(&Mat::rot(2, ic));
    match p.i(12).unwrap_or(2) { 0 => t = t.mul(&Mat::rot(1, -PI / 2.)), 1 => t = t.mul(&Mat::rot(0, PI / 2.)), _ => {} }
    let nz = |v: f64| if v.abs() > 1e-12 { v } else { 1. };
    let s = [nz(p.f(10).unwrap_or(1.)), nz(p.f(9).unwrap_or(1.)), if kind == 0 { 1. } else { nz(p.f(11).unwrap_or(1.)) }];
    let Some(inv) = t.mul(&Mat::scale(s)).inv() else { return Skipped };
    let x = inv.mul(&ctx);
    let q: Vec<V3> = m.v.iter().map(|v| x.pt(*v)).collect();
    let mut out = MapCh::default();
    for f in 0..m.nf() {
        let l = m.face(f);
        let mut n = [0.; 3];
        for i in 0..l.len() { let (a, b) = (q[l[i] as usize], q[l[(i + 1) % l.len()] as usize]); n = add(n, cross(a, b)) }
        let a = n.map(f64::abs);
        let dom = if a[0] >= a[1] && a[0] >= a[2] { 0 } else if a[1] >= a[2] { 1 } else { 2 };
        let u0 = { let p = q[l[0] as usize]; p[1].atan2(p[0]) / TAU + 0.5 };
        for (k, i) in l.iter().enumerate() {
            let c = q[*i as usize];
            let boxed = || { let sg = if n[dom] >= 0. { 1. } else { -1. }; match dom { 0 => [sg * c[1] + 0.5, c[2] + 0.5, c[0]], 1 => [-sg * c[0] + 0.5, c[2] + 0.5, c[1]], _ => [sg * c[0] + 0.5, c[1] + 0.5, c[2]] } };
            let around = || { let mut u = c[1].atan2(c[0]) / TAU + 0.5; if u - u0 > 0.5 { u -= 1. } if u0 - u > 0.5 { u += 1. } u };
            let mut w = match kind {
                1 => if p.on(7, false) && dom == 2 { boxed() } else { [around(), c[2] + 0.5, c[0].hypot(c[1])] },
                2 | 3 => { let r = len(c).max(1e-12); [around(), (c[2] / r).clamp(-1., 1.).asin() / PI + 0.5, r] }
                4 => boxed(),
                5 => { let t = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]]; let v = t[k % 4]; [v[0], v[1], 0.] }
                _ => [c[0] + 0.5, c[1] + 0.5, c[2]],
            };
            for ax in 0..3 { if p.on(4 + ax as u16, false) { w[ax] = 1. - w[ax] } w[ax] *= p.f(1 + ax as u16).unwrap_or(1.) }
            out.loops.push(out.tv.len() as u32);
            out.tv.push(w.map(|v| v as f32));
        }
    }
    m.maps.insert(ch, out);
    if kind > 4 { Approx } else { Done }
}

pub fn unwrap(m: &mut PMesh, o: &Chunk) -> Outcome {
    let g = |id| o.first(id);
    let (Some(nv), Some(tv), Some(nf), Some(fc)) = (g(0x100).and_then(|c| c.u32()), g(0x110), g(0x230).and_then(|c| c.u32()), g(0x240)) else { return Skipped };
    let tris = (0..m.nf()).all(|f| m.range(f).len() == 3);
    if tv.data.len() != nv as usize * 12 || nf as usize != m.nf() { return Skipped }
    let d = fc.u32s();
    let loops: Vec<u32> = if tris && d.len() == nf as usize * 3 { d } else {
        // Polygon layout: per-face corner count followed by its indices (and flags).
        let mut out = vec![]; let mut i = 0;
        for f in 0..m.nf() { let n = m.range(f).len(); if d.get(i) != Some(&(n as u32)) { return Skipped } let Some(s) = d.get(i + 1..i + 1 + n) else { return Skipped }; out.extend_from_slice(s); i += 1 + n }
        out
    };
    if loops.iter().any(|i| *i >= nv) { return Skipped }
    m.maps.insert(1, MapCh { tv: tv.data.chunks_exact(12).map(|c| [0, 4, 8].map(|o| f32le(c, o).unwrap())).collect(), loops });
    Done
}

/// Survivors of deletions recorded as positions in the shrinking list.
fn survivors(n: usize, del: &[u32]) -> Option<Vec<usize>> {
    if del.len() > n { return None }
    let mut t = vec![1i64; n + 1];
    t[0] = 0;
    for i in 1..=n { let p = i + (i & i.wrapping_neg()); if p <= n { t[p] += t[i] } }
    let mut gone = vec![false; n];
    let top = (n + 1).next_power_of_two();
    for (k, d) in del.iter().enumerate() {
        if *d as usize >= n - k { return None }
        let (mut node, mut rank, mut st) = (0, *d as i64 + 1, top);
        while st > 0 { let c = node + st; if c <= n && t[c] < rank { node = c; rank -= t[c] } st >>= 1 }
        gone[node] = true;
        let mut i = node + 1;
        while i <= n { t[i] -= 1; i += i & i.wrapping_neg() }
    }
    Some((0..n).filter(|i| !gone[*i]).collect())
}

pub fn edit_mesh(m: &mut PMesh, app: Option<&Chunk>) -> Outcome {
    let Some(l) = app.and_then(|a| a.first(0x2512)) else { return Done };
    if let Some(b) = l.first(0x4000) { return mesh_delta(m, &b) }
    let Some(d) = l.first(0x2765) else { return if l.kids().all(|c| matches!(c.id, 0x2740 | 0x2750 | 0x2755 | 0x2756)) { Done } else { Skipped } };
    if !(0..m.nf()).all(|f| m.range(f).len() == 3) { triangulate(m) }
    if d.kids().any(|c| matches!(c.id, 0x2770 | 0x2771 | 0x2772 | 0x2775 | 0x2776 | 0x2781)) { return Skipped }
    let n = |id| d.first(id).and_then(|c| c.u32()).unwrap_or(u32::MAX) as usize;
    if n(0x2820) != m.v.len() || n(0x2810) != m.nf() { return Skipped }
    let arr = |id| d.first(id).map(|c| c.u32s()).unwrap_or_default();
    let (Some(vs), Some(fs)) = (survivors(m.v.len(), &arr(0x2790)), survivors(m.nf(), &arr(0x2800))) else { return Skipped };
    if let Some(mv) = l.first(0x2760) {
        let f = mv.f32s();
        if f.len() != m.v.len() * 3 { return Skipped }
        for (v, o) in m.v.iter_mut().zip(f.chunks_exact(3)) { for c in 0..3 { v[c] += o[c] as f64 } }
    }
    let faces = arr(0x2780);
    if !faces.is_empty() && (faces.len() != fs.len() * 3 || faces.iter().any(|i| *i as usize >= vs.len())) { return Skipped }
    let keep: HashSet<usize> = fs.iter().copied().collect();
    m.retain_faces(|f| keep.contains(&f));
    let mut map = vec![0u32; m.v.len()];
    for (i, v) in vs.iter().enumerate() { map[*v] = i as u32 }
    m.v = vs.iter().map(|i| m.v[*i]).collect();
    if faces.is_empty() { for i in &mut m.loops { *i = map[*i as usize] } } else { m.loops = faces }
    let sm = arr(0x2840);
    if sm.len() == m.nf() { m.smg = sm }
    m.normals = None;
    Done
}

fn mesh_delta(m: &mut PMesh, b: &Chunk) -> Outcome {
    let known = [0x100u16, 0x110, 0x130, 0x140, 0x208, 0x300, 0x320, 0x324, 0x328, 0x340, 0x400, 0x410, 0x420, 0x2700];
    let n = |id| b.first(id).and_then(|c| c.u32()).unwrap_or(0) as usize;
    if n(0x100) != m.v.len() || b.kids().any(|c| !known.contains(&c.id)) { return Skipped }
    let rec = |id: u16, sz: usize| b.first(id).map(|c| (c.data.get(4..).unwrap_or(&[]), sz));
    if let Some((d, s)) = rec(0x130, 16) { for r in d.chunks_exact(s) { m.v.push([4, 8, 12].map(|o| f32le(r, o).unwrap() as f64)) } }
    if let Some((d, s)) = rec(0x140, 16) { for r in d.chunks_exact(s) {
        if let Some(v) = m.v.get_mut(u32le(r, 0).unwrap() as usize) { for c in 0..3 { v[c] += f32le(r, 4 + c * 4).unwrap() as f64 } }
    } }
    if let Some((d, s)) = rec(0x208, 24) {
        let nv = m.v.len() as u32;
        for r in d.chunks_exact(s) {
            let f = [4, 8, 12].map(|o| u32le(r, o).unwrap());
            if f.iter().any(|i| *i >= nv) { continue }
            for mp in m.maps.values_mut() { mp.tv.push([0.; 3]); let k = mp.tv.len() as u32 - 1; mp.loops.extend([k; 3]) }
            m.push(&f, u32le(r, 16).unwrap(), u16le(r, 22).unwrap());
        }
    }
    m.normals = None; m.vis.clear();
    Done
}

fn bits(c: &Chunk) -> Vec<bool> {
    let n = c.u32().unwrap_or(0) as usize;
    let d = c.data.get(4..).unwrap_or(&[]);
    (0..n.min(d.len() * 8)).map(|i| d[i / 8] >> (i % 8) & 1 == 1).collect()
}

/// Replay an Edit Poly history. Stops at the first operation it cannot reproduce.
pub fn edit_poly(m: &mut PMesh, app: Option<&Chunk>) -> Outcome {
    let Some(l) = app.and_then(|a| a.first(0x2512)) else { return Done };
    let mut ops: Vec<(u32, Option<Chunk>, Option<Chunk>)> = vec![];
    for c in l.kids() { match c.id {
        0x230 => ops.push((c.u32().unwrap_or(0), None, None)),
        0x234 => if let Some(o) = ops.last_mut() { o.1 = c.first(0x600) },
        0x238 => if let Some(o) = ops.last_mut() { o.2 = Some(c) },
        _ => {}
    } }
    let mut done = false;
    for (op, set, data) in ops {
        let sel = set.and_then(|s| s.path(&[0x400, 0x2700]).or_else(|| s.first(0x400))).map(|c| bits(&c)).unwrap_or_default();
        let par = |id: u16| set.and_then(|s| s.kids().find(|c| c.id == 0x410 && u16le(c.data, 0) == Some(id)).and_then(|c| i32le(c.data, 4)));
        let none = !sel.iter().any(|b| *b);
        let faces = sel.len() == m.nf();
        let stop = if done { Approx } else { Skipped };
        match op {
            10 | 11 if none => {}
            10 if sel.len() == m.v.len() => { let k: Vec<bool> = (0..m.nf()).map(|f| !m.face(f).iter().any(|i| sel[*i as usize])).collect(); m.retain_faces(|f| k[f]); compact(m) }
            11 if faces => { m.retain_faces(|f| !sel[f]); if par(26).unwrap_or(1) != 0 { compact(m) } }
            30 | 31 if none => {}
            53 => {
                let Some(d) = data else { continue };
                let mut hit = false;
                for c in d.kids().filter(|c| c.id == 0x12C4) { let f = c.f32s(); if f.len() == m.v.len() * 3 { hit = true; for (v, o) in m.v.iter_mut().zip(f.chunks_exact(3)) { for c in 0..3 { v[c] += o[c] as f64 } } } }
                if !hit { return stop }
            }
            69 if faces => { let (s, c) = (par(56).unwrap_or(0) as u32, par(57).unwrap_or(0) as u32); for (f, b) in sel.iter().enumerate() { if *b { m.smg[f] = (m.smg[f] & !c) | s } } }
            70 if faces => { let id = par(58).unwrap_or(0) as u16; for (f, b) in sel.iter().enumerate() { if *b { m.mat[f] = id } } }
            65 | 68 | 69 | 70 if none => {}
            _ => return stop,
        }
        done = true;
        m.normals = None;
    }
    Done
}

fn compact(m: &mut PMesh) {
    let mut used = vec![u32::MAX; m.v.len()];
    let mut out = vec![];
    for i in &m.loops { used[*i as usize] = 0 }
    for (i, u) in used.iter_mut().enumerate() { if *u == 0 { *u = out.len() as u32; out.push(m.v[i]) } }
    for i in &mut m.loops { *i = used[*i as usize] }
    m.v = out;
}

pub fn triangulate(m: &mut PMesh) {
    let mut o = PMesh { v: std::mem::take(&mut m.v), ..Default::default() };
    for (c, s) in &m.maps { o.maps.insert(*c, MapCh { tv: s.tv.clone(), loops: vec![] }); }
    m.v = std::mem::take(&mut o.v);
    let mut t = vec![];
    for f in 0..m.nf() {
        let r = m.range(f).start;
        m.tris(f, &mut t);
        for c in &t {
            let l = c.map(|i| r + i as usize);
            o.push(&l.map(|i| m.loops[i]), m.smg[f], m.mat[f]);
            for (ch, s) in &m.maps { o.maps.get_mut(ch).unwrap().loops.extend(l.map(|i| s.loops[i])) }
        }
    }
    o.v = std::mem::take(&mut m.v);
    *m = o;
}

pub fn smooth(m: &mut PMesh, p: &Params) -> Outcome {
    m.normals = None;
    if !p.on(0, false) { let b = p.i(2).unwrap_or(0) as u32; for s in &mut m.smg { *s = b } return Done }
    auto_smooth(m, p.f(1).unwrap_or(30f64.to_radians()));
    Done
}

/// Assign smoothing groups so faces meeting below `angle` share one.
fn auto_smooth(m: &mut PMesh, angle: f64) {
    let nrm: Vec<V3> = (0..m.nf()).map(|f| norm(m.normal(f))).collect();
    let mut adj: Vec<Vec<(u32, bool)>> = vec![vec![]; m.nf()];
    let mut edge: HashMap<(u32, u32), u32> = HashMap::new();
    let c = angle.cos();
    for f in 0..m.nf() { let l = m.face(f); for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        match edge.get(&(a.min(b), a.max(b))) { Some(g) => { let s = dot(nrm[f], nrm[*g as usize]) >= c - 1e-9; adj[f].push((*g, s)); adj[*g as usize].push((f as u32, s)) } None => { edge.insert((a.min(b), a.max(b)), f as u32); } }
    } }
    let mut g = vec![0u32; m.nf()];
    for s in 0..m.nf() {
        if g[s] != 0 { continue }
        let mut st = vec![s]; let mut comp = vec![]; let mut seen = HashSet::from([s]); let mut bad = 0u32;
        while let Some(f) = st.pop() { comp.push(f); for (o, sm) in &adj[f] { let o = *o as usize; if *sm { if g[o] == 0 && seen.insert(o) { st.push(o) } } else { bad |= g[o] } } }
        let bit = 1u32 << (!bad).trailing_zeros().min(31);
        for f in comp { g[f] = bit }
    }
    m.smg = g;
}

pub fn symmetry(m: &mut PMesh, p: &Params, giz: Mat, ctx: Mat, mirror_only: bool) -> Outcome {
    let ax = p.i(0).unwrap_or(0).clamp(0, 2) as usize;
    let (Some(ci), Some(gi)) = (ctx.inv(), giz.inv()) else { return Skipped };
    let (to, from) = (gi.mul(&ctx), ci.mul(&giz));
    let mut n = [0.; 3];
    n[ax] = if p.on(4, false) { -1. } else { 1. };
    m.transform(&to);
    m.normals = None;
    if !mirror_only && p.on(1, true) { crate::csg::clip(m, n, 0., false) }
    let mut o = m.clone();
    for v in &mut o.v { v[ax] = -v[ax] }
    o.flip();
    m.append(&o);
    if !mirror_only && p.on(2, true) {
        let t = p.f(3).unwrap_or(0.1).max(1e-6);
        for v in &mut m.v { if v[ax].abs() < t { v[ax] = 0. } }
        crate::prims::weld(m, 1e-7);
    }
    m.transform(&from);
    m.sanitize();
    Done
}

pub fn shell(m: &mut PMesh, p: &Params) -> Outcome {
    let (inner, outer) = (p.f(0).unwrap_or(0.), p.f(1).unwrap_or(1.));
    let mut vn = vec![[0.; 3]; m.v.len()];
    let mut edge: HashMap<(u32, u32), (u32, u32)> = HashMap::new();
    for f in 0..m.nf() {
        let n = norm(m.normal(f));
        let l = m.face(f);
        for i in 0..l.len() { vn[l[i] as usize] = add(vn[l[i] as usize], n); let e = (l[i], l[(i + 1) % l.len()]); if edge.remove(&(e.1, e.0)).is_none() { edge.insert(e, (f as u32, i as u32)); } }
    }
    let n = m.v.len() as u32;
    let mut back = m.clone();
    for (i, v) in back.v.iter_mut().enumerate() { *v = sub(*v, mul(norm(vn[i]), inner)) }
    back.flip();
    for (i, v) in m.v.iter_mut().enumerate() { *v = add(*v, mul(norm(vn[i]), outer)) }
    m.append(&back);
    let mut rim: Vec<_> = edge.into_iter().collect();
    rim.sort();
    for ((a, b), (f, _)) in rim {
        let mt = m.mat[f as usize];
        for mp in m.maps.values_mut() { mp.tv.push([0.; 3]); let k = mp.tv.len() as u32 - 1; mp.loops.extend([k; 4]) }
        m.push(&[b, a, a + n, b + n], 0, mt);
    }
    m.normals = None;
    Done
}

/// Join triangle pairs separated by an invisible edge, as 3ds Max does before subdividing.
pub fn quads(m: &mut PMesh) {
    if m.vis.len() != m.nf() { return }
    let mut e: HashMap<(u32, u32), (usize, usize)> = HashMap::new();
    let mut used = vec![false; m.nf()];
    let mut o = PMesh { v: m.v.clone(), ..Default::default() };
    for (c, s) in &m.maps { o.maps.insert(*c, MapCh { tv: s.tv.clone(), loops: vec![] }); }
    let hidden = |f: usize| { let h: Vec<usize> = (0..3).filter(|i| m.vis[f] >> i & 1 == 0).collect(); if h.len() == 1 { Some(h[0]) } else { None } };
    for f in 0..m.nf() { if let Some(i) = hidden(f) { let l = m.face(f); e.insert((l[i], l[(i + 1) % 3]), (f, i)); } }
    for f in 0..m.nf() {
        if used[f] { continue }
        used[f] = true;
        let r = m.range(f).start;
        let mut c = vec![r, r + 1, r + 2];
        if let Some(i) = hidden(f) {
            let (a, b) = (m.loops[r + i], m.loops[r + (i + 1) % 3]);
            if let Some((g, j)) = e.get(&(b, a)).copied() { if !used[g] && m.smg[g] == m.smg[f] && m.mat[g] == m.mat[f] {
                used[g] = true;
                let q = m.range(g).start;
                c = vec![r + (i + 1) % 3, r + (i + 2) % 3, r + i, q + (j + 2) % 3];
            } }
        }
        let l: Vec<u32> = c.iter().map(|i| m.loops[*i]).collect();
        o.push(&l, m.smg[f], m.mat[f]);
        for (ch, s) in &m.maps { o.maps.get_mut(ch).unwrap().loops.extend(c.iter().map(|i| s.loops[*i])) }
    }
    *m = o;
}

/// Catmull–Clark subdivision; map channels are interpolated linearly.
pub fn subdivide(m: &mut PMesh, iters: i32) -> Outcome {
    quads(m);
    let mut out = Done;
    for _ in 0..iters.clamp(0, 6) {
        if m.loops.len() > 3_000_000 { out = Approx; break }
        let (nv, nf) = (m.v.len(), m.nf());
        let fp: Vec<V3> = (0..nf).map(|f| { let l = m.face(f); mul(l.iter().fold([0.; 3], |a, i| add(a, m.v[*i as usize])), 1. / l.len() as f64) }).collect();
        let mut eid: HashMap<(u32, u32), u32> = HashMap::with_capacity(m.loops.len() / 2);
        let mut es: Vec<(u32, u32, V3, u32)> = vec![];
        let mut le = Vec::with_capacity(m.loops.len());
        for f in 0..nf { let l = m.face(f); for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            let k = *eid.entry((a.min(b), a.max(b))).or_insert_with(|| { es.push((a, b, [0.; 3], 0)); es.len() as u32 - 1 });
            es[k as usize].2 = add(es[k as usize].2, fp[f]);
            es[k as usize].3 += 1;
            le.push(k);
        } }
        let (mut q, mut r, mut n, mut bs, mut bn) = (vec![[0.; 3]; nv], vec![[0.; 3]; nv], vec![0u32; nv], vec![[0.; 3]; nv], vec![0u32; nv]);
        for f in 0..nf { for i in m.face(f) { q[*i as usize] = add(q[*i as usize], fp[f]); n[*i as usize] += 1 } }
        let mut ep = vec![];
        for (a, b, s, c) in &es {
            let mid = lerp(m.v[*a as usize], m.v[*b as usize], 0.5);
            for v in [*a as usize, *b as usize] { r[v] = add(r[v], mid); if *c != 2 { bs[v] = add(bs[v], mid); bn[v] += 1 } }
            ep.push(if *c == 2 { mul(add(mul(mid, 2.), *s), 0.25) } else { mid });
        }
        let mut o = PMesh::default();
        for v in 0..nv {
            let p = m.v[v];
            o.v.push(if n[v] == 0 { p } else if bn[v] == 2 && n[v] == 1 { p } else if bn[v] == 2 { add(mul(p, 0.5), mul(bs[v], 0.25)) } else if bn[v] > 0 { p } else {
                let k = n[v] as f64;
                mul(add(add(mul(q[v], 1. / k), mul(r[v], 2. / k)), mul(p, k - 3.)), 1. / k)
            });
        }
        o.v.extend(ep); o.v.extend(&fp);
        let (be, bf) = (nv as u32, (nv + es.len()) as u32);
        for f in 0..nf { let g = m.range(f); let k = g.len(); for i in 0..k {
            o.push(&[m.loops[g.start + i], be + le[g.start + i], bf + f as u32, be + le[g.start + (i + k - 1) % k]], m.smg[f], m.mat[f]);
        } }
        for (c, s) in &m.maps {
            let mut d = MapCh { tv: s.tv.clone(), loops: Vec::with_capacity(o.loops.len()) };
            for f in 0..nf { let g = m.range(f); let k = g.len() as u32;
                let t: Vec<[f32; 3]> = g.clone().map(|l| s.tv[s.loops[l] as usize]).collect();
                let b = d.tv.len() as u32;
                for i in 0..k as usize { let j = (i + 1) % k as usize; d.tv.push([0, 1, 2].map(|c| (t[i][c] + t[j][c]) / 2.)) }
                d.tv.push([0, 1, 2].map(|c| t.iter().map(|x| x[c]).sum::<f32>() / k as f32));
                for i in 0..k { d.loops.extend([s.loops[g.start + i as usize], b + i, b + k, b + (i + k - 1) % k]) }
            }
            o.maps.insert(*c, d);
        }
        *m = o;
    }
    m.normals = None;
    // The limit surface is smooth wherever the cage shared edges.
    if m.smg.iter().any(|s| *s != 0) || iters > 0 { for s in &mut m.smg { *s = 1 } }
    out
}

pub enum Warp { Bend, Taper, Twist }

pub fn warp(m: &mut PMesh, w: Warp, p: &Params, giz: Mat, ctx: Mat) -> Outcome {
    let axis = match w { Warp::Bend | Warp::Taper => p.i(2), _ => p.i(2) }.unwrap_or(2).clamp(0, 2);
    let align = match axis { 0 => Mat::rot(1, PI / 2.), 1 => Mat::rot(0, -PI / 2.), _ => Mat::ID };
    let mut g = giz.mul(&align);
    if let Warp::Bend = w { g = g.mul(&Mat::rot(2, p.f(1).unwrap_or(0.).to_radians())) }
    let (Some(ci), Some(gi)) = (ctx.inv(), g.inv()) else { return Skipped };
    let (to, from) = (gi.mul(&ctx), ci.mul(&g));
    m.transform(&to);
    let (lo, hi) = m.v.iter().fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v[2]), a.1.max(v[2])));
    let h = (hi - lo).max(1e-12);
    let amt = p.f(0).unwrap_or(0.);
    for v in &mut m.v {
        let [x, y, z] = *v;
        *v = match w {
            Warp::Bend => { let a = amt.to_radians(); if a.abs() < 1e-9 { continue } let r = h / a; let t = z / r; [r - (r - x) * t.cos(), y, (r - x) * t.sin()] }
            Warp::Taper => { let t = z / h; let k = 1. + amt * t + p.f(1).unwrap_or(0.) * t * (1. - t); [x * k, y * k, z] }
            Warp::Twist => { let a = amt.to_radians() * z / h; [x * a.cos() - y * a.sin(), x * a.sin() + y * a.cos(), z] }
        };
    }
    m.normals = None;
    m.transform(&from);
    Approx
}
