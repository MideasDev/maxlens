// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-FileCopyrightText: 2023-2026 Sebastian Schrand
// SPDX-FileCopyrightText: 2017-2022 Jens M. Plonka
// SPDX-FileCopyrightText: 2005-2018 Philippe Lagadec
// SPDX-FileCopyrightText: 2026 BlenderMax contributors
// SPDX-FileCopyrightText: 2026 FengLvv/io_scene_max contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Parametric primitives rebuilt from their parameters, in the object space
//! 3ds Max uses (standing on the pivot, Z up).
use crate::math::*;
use crate::mesh::*;
use crate::params::*;
use std::f64::consts::{PI, TAU};

fn segs(p: &Params, i: u16, d: i32, lo: i32) -> usize { p.i(i).unwrap_or(d).clamp(lo, 512) as usize }

pub struct Grid<'a> { pub m: &'a mut PMesh }

/// Flat patch: origin plus two edges, subdivided, facing `u × v`.
fn patch(m: &mut PMesh, o: V3, u: V3, v: V3, nu: usize, nv: usize, smg: u32, mat: u16) {
    let b = m.v.len() as u32;
    for j in 0..=nv { for i in 0..=nu {
        m.v.push(add(o, add(mul(u, i as f64 / nu as f64), mul(v, j as f64 / nv as f64))));
    } }
    let w = nu as u32 + 1;
    for j in 0..nv { for i in 0..nu {
        let a = b + j as u32 * w + i as u32;
        let t = |x: usize, y: usize| [x as f64 / nu as f64, y as f64 / nv as f64];
        m.push_uv(&[a, a + 1, a + w + 1, a + w], &[t(i, j), t(i + 1, j), t(i + 1, j + 1), t(i, j + 1)], smg, mat);
    } }
}

pub fn box_mesh(l: f64, w: f64, h: f64, ls: usize, ws: usize, hs: usize) -> PMesh {
    let mut m = PMesh::default();
    let (x, y) = (w / 2., l / 2.);
    patch(&mut m, [-x, -y, h], [w, 0., 0.], [0., l, 0.], ws, ls, 2, 0);
    patch(&mut m, [x, -y, 0.], [-w, 0., 0.], [0., l, 0.], ws, ls, 4, 1);
    patch(&mut m, [-x, y, 0.], [0., -l, 0.], [0., 0., h], ls, hs, 8, 2);
    patch(&mut m, [x, -y, 0.], [0., l, 0.], [0., 0., h], ls, hs, 16, 3);
    patch(&mut m, [-x, -y, 0.], [w, 0., 0.], [0., 0., h], ws, hs, 32, 4);
    patch(&mut m, [x, y, 0.], [-w, 0., 0.], [0., 0., h], ws, hs, 64, 5);
    if (l * w * h) < 0. { m.flip() }
    weld(&mut m, 1e-9);
    m
}

/// Merge coincident vertices, so operations that need connectivity work.
pub fn weld(m: &mut PMesh, rel: f64) {
    let ext = m.v.iter().flatten().fold(0f64, |a, b| a.max(b.abs())).max(1e-12);
    let q = 1. / (ext * rel.max(1e-12));
    let mut seen = std::collections::HashMap::new();
    let mut map = Vec::with_capacity(m.v.len());
    let mut out: Vec<V3> = vec![];
    for p in &m.v {
        let k = p.map(|c| (c * q).round() as i64);
        map.push(*seen.entry(k).or_insert_with(|| { out.push(*p); out.len() as u32 - 1 }));
    }
    m.v = out;
    for i in &mut m.loops { *i = map[*i as usize] }
}

/// Surface of revolution from an (r, z) profile running bottom to top on the outside.
/// Each profile edge carries (smoothing group, material, planar mapping).
fn revolve(prof: &[(f64, f64)], edge: &[(u32, u16, bool)], sides: usize, from: f64, to: f64, full: bool, vspan: (f64, f64), rmax: f64) -> PMesh {
    let mut m = PMesh::default();
    let cols = if full { sides } else { sides + 1 };
    let ang = |i: usize| from + (to - from) * i as f64 / sides as f64;
    let mut rows: Vec<Vec<u32>> = vec![];
    for (r, z) in prof {
        let b = m.v.len() as u32;
        if r.abs() < 1e-12 { m.v.push([0., 0., *z]); rows.push(vec![b; sides + 1]); continue }
        for i in 0..cols { let a = ang(i); m.v.push([r * a.cos(), r * a.sin(), *z]) }
        rows.push((0..=sides).map(|i| b + (i % cols) as u32).collect());
    }
    let dv = if (vspan.1 - vspan.0).abs() < 1e-12 { 1. } else { vspan.1 - vspan.0 };
    for (k, w) in rows.windows(2).enumerate() {
        let (sg, mt, planar) = edge[k];
        for i in 0..sides {
            let c = [w[0][i], w[0][i + 1], w[1][i + 1], w[1][i]];
            let uv: Vec<[f64; 2]> = (0..4).map(|q| if planar {
                let p = m.v[c[q] as usize];
                [0.5 + p[0] / (2. * rmax), 0.5 + p[1] / (2. * rmax)]
            } else {
                let z = if q < 2 { prof[k].1 } else { prof[k + 1].1 };
                [(i + (q == 1 || q == 2) as usize) as f64 / sides as f64, (z - vspan.0) / dv]
            }).collect();
            let mut f = vec![]; let mut t = vec![];
            for q in 0..4 { if f.last() != Some(&c[q]) && !(q == 3 && c[3] == c[0]) { f.push(c[q]); t.push(uv[q]) } }
            if f.len() > 2 { m.push_uv(&f, &t, sg, mt) }
        }
    }
    if !full {
        // Slice faces close the solid.
        for (col, rev) in [(0usize, false), (sides, true)] {
            let mut f: Vec<u32> = vec![];
            for r in &rows { if f.last() != Some(&r[col]) { f.push(r[col]) } }
            if f.first() == f.last() { f.pop(); }
            if !rev { f.reverse() }
            if f.len() > 2 {
                let uv: Vec<[f64; 2]> = f.iter().map(|i| { let p = m.v[*i as usize]; [0.5 + (p[0].hypot(p[1])) / (2. * rmax), (p[2] - vspan.0) / dv] }).collect();
                m.push_uv(&f, &uv, if rev { 8 } else { 16 }, if rev { 3 } else { 4 });
            }
        }
    }
    m
}

struct Slice { full: bool, from: f64, to: f64 }
fn slice(p: &Params, on: u16) -> Slice {
    let (a, b) = (p.f(on + 1).unwrap_or(0.), p.f(on + 2).unwrap_or(0.));
    if !p.on(on, false) || (a - b).abs() < 1e-9 { return Slice { full: true, from: PI / 2., to: PI / 2. + TAU } }
    let (lo, mut hi) = (b, a);
    while hi <= lo { hi += TAU }
    if hi - lo >= TAU - 1e-9 { return Slice { full: true, from: PI / 2., to: PI / 2. + TAU } }
    Slice { full: false, from: lo, to: hi }
}

/// Cylinder, cone and tube share this wall-and-caps builder.
fn frustum(r1: f64, r2: f64, h: f64, hs: usize, cs: usize, sides: usize, smooth: bool, s: Slice) -> PMesh {
    let mut p = vec![]; let mut e = vec![];
    for i in 0..cs { p.push((r1 * i as f64 / cs as f64, 0.)); e.push((1, 1, true)) }
    for i in 0..hs { let t = i as f64 / hs as f64; p.push((r1 + (r2 - r1) * t, h * t)); e.push((if smooth { 8 } else { 0 }, 2, false)) }
    for i in 0..cs { p.push((r2 * (1. - i as f64 / cs as f64), h)); e.push((1, 0, true)) }
    p.push((0., h));
    if r1.abs() < 1e-12 { let k = cs; p.drain(..k); e.drain(..k); }
    if r2.abs() < 1e-12 { p.truncate(p.len() - cs); e.truncate(e.len() - cs) }
    let mut m = revolve(&p, &e, sides, s.from, s.to, s.full, (0., h), r1.abs().max(r2.abs()).max(1e-9));
    if h < 0. { m.flip() }
    m
}

fn sphere(p: &Params) -> Option<PMesh> {
    // radius, segments, smooth, hemisphere, chop/squash, slice, from, to, base to pivot, mapping
    let r = p.f(0)?.abs();
    let sides = segs(p, 1, 32, 4);
    let smooth = if p.on(2, true) { 1 } else { 0 };
    let hemi = p.f(3).unwrap_or(0.).clamp(0., 1.);
    let rows = (sides / 2).max(2);
    let mut prof = vec![]; let mut e = vec![];
    let start = if hemi > 1e-6 && hemi < 0.99999 { (1. - 2. * hemi).acos() } else { 0. };
    let chop = p.i(4).unwrap_or(0) == 0;
    let low = -r * start.cos();
    if start > 0. { prof.push((0., low)); e.push((2, 1, true)); prof.push((r * start.sin(), low)) } else { prof.push((0., -r)) }
    let n = if start > 0. && !chop { rows } else { rows };
    for i in 1..=n {
        let a = if start > 0. && !chop { start + (PI - start) * i as f64 / n as f64 } else { PI * i as f64 / n as f64 };
        if a <= start + 1e-9 { continue }
        prof.push((if i == n { 0. } else { r * a.sin() }, -r * a.cos()));
        e.push((smooth, 1, false));
    }
    let s = slice(p, 5);
    let mut m = revolve(&prof, &e, sides, s.from, s.to, s.full, (-r, r), r.max(1e-9));
    // V follows the latitude angle, not the height.
    if let Some(c) = m.maps.get_mut(&1) { for (l, v) in m.loops.iter().zip(&c.loops) {
        let t = &mut c.tv[*v as usize];
        if start == 0. || m.v[*l as usize][2] > low + r * 1e-9 { t[1] = (1. - (m.v[*l as usize][2] / r).clamp(-1., 1.).acos() / PI) as f32 }
    } }
    if p.on(8, false) { for v in &mut m.v { v[2] -= low } }
    Some(m)
}

fn torus(p: &Params) -> Option<PMesh> {
    // radius 1, radius 2, rotation, twist, segments, sides, smooth, slice, from, to, mapping
    let (r1, r2) = (p.f(0)?, p.f(1)?);
    let (rot, twist) = (p.f(2).unwrap_or(0.), p.f(3).unwrap_or(0.));
    let (sg, sd) = (segs(p, 4, 24, 3), segs(p, 5, 12, 3));
    let kind = p.i(6).unwrap_or(0);
    let s = slice(p, 7);
    let mut m = PMesh::default();
    let cols = if s.full { sg } else { sg + 1 };
    for i in 0..cols {
        let t = i as f64 / sg as f64;
        let a = s.from + (s.to - s.from) * t;
        for j in 0..sd {
            let b = rot + twist * t + TAU * j as f64 / sd as f64;
            let r = r1 + r2 * b.cos();
            m.v.push([r * a.cos(), r * a.sin(), r2 * b.sin()]);
        }
    }
    for i in 0..sg { for j in 0..sd {
        let (i2, j2) = ((i + 1) % cols, (j + 1) % sd);
        let v = |a: usize, b: usize| (a * sd + b) as u32;
        let t = |a: usize, b: usize| [a as f64 / sg as f64, b as f64 / sd as f64];
        let g = match kind { 0 => 1, 1 => 1 << (j % 2), 2 => 1 << (i % 2), _ => 0 };
        m.push_uv(&[v(i, j), v(i2, j), v(i2, j2), v(i, j2)], &[t(i, j), t(i + 1, j), t(i + 1, j + 1), t(i, j + 1)], g, 0);
    } }
    if !s.full { for (c, rev) in [(0, true), (sg, false)] {
        let mut f: Vec<u32> = (0..sd).map(|j| (c * sd + j) as u32).collect();
        if !rev { f.reverse() }
        let uv: Vec<[f64; 2]> = (0..sd).map(|j| { let b = TAU * j as f64 / sd as f64; [0.5 + b.cos() / 2., 0.5 + b.sin() / 2.] }).collect();
        m.push_uv(&f, &uv, 0, 1);
    } }
    if r2 < 0. { m.flip() }
    Some(m)
}

fn tube(p: &Params) -> Option<PMesh> {
    let (a, b, h) = (p.f(0)?.abs(), p.f(1)?.abs(), p.f(2)?);
    let (ri, ro) = (a.min(b), a.max(b));
    let (sides, cs, hs) = (segs(p, 3, 18, 3), segs(p, 4, 1, 1), segs(p, 5, 5, 1));
    let g = if p.on(6, true) { 8 } else { 0 };
    let mut pr = vec![]; let mut e = vec![];
    for i in 0..cs { pr.push((ri + (ro - ri) * i as f64 / cs as f64, 0.)); e.push((1, 1, true)) }
    for i in 0..hs { pr.push((ro, h * i as f64 / hs as f64)); e.push((g, 2, false)) }
    for i in 0..cs { pr.push((ro + (ri - ro) * i as f64 / cs as f64, h)); e.push((1, 0, true)) }
    for i in 0..=hs { pr.push((ri, h * (1. - i as f64 / hs as f64))); e.push((g, 3, false)) }
    e.pop();
    let s = slice(p, 7);
    let mut m = revolve(&pr, &e, sides, s.from, s.to, s.full, (0., h), ro.max(1e-9));
    weld(&mut m, 1e-9);
    if h < 0. { m.flip() }
    Some(m)
}

fn capsule(p: &Params) -> Option<PMesh> {
    let (r, h) = (p.f(0)?.abs(), p.f(1)?);
    let (sides, hs) = (segs(p, 3, 24, 3), segs(p, 4, 1, 1));
    let g = p.on(5, true) as u32;
    let c = if p.on(2, false) { h.abs() } else { (h.abs() - 2. * r).max(0.) };
    let q = (sides / 4).max(2);
    let mut pr = vec![(0., 0.)];
    for i in 1..=q { let a = PI / 2. * (i as f64 / q as f64 - 1.); pr.push((r * a.cos(), r * (1. + a.sin()))) }
    if c > 0. { for i in 1..=hs { pr.push((r, r + c * i as f64 / hs as f64)) } }
    for i in 1..q { let a = PI / 2. * i as f64 / q as f64; pr.push((r * a.cos(), r + c + r * a.sin())) }
    pr.push((0., 2. * r + c));
    let s = slice(p, 6);
    let mut m = revolve(&pr, &vec![(g, 0, false); pr.len()], sides, s.from, s.to, s.full, (0., 2. * r + c), r.max(1e-9));
    if h < 0. { for v in &mut m.v { v[2] = -v[2] } m.flip() }
    Some(m)
}

fn geosphere(p: &Params) -> Option<PMesh> {
    let (r, n, kind) = (p.f(0)?.abs(), segs(p, 1, 4, 1).min(100), p.i(2).unwrap_or(2));
    let (hemi, g, base) = (p.on(3, false), p.on(4, true) as u32, p.on(5, false));
    let (bv, bf): (Vec<V3>, Vec<[usize; 3]>) = match kind {
        0 => {
            let k = (8f64 / 9.).sqrt();
            let c = |a: f64| [k * a.cos(), k * a.sin(), -1. / 3.];
            (vec![[0., 0., 1.], c(0.), c(TAU / 3.), c(2. * TAU / 3.)], vec![[0, 1, 2], [0, 2, 3], [0, 3, 1], [1, 3, 2]])
        }
        1 => (vec![[0., 0., 1.], [1., 0., 0.], [0., 1., 0.], [-1., 0., 0.], [0., -1., 0.], [0., 0., -1.]],
              vec![[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 1], [5, 2, 1], [5, 3, 2], [5, 4, 3], [5, 1, 4]]),
        _ => {
            let (z, k) = (1. / 5f64.sqrt(), 2. / 5f64.sqrt());
            let mut v = vec![[0., 0., 1.]];
            for i in 0..5 { let a = TAU * i as f64 / 5.; v.push([k * a.cos(), k * a.sin(), z]) }
            for i in 0..5 { let a = TAU * (i as f64 + 0.5) / 5.; v.push([k * a.cos(), k * a.sin(), -z]) }
            v.push([0., 0., -1.]);
            let mut f = vec![];
            for i in 0..5 { let j = (i + 1) % 5; f.extend([[0, 1 + i, 1 + j], [1 + i, 6 + i, 1 + j], [1 + j, 6 + i, 6 + j], [11, 6 + j, 6 + i]]) }
            (v, f)
        }
    };
    let mut m = PMesh::default();
    for t in bf {
        let c = t.map(|i| bv[i]);
        let b = m.v.len() as u32;
        let id = |i: usize, j: usize| b + (j * (2 * n + 3 - j) / 2 + i) as u32;
        for j in 0..=n { for i in 0..=n - j {
            let (u, w) = (i as f64 / n as f64, j as f64 / n as f64);
            m.v.push(norm(add(mul(c[0], 1. - u - w), add(mul(c[1], u), mul(c[2], w)))));
        } }
        for j in 0..n { for i in 0..n - j {
            let mut f = vec![[id(i, j), id(i + 1, j), id(i, j + 1)]];
            if i + j + 1 < n { f.push([id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)]) }
            for f in f {
                let mut us = f.map(|k| { let v = m.v[k as usize]; [v[1].atan2(v[0]) / TAU + 0.5, 0.5 + v[2].clamp(-1., 1.).asin() / PI] });
                let hi = us.iter().fold(0f64, |a, b| a.max(b[0]));
                for u in &mut us { if hi - u[0] > 0.5 { u[0] += 1. } }
                m.push_uv(&f, &us, g, 0);
            }
        } }
    }
    weld(&mut m, 1e-7);
    if hemi {
        crate::csg::clip(&mut m, [0., 0., 1.], 0., true);
        weld(&mut m, 1e-7);
    }
    let up = if base && !hemi { 1. } else { 0. };
    for v in &mut m.v { v[2] += up; *v = mul(*v, r) }
    Some(m)
}

fn arc(k: usize, n: usize) -> (f64, f64) { if k == 0 { (1., 0.) } else if k == n { (0., 1.) } else { let a = PI / 2. * k as f64 / n as f64; (a.cos(), a.sin()) } }

fn chamfer_box(p: &Params) -> Option<PMesh> {
    let (l, w, h) = (p.f(0)?.abs(), p.f(1)?.abs(), p.f(2)?);
    let f = p.f(3)?.max(0.).min(l / 2.).min(w / 2.).min(h.abs() / 2.);
    let (ls, ws, hs, fs) = (segs(p, 4, 1, 1), segs(p, 5, 1, 1), segs(p, 6, 1, 1), segs(p, 7, 3, 1));
    let smooth = p.on(8, true);
    if f < 1e-9 * l.max(w) { return Some(box_mesh(l, w, h, ls, ws, hs)) }
    // Axis samples: rounded edge, flat part, rounded edge. Shell of the resulting lattice.
    let ax = |size: f64, seg: usize| -> Vec<(f64, f64)> {
        // (flat coordinate, direction in −1..1)
        let k = size / 2. - f;
        let mut v: Vec<(f64, f64)> = (0..fs).map(|i| (-k, -(PI / 4. * (1. - i as f64 / fs as f64)).tan())).collect();
        v.extend((0..=seg).map(|i| (-k + 2. * k * i as f64 / seg as f64, 0.)));
        v.extend((1..=fs).map(|i| (k, (PI / 4. * i as f64 / fs as f64).tan())));
        v
    };
    let (xs, ys, zs) = (ax(w, ws), ax(l, ls), ax(h.abs(), hs));
    let mut m = PMesh::default();
    let place = |x: (f64, f64), y: (f64, f64), z: (f64, f64)| {
        let d = norm([x.1, y.1, z.1]);
        [x.0 + f * d[0], y.0 + f * d[1], z.0 + f * d[2] + h.abs() / 2.]
    };
    for axis in 0..3 { for side in [-1., 1.] {
        let (us, vs) = match axis { 0 => (&ys, &zs), 1 => (&zs, &xs), _ => (&xs, &ys) };
        let ext = match axis { 0 => w, 1 => l, _ => h.abs() } / 2. - f;
        let b = m.v.len() as u32;
        for v in vs { for u in us {
            let e = (side * ext, side);
            m.v.push(match axis { 0 => place(e, *u, *v), 1 => place(*v, e, *u), _ => place(*u, *v, e) });
        } }
        let (nu, nv) = (us.len(), vs.len());
        for j in 0..nv - 1 { for i in 0..nu - 1 {
            let a = b + (j * nu + i) as u32;
            let mut q = [a, a + 1, a + nu as u32 + 1, a + nu as u32];
            let t = |i: usize, j: usize| [i as f64 / (nu - 1) as f64, j as f64 / (nv - 1) as f64];
            let mut uv = [t(i, j), t(i + 1, j), t(i + 1, j + 1), t(i, j + 1)];
            if side < 0. { q.reverse(); uv.reverse() }
            m.push_uv(&q, &uv, smooth as u32, 0);
        } }
    } }
    weld(&mut m, 1e-8);
    if h < 0. { for v in &mut m.v { v[2] = -v[2] } m.flip() }
    Some(m)
}

fn chamfer_cyl(p: &Params) -> Option<PMesh> {
    let (r, h) = (p.f(0)?.abs(), p.f(1)?);
    let f = p.f(2)?.max(0.).min(r).min(h.abs() / 2.);
    let (hs, fs, sides, cs) = (segs(p, 3, 1, 1), segs(p, 4, 1, 1), segs(p, 5, 12, 3), segs(p, 6, 1, 1));
    let sm = p.on(7, true);
    let g = |a: u32| if sm { if fs > 1 { 4 } else { a } } else { 0 };
    let ha = h.abs();
    let mut pr = vec![]; let mut e = vec![];
    for i in 0..cs { pr.push(((r - f) * i as f64 / cs as f64, 0.)); e.push((g(4), 0, true)) }
    for k in 0..fs { let (c, s) = arc(k, fs); pr.push((r - f + f * s, f - f * c)); e.push((g(8), 0, false)) }
    for i in 0..hs { pr.push((r, f + (ha - 2. * f) * i as f64 / hs as f64)); e.push((g(16), 0, false)) }
    for k in 0..fs { let (c, s) = arc(k, fs); pr.push((r - f + f * c, ha - f + f * s)); e.push((g(8), 0, false)) }
    for i in 0..=cs { pr.push(((r - f) * (1. - i as f64 / cs as f64), ha)); e.push((g(4), 0, true)) }
    let s = slice(p, 8);
    let mut m = revolve(&pr, &e, sides, s.from, s.to, s.full, (0., ha), r.max(1e-9));
    weld(&mut m, 1e-9);
    if h < 0. { for v in &mut m.v { v[2] = -v[2] } m.flip() }
    Some(m)
}

fn pyramid(p: &Params) -> Option<PMesh> {
    // width, depth, height, width/depth/height segments
    let (w, d, h) = (p.f(0)?, p.f(1)?, p.f(2)?);
    let (ws, ds, hs) = (segs(p, 3, 1, 1), segs(p, 4, 1, 1), segs(p, 5, 1, 1));
    let mut m = PMesh::default();
    let (x, y) = (w / 2., d / 2.);
    let c = [[-x, -y], [x, -y], [x, y], [-x, y]];
    for s in 0..4 {
        let (a, b) = (c[s], c[(s + 1) % 4]);
        let n = if s % 2 == 0 { ws } else { ds };
        let base = m.v.len() as u32;
        for j in 0..=hs { let t = j as f64 / hs as f64; for i in 0..=n {
            let k = i as f64 / n as f64;
            m.v.push([(a[0] + (b[0] - a[0]) * k) * (1. - t), (a[1] + (b[1] - a[1]) * k) * (1. - t), h * t]);
        } }
        let wd = n as u32 + 1;
        for j in 0..hs { for i in 0..n {
            let q = base + j as u32 * wd + i as u32;
            let t = |i: usize, j: usize| { let v = j as f64 / hs as f64; [0.5 + (i as f64 / n as f64 - 0.5) * (1. - v), v] };
            if j + 1 == hs { m.push_uv(&[q, q + 1, q + wd], &[t(i, j), t(i + 1, j), t(i, j + 1)], 2 << s, s as u16) }
            else { m.push_uv(&[q, q + 1, q + wd + 1, q + wd], &[t(i, j), t(i + 1, j), t(i + 1, j + 1), t(i, j + 1)], 2 << s, s as u16) }
        } }
    }
    // The base is a fan around its centre.
    let hub = m.v.len() as u32;
    m.v.push([0.; 3]);
    let mut rim = vec![];
    for s in 0..4 { let (a, b) = (c[s], c[(s + 1) % 4]); let n = if s % 2 == 0 { ws } else { ds }; for i in 0..n { let k = i as f64 / n as f64; rim.push(m.v.len() as u32); m.v.push([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, 0.]) } }
    for i in 0..rim.len() {
        let f = [hub, rim[(i + 1) % rim.len()], rim[i]];
        let uv = f.map(|i| { let p = m.v[i as usize]; [0.5 - p[0] / w, 0.5 + p[1] / d] });
        m.push_uv(&f, &uv, 32, 4);
    }
    weld(&mut m, 1e-9);
    if w * d * h < 0. { m.flip() }
    Some(m)
}

fn put(m: &mut PMesh, lo: V3, hi: V3, mat: u16) {
    let s = sub(hi, lo);
    if s.iter().any(|c| *c <= 1e-9) { return }
    let mut b = box_mesh(s[1], s[0], s[2], 1, 1, 1);
    b.transform(&Mat::translate([(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2., lo[2]]));
    for x in &mut b.mat { *x = mat }
    m.append(&b);
}

/// A frame with an opening: posts at both ends, rails top and (optionally) bottom.
fn ring(m: &mut PMesh, x: [f64; 2], y: [f64; 2], z: [f64; 2], fx: f64, top: f64, bottom: f64, mat: u16) {
    put(m, [x[0], y[0], z[0]], [x[0] + fx, y[1], z[1]], mat);
    put(m, [x[1] - fx, y[0], z[0]], [x[1], y[1], z[1]], mat);
    put(m, [x[0] + fx, y[0], z[1] - top], [x[1] - fx, y[1], z[1]], mat);
    if bottom > 0. { put(m, [x[0] + fx, y[0], z[0]], [x[1] - fx, y[1], z[0] + bottom], mat) }
}

/// Doors and windows keep their height along local Y.
fn upright(mut m: PMesh) -> PMesh { m.transform(&Mat::rot(0, -PI / 2.)); m }

/// AEC pivot door: frame, stiles, rails and panel. Panel subdivisions are simplified.
fn door(p: &Params) -> Option<PMesh> {
    let (h, w, d) = (p.f(0)?.abs(), p.f(1)?.abs(), p.f(2)?.abs());
    let open = p.f(6).unwrap_or(0.);
    let frame = p.f(8).unwrap_or(2.).min(w / 4.);
    let fd = p.f(9).unwrap_or(1.);
    let off = p.f(10).unwrap_or(0.);
    let (th, stile, bottom) = (p.f(12).unwrap_or(d / 2.), p.f(13).unwrap_or(w * 0.05), p.f(14).unwrap_or(h * 0.06));
    let mut m = PMesh::default();
    let (x, y) = ([0., w], [-fd, d + fd]);
    ring(&mut m, x, y, [0., h], frame, frame, 0., 0);
    let mut leaf = PMesh::default();
    let (lx, ly) = ([frame, w - frame], [off, off + th]);
    ring(&mut leaf, lx, ly, [0., h - frame], stile, stile, bottom, 1);
    let g = p.f(19).unwrap_or(th / 4.).min(th);
    put(&mut leaf, [lx[0] + stile, off + (th - g) / 2., bottom], [lx[1] - stile, off + (th + g) / 2., h - frame - stile], 2);
    if open.abs() > 1e-6 {
        let pv = [frame, off, 0.];
        leaf.transform(&Mat::translate(pv).mul(&Mat::rot(2, open.to_radians())).mul(&Mat::translate(mul(pv, -1.))));
    }
    m.append(&leaf);
    Some(m)
}

fn window(p: &Params) -> Option<PMesh> {
    let (h, w, d) = (p.f(0)?.abs(), p.f(1)?.abs(), p.f(2)?.abs());
    let (fh, fv, ft) = (p.f(3).unwrap_or(1.), p.f(4).unwrap_or(1.), p.f(5).unwrap_or(d / 4.));
    let (gt, rail, n) = (p.f(6).unwrap_or(ft / 4.), p.f(7).unwrap_or(1.), segs(p, 8, 1, 1).min(20));
    let mut m = PMesh::default();
    ring(&mut m, [0., w], [0., d], [0., h], fv.min(w / 3.), fh.min(h / 3.), fh.min(h / 3.), 0);
    let (z0, z1) = (fh, h - fh);
    for i in 0..n {
        let (a, b) = (z0 + (z1 - z0) * i as f64 / n as f64, z0 + (z1 - z0) * (i + 1) as f64 / n as f64);
        ring(&mut m, [fv, w - fv], [d / 2. - ft / 2., d / 2. + ft / 2.], [a, b], rail, rail, rail, 1);
        put(&mut m, [fv + rail, d / 2. - gt / 2., a + rail], [w - fv - rail, d / 2. + gt / 2., b - rail], 3);
    }
    Some(m)
}

/// Build a primitive, or `None` when the class is not a known one.
/// The second value marks geometry that only approximates 3ds Max's.
pub fn build(id: u64, name: &str, p: &Params) -> Option<(PMesh, bool)> {
    let exact = |m: Option<PMesh>| m.map(|m| (m, false));
    match id {
        0x10 => exact(Some(box_mesh(p.f(0)?, p.f(1)?, p.f(2)?, segs(p, 3, 1, 1), segs(p, 4, 1, 1), segs(p, 5, 1, 1)))),
        0x11 => exact(sphere(p)),
        0x12 => { let r = p.f(0)?.abs(); exact(Some(frustum(r, r, p.f(1)?, segs(p, 2, 5, 1), segs(p, 3, 1, 1), segs(p, 4, 18, 3), p.on(5, true), slice(p, 6)))) }
        0x20 => exact(torus(p)),
        0xA86C23DD => exact(Some(frustum(p.f(0)?, p.f(1)?, p.f(2)?, segs(p, 3, 5, 1), segs(p, 4, 1, 1), segs(p, 5, 24, 3), p.on(6, true), slice(p, 7)))),
        0x7B21 => exact(tube(p)),
        0x77566F65081F1DFC => {
            let (l, w) = (p.f(0)?, p.f(1)?);
            let mut m = PMesh::default();
            patch(&mut m, [-w / 2., -l / 2., 0.], [w, 0., 0.], [0., l, 0.], segs(p, 2, 1, 1), segs(p, 3, 1, 1), 1, 0);
            exact(Some(m))
        }
        0x4BF37B1076BF318A => exact(pyramid(p)),
        0x00007F9E00000000 => exact(geosphere(p)),
        0x79C939A96D3D77AC => exact(capsule(p)),
        0x48EA0F971AD73F40 => exact(chamfer_box(p)),
        0x21A446A17B9A546E => exact(chamfer_cyl(p)),
        0x19BF003E29360AE0 => door(p).map(|m| (upright(m), true)),
        _ if name == "Awning" => window(p).map(|m| (upright(m), true)),
        _ => None,
    }
}
