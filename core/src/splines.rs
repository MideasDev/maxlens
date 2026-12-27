// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-FileCopyrightText: 2023-2026 Sebastian Schrand
// SPDX-FileCopyrightText: 2017-2022 Jens M. Plonka
// SPDX-FileCopyrightText: 2005-2018 Philippe Lagadec
// SPDX-FileCopyrightText: 2026 BlenderMax contributors
// SPDX-FileCopyrightText: 2026 FengLvv/io_scene_max contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Shapes: Bézier splines, text outlines, and the modifiers that turn them into meshes.
use crate::chunk::*;
use crate::math::*;
use crate::mesh::*;
use crate::ole::*;
use crate::params::*;
use std::f64::consts::{PI, TAU};

#[derive(Clone)]
pub struct Knot { pub p: V3, pub i: V3, pub o: V3, pub line: bool }
#[derive(Clone)]
pub struct Spline { pub k: Vec<Knot>, pub closed: bool, /// Outlines only cut holes in others of the same group (one per letter).
    pub group: u32 }
#[derive(Clone)]
pub struct Shape { pub s: Vec<Spline>, pub steps: Option<u32>, pub optimize: bool }
#[derive(Clone)]
pub struct Line { pub p: Vec<V3>, pub sharp: Vec<bool>, pub closed: bool, pub group: u32 }

fn container<'a>(c: &Chunk<'a>, d: usize) -> Option<Chunk<'a>> {
    if c.kids().any(|k| k.container && k.first(0x2900).is_some()) { return Some(*c) }
    if d > 6 { return None }
    c.kids().filter(|k| k.container).find_map(|k| container(&k, d + 1))
}

/// Read the BezierShape stored somewhere below `c`.
pub fn stored(c: &Chunk) -> Option<Shape> {
    let b = container(c, 0)?;
    let mut s = vec![];
    for k in b.kids().filter(|k| k.first(0x2900).is_some()) {
        let n = k.first(0x2900)?.u32()? as usize;
        let mut v = vec![];
        let v3 = |d: &[u8], o: usize| -> Option<V3> { Some([f32le(d, o)? as f64, f32le(d, o + 4)? as f64, f32le(d, o + 8)? as f64]) };
        if let Some(r) = k.first(0x290A) {
            for r in r.data.chunks_exact(52).take(n) {
                let (p, i, o) = (v3(r, 12)?, v3(r, 24)?, v3(r, 36)?);
                v.push(Knot { p, i, o, line: u32le(r, 4)? == 1 });
            }
        } else if let (Some(a), Some(r)) = (k.first(0x2908), k.first(0x290C)) {
            for (a, r) in a.data.chunks_exact(12).zip(r.data.chunks_exact(36)).take(n) {
                v.push(Knot { p: v3(r, 0)?, i: v3(r, 12)?, o: v3(r, 24)?, line: u32le(a, 4)? == 1 });
            }
        }
        let closed = k.first(0x290D).and_then(|c| c.u32()).unwrap_or(0) & 1 == 1;
        if v.len() > 1 { s.push(Spline { k: v, closed, group: 0 }) }
    }
    if s.is_empty() { return None }
    let st = b.first(0x1050).and_then(|c| c.u32()).unwrap_or(6);
    Some(Shape { s, steps: if st > 100 { None } else { Some(st) }, optimize: b.first(0x1060).and_then(|c| c.u32()).unwrap_or(1) != 0 })
}

fn poly(p: Vec<[f64; 2]>) -> Spline {
    Spline { k: p.into_iter().map(|p| { let v = [p[0], p[1], 0.]; Knot { p: v, i: v, o: v, line: true } }).collect(), closed: true, group: 0 }
}
fn ellipse(a: f64, b: f64) -> Spline {
    let c = 0.5522847498;
    let q = [([a, 0.], [0., b * c]), ([0., b], [-a * c, 0.]), ([-a, 0.], [0., -b * c]), ([0., -b], [a * c, 0.])];
    Spline { k: q.iter().map(|(p, t)| Knot { p: [p[0], p[1], 0.], i: [p[0] - t[0], p[1] - t[1], 0.], o: [p[0] + t[0], p[1] + t[1], 0.], line: false }).collect(), closed: true, group: 0 }
}

/// Shapes that keep only their parameters.
pub fn parametric(id: u64, p: &Params) -> Option<Shape> {
    let s = match id {
        0x1065 => {
            let (y, x) = (p.f(0)? / 2., p.f(1)? / 2.);
            let r = p.f(2).unwrap_or(0.).abs().min(x.abs()).min(y.abs());
            if r < 1e-9 { vec![poly(vec![[x, y], [-x, y], [-x, -y], [x, -y]])] } else {
                let c = r * 0.4477152502;
                let mut k = vec![];
                for (sx, sy) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)] {
                    let (cx, cy) = (sx * x, sy * y);
                    let a = Knot { p: [cx, cy - sy * r, 0.], i: [cx, cy - sy * r, 0.], o: [cx, cy - sy * c, 0.], line: false };
                    let b = Knot { p: [cx - sx * r, cy, 0.], i: [cx - sx * c, cy, 0.], o: [cx - sx * r, cy, 0.], line: false };
                    if sx * sy > 0. { k.push(a); k.push(b) } else {
                        k.push(Knot { i: b.o, o: b.i, ..b });
                        k.push(Knot { i: a.o, o: a.i, ..a });
                    }
                }
                vec![Spline { k, closed: true, group: 0 }]
            }
        }
        0x1999 => { let r = p.f(0)?; vec![ellipse(r, r)] }
        0x1097 => vec![ellipse(p.f(1)? / 2., p.f(0)? / 2.)],
        0x1060 => { let (a, b) = (p.f(0)?, p.f(1)?); vec![ellipse(a, a), ellipse(b, b)] }
        0x1050 => {
            let n = p.i(1).unwrap_or(6).clamp(3, 200);
            if p.on(3, false) { let r = p.f(0)?; vec![ellipse(r, r)] } else { vec![poly((0..n).map(|i| { let a = TAU * i as f64 / n as f64; [p.f(0).unwrap() * a.cos(), p.f(0).unwrap() * a.sin()] }).collect())] }
        }
        0x1995 => {
            let (a, b, n) = (p.f(0)?, p.f(1)?, p.i(2).unwrap_or(6).clamp(3, 200));
            let d = p.f(3).unwrap_or(0.);
            vec![poly((0..2 * n).map(|i| { let t = PI * i as f64 / n as f64 + if i % 2 == 1 { d } else { 0. }; let r = if i % 2 == 0 { a } else { b }; [r * t.cos(), r * t.sin()] }).collect())]
        }
        _ => return None,
    };
    Some(Shape { s, steps: Some(6), optimize: true })
}

/// Text: lay out the cached glyph outlines, one Bézier shape per character.
pub fn text(o: &Chunk, p: &Params, inter: Option<&Params>) -> Option<Shape> {
    let counted = |id: u16| o.first(id).and_then(|c| {
        let n = u32le(c.data, 0)? as usize;
        c.data.get(4..).map(|d| utf16(&d[..n.min(d.len())]))
    });
    let s = counted(0x1015).or_else(|| o.first(0x1010).map(|c| {
        let n = u16le(c.data, 0).unwrap_or(0) as usize;
        crate::scene::ansi(c.data.get(2..).map(|d| &d[..n.min(d.len())]).unwrap_or(&[]))
    }))?;
    let mut glyphs = std::collections::HashMap::new();
    for g in o.kids().filter(|c| c.id == 0x1030 && c.container) {
        let ch = g.first(0x1000)?.u32()?;
        let adv = f32le(g.first(0x1010)?.data, 0)? as f64;
        glyphs.insert(ch, (adv, g.first(0x1020).and_then(|c| stored(&c))));
    }
    if glyphs.is_empty() { return None }
    // Newer files index outlines by font glyph and list the glyphs of the string separately.
    let mut codes: Vec<u32> = s.encode_utf16().map(|c| c as u32).collect();
    if let Some(q) = o.first(0x1035).map(|c| c.data) {
        let n = u32le(q, 0).unwrap_or(0) as usize;
        let g: Vec<u32> = q.get(4..).unwrap_or(&[]).chunks_exact(5).take(n).map(|c| u32le(c, 0).unwrap()).collect();
        if g.len() == codes.len() { for (c, g) in codes.iter_mut().zip(g) { if *c != 10 && *c != 13 { *c = g } } }
    }
    let size = p.f(0)?;
    let (kern, lead) = (p.f(1).unwrap_or(0.), p.f(2).unwrap_or(0.));
    let lines: Vec<Vec<u32>> = codes.split(|c| *c == 10).map(|l| l.iter().copied().filter(|c| *c != 13).collect()).collect();
    // 0 left, 1 centre, 2 right, 3 justified
    let align = o.first(0x1080).and_then(|c| c.u32()).unwrap_or(0);
    // Outlines are cached for a font 1000 units tall; the first baseline sits on y = 0.
    let k = size / 1000.;
    let adv = |c: &u32| glyphs.get(c).map_or(0., |g| g.0) * k + kern;
    let blank = |c: &u32| glyphs.get(c).map_or(true, |g| g.1.is_none());
    let lines: Vec<Vec<u32>> = lines.into_iter().map(|mut l| { while l.last().is_some_and(|c| blank(c)) { l.pop(); } l }).collect();
    let width = |l: &[u32]| l.iter().map(adv).sum::<f64>() - kern;
    let wmax = lines.iter().map(|l| width(l)).fold(0., f64::max);
    let mut s = vec![];
    let (mut y, mut group) = (0., 0);
    for l in &lines {
        let gap = if align == 3 && l.len() > 1 { (wmax - width(l)) / (l.len() - 1) as f64 } else { 0. };
        let mut x = match align { 1 => (wmax - width(l)) / 2., 2 => wmax - width(l), _ => 0. };
        for c in l {
            for sp in glyphs.get(c).and_then(|g| g.1.as_ref()).iter().flat_map(|g| &g.s) {
                let t = |p: V3| [p[0] * k + x, p[1] * k + y, 0.];
                s.push(Spline { k: sp.k.iter().map(|q| Knot { p: t(q.p), i: t(q.i), o: t(q.o), line: q.line }).collect(), closed: sp.closed, group });
            }
            group += 1;
            x += adv(c) + gap;
        }
        y -= size + lead;
    }
    if s.is_empty() { return None }
    // Horizontally the text is centred on its pivot.
    let (lo, hi) = sample(&s, Some(6), true).iter().flat_map(|l| l.p.iter()).fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
    let d = [-(lo + hi) / 2., 0., 0.];
    for sp in &mut s { for q in &mut sp.k { q.p = add(q.p, d); q.i = add(q.i, d); q.o = add(q.o, d) } }
    let steps = match inter { Some(i) if i.on(2, false) => None, Some(i) => Some(i.i(0).unwrap_or(6).clamp(0, 100) as u32), _ => Some(6) };
    Some(Shape { s, steps, optimize: inter.map_or(true, |i| i.on(1, true)) })
}

fn first_dir(v: [V3; 3]) -> Option<V3> { v.into_iter().find(|d| len(*d) > 1e-9).map(norm) }

pub fn sample(s: &[Spline], steps: Option<u32>, optimize: bool) -> Vec<Line> {
    s.iter().filter_map(|s| {
        let n = s.k.len();
        let ns = if s.closed { n } else { n - 1 };
        let seg: Vec<([V3; 4], bool)> = (0..ns).map(|i| {
            let (a, b) = (&s.k[i], &s.k[(i + 1) % n]);
            if a.line { return ([a.p, lerp(a.p, b.p, 1. / 3.), lerp(a.p, b.p, 2. / 3.), b.p], true) }
            let c = sub(b.p, a.p);
            let l = len(c);
            let st = l > 1e-9 && [a.o, b.i].iter().all(|q| { let d = sub(*q, a.p); let t = dot(d, c) / (l * l); len(cross(d, c)) <= 1e-6 * l * l && t > -1e-6 && t < 1. + 1e-6 });
            ([a.p, a.o, b.i, b.p], st)
        }).collect();
        let mut l = Line { p: vec![], sharp: vec![], closed: s.closed, group: s.group };
        for (i, (p, straight)) in seg.iter().enumerate() {
            let corner = (s.closed || i > 0) && {
                let b = seg[(i + ns - 1) % ns].0;
                match (first_dir([sub(b[3], b[2]), sub(b[3], b[1]), sub(b[3], b[0])]), first_dir([sub(p[1], p[0]), sub(p[2], p[0]), sub(p[3], p[0])])) {
                    (Some(a), Some(b)) => dot(a, b) < 5f64.to_radians().cos(),
                    _ => false,
                }
            };
            l.p.push(p[0]);
            l.sharp.push(corner);
            let k = if *straight && (optimize || steps.is_none()) { 0 } else if let Some(s) = steps { s } else {
                let d = [sub(p[1], p[0]), sub(p[2], p[1]), sub(p[3], p[2])].map(norm);
                let t = dot(d[0], d[1]).clamp(-1., 1.).acos() + dot(d[1], d[2]).clamp(-1., 1.).acos();
                ((t / 7.5f64.to_radians()).ceil() as u32).saturating_sub(1).min(100)
            };
            for j in 1..=k {
                let t = j as f64 / (k + 1) as f64;
                let u = 1. - t;
                l.p.push([0, 1, 2].map(|c| u * u * u * p[0][c] + 3. * u * u * t * p[1][c] + 3. * u * t * t * p[2][c] + t * t * t * p[3][c]));
                l.sharp.push(false);
            }
        }
        if !s.closed { l.p.push(s.k[n - 1].p); l.sharp.push(false) }
        let tol = 1e-6 * l.p.iter().flatten().fold(1f64, |a, b| a.max(b.abs()));
        let (mut p, mut sh): (Vec<V3>, Vec<bool>) = (vec![], vec![]);
        for (q, s) in l.p.iter().zip(&l.sharp) {
            if p.last().is_some_and(|x| len(sub(*x, *q)) <= tol) { *sh.last_mut().unwrap() |= *s } else { p.push(*q); sh.push(*s) }
        }
        if l.closed && p.len() > 2 && len(sub(p[0], p[p.len() - 1])) <= tol { p.pop(); let s = sh.pop().unwrap(); sh[0] |= s }
        (p.len() > 1 && p.iter().flatten().all(|c| c.is_finite())).then_some(Line { p, sharp: sh, closed: l.closed, group: l.group })
    }).collect()
}

/// Smoothing group for each edge: a new one after every corner.
fn runs(l: &Line) -> Vec<u32> {
    let n = if l.closed { l.p.len() } else { l.p.len() - 1 };
    let mut c: Vec<usize> = (0..n).filter(|i| l.sharp[*i]).collect();
    let mut g = vec![1; n];
    if c.is_empty() { return g }
    if !l.closed { c.insert(0, 0); c.dedup() }
    for (r, s) in c.iter().enumerate() {
        let e = c.get(r + 1).copied().unwrap_or(if l.closed { c[0] + n } else { n });
        let b = if l.closed && r == c.len() - 1 && r % 2 == 0 && r > 0 { 4 } else if r % 2 == 1 { 2 } else { 1 };
        for i in *s..e { g[i % n] = b }
    }
    g
}

fn area(p: &[V3]) -> f64 { (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() / 2. }
/// `a` lies inside `b`, judged by most of its points.
fn within(a: &[V3], b: &[V3]) -> bool {
    let st = (a.len() / 7).max(1);
    let (mut y, mut n) = (0, 0);
    for q in a.iter().step_by(st) { n += 1; y += inside(*q, b) as usize }
    y * 2 > n
}
pub fn inside(q: V3, p: &[V3]) -> bool {
    let mut r = false;
    for i in 0..p.len() { let (a, b) = (p[i], p[(i + 1) % p.len()]); if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) { r = !r } }
    r
}

fn offset(p: &[V3], d: f64, closed: bool) -> Vec<V3> {
    if d == 0. { return p.to_vec() }
    let n = p.len();
    let nrm = |i: usize| { let e = sub(p[(i + 1) % n], p[i]); norm([e[1], -e[0], 0.]) };
    (0..n).map(|i| {
        let a = if i > 0 { nrm(i - 1) } else if closed { nrm(n - 1) } else { nrm(0) };
        let b = if i + 1 < n || closed { nrm(i) } else { nrm(n - 2) };
        let m = norm(add(a, b));
        let m = if len(m) < 0.5 { a } else { m };
        add(p[i], mul(m, d / dot(m, b).max(1. / 3.)))
    }).collect()
}

/// Fill nested outlines (even-odd) and return triangles over the concatenated points.
pub fn fill(r: &[Vec<V3>], g: &[u32]) -> Vec<[usize; 3]> {
    let start: Vec<usize> = r.iter().scan(0, |a, x| { let s = *a; *a += x.len(); Some(s) }).collect();
    let depth: Vec<usize> = (0..r.len()).map(|i| (0..r.len()).filter(|j| *j != i && g[*j] == g[i] && within(&r[i], &r[*j])).count()).collect();
    let mut out = vec![];
    for i in (0..r.len()).filter(|i| depth[*i] % 2 == 0 && r[*i].len() > 2) {
        let mut rings = vec![i];
        rings.extend((0..r.len()).filter(|j| depth[*j] == depth[i] + 1 && r[*j].len() > 2 && g[*j] == g[i] && within(&r[*j], &r[i])));
        let (mut flat, mut holes, mut map) = (vec![], vec![], vec![]);
        for (k, j) in rings.iter().enumerate() {
            if k > 0 { holes.push(map.len()) }
            for (q, p) in r[*j].iter().enumerate() { flat.extend([p[0], p[1]]); map.push(start[*j] + q) }
        }
        let all: Vec<V3> = rings.iter().flat_map(|j| r[*j].iter().copied()).collect();
        for t in earcutr::earcut(&flat, &holes, 2).unwrap_or_default().chunks_exact(3) {
            let mut c = [t[0], t[1], t[2]];
            let v = c.map(|i| all[i]);
            if area(&v) < 0. { c.swap(1, 2) }
            out.push(c.map(|i| map[i]));
        }
    }
    out
}

pub struct Levels { pub l: Vec<(f64, f64)>, pub breaks: Vec<usize>, pub caps: [bool; 2], pub ids: bool, pub smooth: bool, pub across: bool }

pub fn extrude_levels(p: &Params) -> Option<Levels> {
    let (a, n) = (p.f(0)?, p.i(1).unwrap_or(1).clamp(1, 1000));
    if a == 0. { return Some(Levels { l: vec![(0., 0.)], breaks: vec![], caps: [false, true], ids: p.on(7, true), smooth: true, across: true }) }
    Some(Levels { l: (0..=n).map(|i| (a * i as f64 / n as f64, 0.)).collect(), breaks: vec![], caps: [p.on(2, true), p.on(3, true)], ids: p.on(7, true), smooth: p.on(9, true), across: true })
}
pub fn bevel_levels(p: &Params) -> Option<Levels> {
    let n = p.i(4).unwrap_or(1).clamp(1, 1000);
    let g = |i| p.f(i).unwrap_or(0.);
    let mut st = vec![(g(10), g(11))];
    if p.on(12, false) { st.push((g(13), g(14))) }
    if p.on(15, false) { st.push((g(16), g(17))) }
    let mut l = vec![(0., g(9))];
    let mut breaks = vec![];
    for (h, o) in st {
        let b = *l.last().unwrap();
        for i in 1..=n { let t = i as f64 / n as f64; l.push((b.0 + h * t, b.1 + o * t)) }
        breaks.push(l.len() - 1);
    }
    breaks.pop();
    Some(Levels { l, breaks, caps: [p.on(0, true), p.on(1, true)], ids: true, smooth: true, across: p.on(5, false) })
}

pub fn extrude(lines: &[Line], s: &Levels) -> PMesh {
    let mut m = PMesh::default();
    let up = s.l.last().unwrap().0 >= s.l[0].0;
    let closed: Vec<&Line> = lines.iter().filter(|l| l.closed && l.p.len() > 2).collect();
    let (mut first, mut last): (Vec<(u32, Vec<V3>, u32)>, Vec<(u32, Vec<V3>, u32)>) = (vec![], vec![]);
    let side = if s.ids { 2 } else { 0 };
    for l in lines {
        if l.closed && l.p.len() < 3 { continue }
        let hole = closed.iter().filter(|o| !std::ptr::eq(**o, l) && o.group == l.group && within(&l.p, &o.p)).count() % 2 == 1;
        let ccw = area(&l.p) > 0.;
        let sign = if !l.closed || ccw != hole { 1. } else { -1. };
        let g = runs(l);
        let n = l.p.len() as u32;
        let mut perim = vec![0.];
        for i in 0..n as usize { perim.push(perim[i] + len(sub(l.p[(i + 1) % n as usize], l.p[i]))) }
        let base = m.v.len() as u32;
        for (h, o) in &s.l {
            let r: Vec<V3> = offset(&l.p, o * sign, l.closed).into_iter().map(|p| [p[0], p[1], p[2] + h]).collect();
            if l.closed && *h == s.l[0].0 && first.last().map_or(true, |f| f.0 != base) { first.push((base, r.clone(), l.group)) }
            m.v.extend(r);
        }
        if l.closed { let b = base + n * (s.l.len() as u32 - 1); last.push((b, m.v[b as usize..].to_vec(), l.group)) }
        let rev = if l.closed { (sign < 0.) != !up } else { !up };
        let edges = if l.closed { n } else { n - 1 };
        let mut shift = 0;
        for k in 0..s.l.len() as u32 - 1 {
            for e in 0..edges {
                let (a, b) = (base + k * n + e, base + k * n + (e + 1) % n);
                let mut q = [a, b, b + n, a + n];
                let (u0, u1) = (perim[e as usize] / perim[n as usize], perim[e as usize + 1] / perim[n as usize]);
                let (v0, v1) = (k as f64 / (s.l.len() - 1) as f64, (k + 1) as f64 / (s.l.len() - 1) as f64);
                let mut t = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
                if rev { q.reverse(); t.reverse() }
                m.push_uv(&q, &t, if s.smooth { g[e as usize] << shift } else { 0 }, side);
            }
            if !s.across && s.breaks.contains(&(k as usize + 1)) { shift = 3 - shift }
        }
    }
    for (on, caps, id, face_up) in [(s.caps[0], &first, 0, !up), (s.caps[1], &last, 1, up)] {
        if !on || caps.is_empty() { continue }
        let rings: Vec<Vec<V3>> = caps.iter().map(|c| c.1.clone()).collect();
        let map: Vec<u32> = caps.iter().flat_map(|c| (0..c.1.len() as u32).map(move |i| c.0 + i)).collect();
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in rings.iter().flatten() { for c in 0..2 { lo[c] = lo[c].min(p[c]); hi[c] = hi[c].max(p[c]) } }
        for t in fill(&rings, &caps.iter().map(|c| c.2).collect::<Vec<_>>()) {
            let mut f = t.map(|i| map[i]);
            if !face_up { f.swap(1, 2) }
            let uv = f.map(|i| { let p = m.v[i as usize]; [(p[0] - lo[0]) / (hi[0] - lo[0]).max(1e-12), (p[1] - lo[1]) / (hi[1] - lo[1]).max(1e-12)] });
            m.push_uv(&f, &uv, 1 << 31, if s.ids { id } else { 0 });
        }
    }
    m
}

pub fn lathe(lines: &[Line], p: &Params, to_axis: &Mat) -> Option<PMesh> {
    let deg = p.f(0).unwrap_or(360.).clamp(0.01, 360.);
    let n = p.i(1).unwrap_or(16).clamp(3, 2000) as usize * if p.i(6).unwrap_or(1) != 1 { 6 } else { 1 };
    let full = deg > 359.999;
    let cols = if full { n } else { n + 1 };
    let mut m = PMesh::default();
    let back = to_axis.inv()?;
    let ids = p.on(9, true);
    for l in lines {
        let q: Vec<V3> = l.p.iter().map(|p| to_axis.pt(*p)).collect();
        let tol = 1e-4 * q.iter().flatten().fold(1e-6f64, |a, b| a.max(b.abs()));
        let g = runs(l);
        let mut rows: Vec<Vec<u32>> = vec![];
        for v in &q {
            let b = m.v.len() as u32;
            if v[0].hypot(v[1]) <= tol { m.v.push([0., 0., v[2]]); rows.push(vec![b; cols]); continue }
            for c in 0..cols { let a = deg.to_radians() * c as f64 / n as f64; m.v.push([v[0] * a.cos() - v[1] * a.sin(), v[0] * a.sin() + v[1] * a.cos(), v[2]]) }
            rows.push((0..cols as u32).map(|c| b + c).collect());
        }
        let k = q.len() as f64;
        let (mx, my) = (q.iter().map(|v| v[0]).sum::<f64>() / k, q.iter().map(|v| v[1]).sum::<f64>() / k);
        let rev = (mx < -my.abs()) != p.on(8, false);
        let nr = rows.len();
        for r in 0..if l.closed { nr } else { nr - 1 } {
            let (a, b) = (&rows[r], &rows[(r + 1) % nr]);
            for c in 0..n {
                let d = (c + 1) % cols;
                let quad = [a[c], a[d], b[d], b[c]];
                let uv = [[c, r], [c + 1, r], [c + 1, r + 1], [c, r + 1]].map(|t| [t[0] as f64 / n as f64, t[1] as f64 / nr as f64]);
                let (mut f, mut t) = (vec![], vec![]);
                for i in 0..4 { if !f.contains(&quad[i]) { f.push(quad[i]); t.push(uv[i]) } }
                if f.len() < 3 { continue }
                if rev { f.reverse(); t.reverse() }
                m.push_uv(&f, &t, if p.on(11, true) { g[r] } else { 0 }, if ids { 2 } else { 0 });
            }
        }
        if !full && l.closed { for (on, c, id, fwd) in [(p.on(2, true), 0, 0, true), (p.on(3, true), cols - 1, 1, false)] {
            let mut f: Vec<u32> = vec![];
            for r in &rows { if !f.contains(&r[c]) { f.push(r[c]) } }
            if fwd == rev { f.reverse() }
            if !fwd && !rev { f.reverse() }
            if on && f.len() > 2 { let uv = vec![[0.; 2]; f.len()]; m.push_uv(&f, &uv, 0, if ids { id } else { 0 }) }
        } }
    }
    m.transform(&back);
    if back.det() < 0. { m.flip() }
    Some(m)
}

/// Sweep a section along each line: used for shapes with "Enable In Renderer".
pub fn tube(lines: &[Line], section: &[[f64; 2]], round: bool, caps: bool) -> PMesh {
    let mut m = PMesh::default();
    let ns = section.len() as u32;
    for l in lines {
        let n = l.p.len();
        let dir = |i: usize| norm(sub(l.p[(i + 1) % n], l.p[i]));
        let planar = l.p.iter().all(|p| (p[2] - l.p[0][2]).abs() < 1e-6 * (1. + len(sub(l.p[0], l.p[n / 2]))));
        let first = dir(0);
        let mut up = if planar || first[2].abs() < 0.9 { [0., 0., 1.] } else { [0., 1., 0.] };
        let base = m.v.len() as u32;
        let g = runs(l);
        for i in 0..n {
            let a = if i > 0 { dir(i - 1) } else if l.closed { dir(n - 1) } else { dir(0) };
            let b = if i + 1 < n || l.closed { dir(i) } else { dir(n - 2) };
            let mut t = norm(add(a, b));
            if len(t) < 0.5 { t = b }
            up = norm(sub(up, mul(t, dot(up, t))));
            if len(up) < 0.5 { up = norm(cross(t, [t[1], t[2], t[0]])) }
            let sidev = cross(t, up);
            // Stretch across the corner so the tube keeps its width.
            let bend = sub(b, a);
            let bl = len(bend);
            let k = 1. / dot(t, b).max(0.25);
            for s in section {
                let mut o = add(mul(up, s[0]), mul(sidev, s[1]));
                if bl > 1e-6 { let bd = mul(bend, 1. / bl); o = add(o, mul(bd, dot(o, bd) * (k - 1.))) }
                m.v.push(add(l.p[i], o));
            }
        }
        for i in 0..if l.closed { n } else { n - 1 } {
            let (a, b) = (base + i as u32 * ns, base + ((i + 1) % n) as u32 * ns);
            for s in 0..ns {
                let e = (s + 1) % ns;
                let uv = [[s, 0], [s + 1, 0], [s + 1, 1], [s, 1]].map(|t| [t[0] as f64 / ns as f64, (i as f64 + t[1] as f64) / n as f64]);
                m.push_uv(&[a + s, a + e, b + e, b + s], &uv, if round { g[i] } else { 1 << (s % 4 + 3) }, 0);
            }
        }
        if caps && !l.closed {
            let f: Vec<u32> = (0..ns).rev().map(|s| base + s).collect();
            m.push_uv(&f, &vec![[0.; 2]; ns as usize], 0, 0);
            let b = base + (n as u32 - 1) * ns;
            let f: Vec<u32> = (0..ns).map(|s| b + s).collect();
            m.push_uv(&f, &vec![[0.; 2]; ns as usize], 0, 0);
        }
    }
    m
}

/// Mesh of a renderable spline, from the Rendering rollout.
pub fn rendered(sh: &Shape, r: &Params) -> Option<PMesh> {
    if !r.on(6, false) { return None }
    let l = sample(&sh.s, sh.steps, sh.optimize);
    let rect = r.on(11, false);
    let sec: Vec<[f64; 2]> = if rect {
        let (w, h, a) = (r.f(12).unwrap_or(2.) / 2., r.f(13).unwrap_or(6.) / 2., r.f(14).unwrap_or(0.).to_radians());
        [[h, w], [h, -w], [-h, -w], [-h, w]].iter().rev().map(|p| [p[0] * a.cos() - p[1] * a.sin(), p[0] * a.sin() + p[1] * a.cos()]).collect()
    } else {
        let (d, n, a) = (r.f(0).unwrap_or(1.) / 2., r.i(1).unwrap_or(12).clamp(3, 100), r.f(2).unwrap_or(0.).to_radians());
        (0..n).map(|i| { let t = a + TAU * i as f64 / n as f64; [d * t.cos(), d * t.sin()] }).collect()
    };
    let mut m = tube(&l, &sec, !rect, true);
    // Make the first wall face outwards whatever the section's winding was.
    if m.nf() > 0 {
        let f = m.face(0).to_vec();
        let c = f.iter().fold([0.; 3], |a, i| add(a, mul(m.v[*i as usize], 0.25)));
        let ax = mul(add(l[0].p[0], l[0].p[1]), 0.5);
        if dot(m.normal(0), sub(c, ax)) < 0. { m.flip() }
    }
    Some(m)
}
