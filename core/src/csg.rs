// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Boolean operations on polygon meshes with BSP trees.
use crate::math::*;
use crate::mesh::*;

#[derive(Clone)]
struct Poly { v: Vec<(V3, [f32; 3])>, n: V3, d: f64, smg: u32, mat: u16 }

impl Poly {
    fn new(v: Vec<(V3, [f32; 3])>, smg: u32, mat: u16) -> Option<Poly> {
        let mut n = [0.; 3];
        for i in 0..v.len() {
            let (a, b) = (v[i].0, v[(i + 1) % v.len()].0);
            n = add(n, cross(sub(a, v[0].0), sub(b, v[0].0)));
        }
        let l = len(n);
        if l < 1e-18 { return None }
        let n = mul(n, 1. / l);
        let d = v.iter().map(|p| dot(n, p.0)).sum::<f64>() / v.len() as f64;
        Some(Poly { v, n, d, smg, mat })
    }
    fn flip(&mut self) { self.v.reverse(); self.n = mul(self.n, -1.); self.d = -self.d }
}

#[derive(Default)]
struct Node { plane: Option<(V3, f64)>, polys: Vec<usize>, front: Option<usize>, back: Option<usize> }
struct Bsp { nodes: Vec<Node>, polys: Vec<Poly>, eps: f64 }

fn split(p: Poly, n: V3, d: f64, eps: f64, cf: &mut Vec<Poly>, cb: &mut Vec<Poly>, f: &mut Vec<Poly>, b: &mut Vec<Poly>) {
    let s: Vec<f64> = p.v.iter().map(|v| dot(n, v.0) - d).collect();
    let (fr, bk) = (s.iter().any(|x| *x > eps), s.iter().any(|x| *x < -eps));
    match (fr, bk) {
        (false, false) => if dot(n, p.n) > 0. { cf.push(p) } else { cb.push(p) },
        (true, false) => f.push(p),
        (false, true) => b.push(p),
        _ => {
            let (mut fv, mut bv) = (vec![], vec![]);
            for i in 0..p.v.len() {
                let j = (i + 1) % p.v.len();
                if s[i] >= -eps { fv.push(p.v[i]) }
                if s[i] <= eps { bv.push(p.v[i]) }
                if (s[i] > eps && s[j] < -eps) || (s[i] < -eps && s[j] > eps) {
                    let t = s[i] / (s[i] - s[j]);
                    let q = [0, 1, 2].map(|k| p.v[i].1[k] + (p.v[j].1[k] - p.v[i].1[k]) * t as f32);
                    let c = (lerp(p.v[i].0, p.v[j].0, t), q);
                    fv.push(c); bv.push(c);
                }
            }
            let mk = |v: Vec<_>| Poly { v, n: p.n, d: p.d, smg: p.smg, mat: p.mat };
            if fv.len() > 2 { f.push(mk(fv)) }
            if bv.len() > 2 { b.push(mk(bv)) }
        }
    }
}

impl Bsp {
    fn build(polys: Vec<Poly>, eps: f64) -> Bsp {
        let mut t = Bsp { nodes: vec![Node::default()], polys: vec![], eps };
        t.insert(polys);
        t
    }
    fn insert(&mut self, polys: Vec<Poly>) {
        let mut work = vec![(0usize, polys)];
        while let Some((n, list)) = work.pop() {
            if list.is_empty() { continue }
            if self.nodes[n].plane.is_none() { let p = &list[list.len() / 2]; self.nodes[n].plane = Some((p.n, p.d)) }
            let (pn, pd) = self.nodes[n].plane.unwrap();
            let (mut c, mut c2, mut f, mut b) = (vec![], vec![], vec![], vec![]);
            for p in list { split(p, pn, pd, self.eps, &mut c, &mut c2, &mut f, &mut b) }
            c.append(&mut c2);
            for p in c { self.polys.push(p); let k = self.polys.len() - 1; self.nodes[n].polys.push(k) }
            if !f.is_empty() { let k = self.child(n, true); work.push((k, f)) }
            if !b.is_empty() { let k = self.child(n, false); work.push((k, b)) }
        }
    }
    fn child(&mut self, n: usize, front: bool) -> usize {
        let c = if front { self.nodes[n].front } else { self.nodes[n].back };
        if let Some(c) = c { return c }
        self.nodes.push(Node::default());
        let k = self.nodes.len() - 1;
        if front { self.nodes[n].front = Some(k) } else { self.nodes[n].back = Some(k) }
        k
    }
    fn invert(&mut self) {
        for p in &mut self.polys { p.flip() }
        for n in &mut self.nodes {
            if let Some(p) = &mut n.plane { p.0 = mul(p.0, -1.); p.1 = -p.1 }
            std::mem::swap(&mut n.front, &mut n.back);
        }
    }
    /// Remove the parts of `list` inside this solid.
    fn clip(&self, list: Vec<Poly>) -> Vec<Poly> {
        let mut out = vec![];
        let mut work = vec![(0usize, list)];
        while let Some((n, list)) = work.pop() {
            let Some((pn, pd)) = self.nodes[n].plane else { out.extend(list); continue };
            let (mut c, mut c2, mut f, mut b) = (vec![], vec![], vec![], vec![]);
            for p in list { split(p, pn, pd, self.eps, &mut c, &mut c2, &mut f, &mut b) }
            f.append(&mut c); b.append(&mut c2);
            match self.nodes[n].front { Some(k) if !f.is_empty() => work.push((k, f)), _ => out.extend(f) }
            if let Some(k) = self.nodes[n].back { if !b.is_empty() { work.push((k, b)) } }
        }
        out
    }
    fn clip_to(&mut self, o: &Bsp) {
        for i in 0..self.nodes.len() {
            let list: Vec<Poly> = std::mem::take(&mut self.nodes[i].polys).into_iter().map(|k| self.polys[k].clone()).collect();
            for p in o.clip(list) { self.polys.push(p); let k = self.polys.len() - 1; self.nodes[i].polys.push(k) }
        }
    }
    fn all(&self) -> Vec<Poly> { self.nodes.iter().flat_map(|n| n.polys.iter().map(|k| self.polys[*k].clone())).collect() }
}

fn to_polys(m: &PMesh) -> Vec<Poly> {
    let uv = m.maps.get(&1);
    let mut t = vec![];
    let mut out = vec![];
    for f in 0..m.nf() {
        let r = m.range(f);
        let at = |i: usize| (m.v[m.loops[i] as usize], uv.map_or([0.; 3], |u| u.tv[u.loops[i] as usize]));
        // Planar quads stay whole; everything else is cut into triangles.
        let whole = r.len() == 4 && {
            let p = Poly::new(r.clone().map(at).collect(), 0, 0);
            p.is_some_and(|p| { let e = p.v.iter().map(|v| len(sub(v.0, p.v[0].0))).fold(0., f64::max) * 1e-6; p.v.iter().all(|v| (dot(v.0, p.n) - p.d).abs() < e)
                && (0..4).all(|i| dot(cross(sub(p.v[(i + 1) % 4].0, p.v[i].0), sub(p.v[(i + 2) % 4].0, p.v[(i + 1) % 4].0)), p.n) >= 0.) })
        };
        if whole { out.extend(Poly::new(r.map(at).collect(), m.smg[f], m.mat[f])); continue }
        m.tris(f, &mut t);
        for c in &t { out.extend(Poly::new(c.iter().map(|i| at(r.start + *i as usize)).collect(), m.smg[f], m.mat[f])) }
    }
    out
}

fn from_polys(p: Vec<Poly>) -> PMesh {
    let mut m = PMesh::default();
    let mut ch = MapCh::default();
    for q in p {
        let b = m.v.len() as u32;
        let l: Vec<u32> = (0..q.v.len() as u32).map(|i| b + i).collect();
        for v in &q.v { m.v.push(v.0); ch.loops.push(ch.tv.len() as u32); ch.tv.push(v.1) }
        m.push(&l, q.smg, q.mat);
    }
    m.maps.insert(1, ch);
    crate::prims::weld(&mut m, 1e-7);
    m
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op { Union, Intersect, Subtract }

pub const LIMIT: usize = 40_000;

pub fn boolean(a: &PMesh, b: &PMesh, op: Op) -> PMesh {
    let ext = a.v.iter().chain(&b.v).flatten().fold(0f64, |m, c| m.max(c.abs()));
    let eps = (ext * 1e-7).max(1e-9);
    let (pa, pb) = (to_polys(a), to_polys(b));
    let (mut a, mut b) = (Bsp::build(pa, eps), Bsp::build(pb, eps));
    match op {
        Op::Union => {
            a.clip_to(&b); b.clip_to(&a); b.invert(); b.clip_to(&a); b.invert();
            let mut p = a.all(); p.extend(b.all()); from_polys(p)
        }
        Op::Subtract => {
            a.invert(); a.clip_to(&b); b.clip_to(&a); b.invert(); b.clip_to(&a); b.invert();
            let mut p = a.all(); p.extend(b.all()); for q in &mut p { q.flip() } from_polys(p)
        }
        Op::Intersect => {
            a.invert(); b.clip_to(&a); b.invert(); a.clip_to(&b); b.clip_to(&a);
            let mut p = a.all(); p.extend(b.all()); for q in &mut p { q.flip() } from_polys(p)
        }
    }
}

/// Keep the side of the plane `n·p >= d`; optionally close the cut with a cap.
pub fn clip(m: &mut PMesh, n: V3, d: f64, cap: bool) {
    let ext = m.v.iter().flatten().fold(0f64, |a, c| a.max(c.abs())).max(1e-9);
    let eps = ext * 1e-7;
    let (mut c, mut c2, mut f, mut b) = (vec![], vec![], vec![], vec![]);
    for p in to_polys(m) { split(p, n, d, eps, &mut c, &mut c2, &mut f, &mut b) }
    f.append(&mut c);
    let mut out = from_polys(f);
    if cap {
        // Boundary edges on the plane, chained into loops.
        let mut open = std::collections::HashMap::new();
        for f in 0..out.nf() { let l = out.face(f); for i in 0..l.len() {
            let e = (l[i], l[(i + 1) % l.len()]);
            if open.remove(&(e.1, e.0)).is_none() { open.insert(e, ()); }
        } }
        let mut next: std::collections::HashMap<u32, u32> = open.keys().filter(|e| [e.0, e.1].iter().all(|v| (dot(out.v[*v as usize], n) - d).abs() < eps * 10.)).map(|e| (e.1, e.0)).collect();
        while let Some(s) = next.keys().next().copied() {
            let mut l = vec![s];
            let mut c = next.remove(&s).unwrap();
            while c != s { l.push(c); match next.remove(&c) { Some(x) => c = x, None => break } }
            if l.len() > 2 { let uv: Vec<[f64; 2]> = l.iter().map(|i| { let p = out.v[*i as usize]; [p[0] * 0.5 + 0.5, p[1] * 0.5 + 0.5] }).collect(); out.push_uv(&l, &uv, 0, 0) }
        }
    }
    *m = out;
}
