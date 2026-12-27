// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Polygon mesh used while evaluating the modifier stack, and its conversion
//! to render-ready triangle buffers.
use crate::math::*;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Default)]
pub struct MapCh {
    pub tv: Vec<[f32; 3]>,
    /// One texture-vertex index per polygon corner.
    pub loops: Vec<u32>,
}

#[derive(Clone)]
pub struct PMesh {
    pub v: Vec<V3>,
    pub loops: Vec<u32>,
    pub off: Vec<u32>,
    pub smg: Vec<u32>,
    pub mat: Vec<u16>,
    /// Stored triangulation of polygons with more than three corners.
    pub diag: HashMap<u32, Vec<u32>>,
    pub maps: BTreeMap<i32, MapCh>,
    /// Explicit corner normals (zero = compute from smoothing groups).
    pub normals: Option<Vec<[f32; 3]>>,
    /// Editable Mesh edge visibility bits, one per triangle.
    pub vis: Vec<u8>,
}

impl Default for PMesh {
    fn default() -> Self {
        PMesh { v: vec![], loops: vec![], off: vec![0], smg: vec![], mat: vec![], diag: HashMap::new(), maps: BTreeMap::new(), normals: None, vis: vec![] }
    }
}

impl PMesh {
    pub fn nf(&self) -> usize { self.off.len() - 1 }
    pub fn range(&self, f: usize) -> std::ops::Range<usize> { self.off[f] as usize..self.off[f + 1] as usize }
    pub fn face(&self, f: usize) -> &[u32] { &self.loops[self.range(f)] }
    pub fn push(&mut self, f: &[u32], smg: u32, mat: u16) {
        self.loops.extend_from_slice(f);
        self.off.push(self.loops.len() as u32);
        self.smg.push(smg);
        self.mat.push(mat);
    }
    /// Push a face together with channel-1 coordinates for each corner.
    pub fn push_uv(&mut self, f: &[u32], uv: &[[f64; 2]], smg: u32, mat: u16) {
        self.push(f, smg, mat);
        let m = self.maps.entry(1).or_default();
        for t in uv {
            m.loops.push(m.tv.len() as u32);
            m.tv.push([t[0] as f32, t[1] as f32, 0.]);
        }
    }
    pub fn normal(&self, f: usize) -> V3 {
        // Newell: works for any planar or nearly planar polygon.
        let l = self.face(f);
        let mut n = [0.; 3];
        for i in 0..l.len() {
            let (a, b) = (self.v[l[i] as usize], self.v[l[(i + 1) % l.len()] as usize]);
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        n
    }
    pub fn transform(&mut self, m: &Mat) {
        for p in &mut self.v { *p = m.pt(*p) }
        if let Some(n) = &mut self.normals {
            // normals transform with the inverse transpose
            if let Some(i) = m.inv() {
                for v in n.iter_mut() {
                    let p = v.map(|c| c as f64);
                    let t = [0, 1, 2].map(|c| i.0[0][c] * p[0] + i.0[1][c] * p[1] + i.0[2][c] * p[2]);
                    *v = norm(t).map(|c| c as f32);
                }
            }
        }
    }
    /// Reverse every face, keeping its first corner.
    pub fn flip(&mut self) {
        for f in 0..self.nf() {
            let r = self.range(f);
            let n = r.len();
            if n == 0 { continue }
            self.loops[r.start + 1..r.end].reverse();
            for m in self.maps.values_mut() { if m.loops.len() >= r.end { m.loops[r.start + 1..r.end].reverse() } }
            if let Some(nm) = &mut self.normals {
                nm[r.start + 1..r.end].reverse();
                for c in &mut nm[r] { *c = c.map(|x| -x) }
            }
            if let Some(d) = self.diag.get_mut(&(f as u32)) { for i in d { *i = (n as u32 - *i) % n as u32 } }
        }
        self.vis.clear();
    }
    /// Keep only the faces for which `keep` is true.
    pub fn retain_faces(&mut self, keep: impl Fn(usize) -> bool) {
        let mut out = PMesh { v: std::mem::take(&mut self.v), ..Default::default() };
        for c in self.maps.keys() { out.maps.insert(*c, MapCh { tv: self.maps[c].tv.clone(), loops: vec![] }); }
        let mut nm = self.normals.as_ref().map(|_| vec![]);
        for f in 0..self.nf() {
            if !keep(f) { continue }
            let r = self.range(f);
            if let Some(d) = self.diag.get(&(f as u32)) { out.diag.insert(out.nf() as u32, d.clone()); }
            out.push(&self.loops[r.clone()], self.smg[f], self.mat[f]);
            for (c, m) in &self.maps { out.maps.get_mut(c).unwrap().loops.extend_from_slice(&m.loops[r.clone()]) }
            if let (Some(o), Some(s)) = (&mut nm, &self.normals) { o.extend_from_slice(&s[r]) }
            if !self.vis.is_empty() { out.vis.push(self.vis[f]) }
        }
        out.normals = nm;
        *self = out;
    }
    /// Append another mesh.
    pub fn append(&mut self, o: &PMesh) {
        let (bv, bl) = (self.v.len() as u32, self.loops.len());
        self.v.extend_from_slice(&o.v);
        let bf = self.nf() as u32;
        self.loops.extend(o.loops.iter().map(|i| i + bv));
        self.off.extend(o.off[1..].iter().map(|i| i + bl as u32));
        self.smg.extend_from_slice(&o.smg);
        self.mat.extend_from_slice(&o.mat);
        for (f, d) in &o.diag { self.diag.insert(f + bf, d.clone()); }
        let keys: Vec<i32> = self.maps.keys().chain(o.maps.keys()).copied().collect();
        for c in keys {
            let m = self.maps.entry(c).or_default();
            if m.loops.len() < bl {
                if m.tv.is_empty() { m.tv.push([0.; 3]) }
                m.loops.resize(bl, 0);
            }
            if m.loops.len() > bl { continue }
            let bt = m.tv.len() as u32;
            match o.maps.get(&c) {
                Some(s) => {
                    m.tv.extend_from_slice(&s.tv);
                    m.loops.extend(s.loops.iter().map(|i| i + bt));
                }
                None => {
                    m.tv.push([0.; 3]);
                    m.loops.resize(bl + o.loops.len(), bt);
                }
            }
        }
        self.normals = None;
        self.vis.clear();
    }
    /// Drop faces with bad indices and channels that do not line up.
    pub fn sanitize(&mut self) {
        let nv = self.v.len() as u32;
        let nl = self.loops.len();
        self.maps.retain(|_, m| m.loops.len() == nl && !m.tv.is_empty());
        for m in self.maps.values_mut() {
            let n = m.tv.len() as u32;
            for i in &mut m.loops { if *i >= n { *i = 0 } }
        }
        if self.normals.as_ref().is_some_and(|n| n.len() != nl) { self.normals = None }
        if self.vis.len() != self.nf() { self.vis.clear() }
        for p in &mut self.v { if !p.iter().all(|c| c.is_finite() && c.abs() < 1e30) { *p = [0.; 3] } }
        let bad: Vec<bool> = (0..self.nf()).map(|f| { let l = self.face(f); l.len() < 3 || l.iter().any(|i| *i >= nv) }).collect();
        if bad.iter().any(|b| *b) { self.retain_faces(|f| !bad[f]) }
    }

    /// Triangles of face `f` as corner offsets inside the face.
    pub fn tris(&self, f: usize, out: &mut Vec<[u32; 3]>) {
        out.clear();
        let l = self.face(f);
        let n = l.len();
        if n == 3 { out.push([0, 1, 2]); return }
        if let Some(d) = self.diag.get(&(f as u32)) {
            if diagonals(n, d, out) { return }
            out.clear();
        }
        let p: Vec<V3> = l.iter().map(|i| self.v[*i as usize]).collect();
        if n == 4 {
            // Split on the diagonal that keeps both halves facing the same way.
            let nn = self.normal(f);
            let t = |a: usize, b: usize, c: usize| dot(cross(sub(p[b], p[a]), sub(p[c], p[a])), nn);
            if t(0, 1, 2).min(t(0, 2, 3)) >= t(1, 2, 3).min(t(1, 3, 0)) { out.extend([[0, 1, 2], [0, 2, 3]]) } else { out.extend([[1, 2, 3], [1, 3, 0]]) }
            return;
        }
        let nn = norm(self.normal(f));
        let flat: Vec<f64> = project(&p, nn);
        match earcutr::earcut(&flat, &[], 2) {
            Ok(t) if t.len() >= 3 => out.extend(t.chunks_exact(3).map(|c| [c[0] as u32, c[1] as u32, c[2] as u32])),
            _ => out.extend((1..n as u32 - 1).map(|i| [0, i, i + 1])),
        }
        // earcut returns the winding of its own convention; make it match the polygon.
        for t in out.iter_mut() {
            let c = t.map(|i| p[i as usize]);
            if dot(cross(sub(c[1], c[0]), sub(c[2], c[0])), nn) < 0. { t.swap(1, 2) }
        }
    }

    pub fn corner_normals(&self) -> Vec<[f32; 3]> {
        let nf = self.nf();
        let fnrm: Vec<V3> = (0..nf).map(|f| norm(self.normal(f))).collect();
        let mut head = vec![0u32; self.v.len() + 1];
        for i in &self.loops { head[*i as usize + 1] += 1 }
        for i in 0..self.v.len() { head[i + 1] += head[i] }
        let mut fill = head.clone();
        let mut inc = vec![(0u32, 0u32); self.loops.len()];
        for f in 0..nf { for l in self.range(f) {
            let v = self.loops[l] as usize;
            inc[fill[v] as usize] = (f as u32, l as u32);
            fill[v] += 1;
        } }
        let angle = |f: usize, l: usize| {
            let r = self.range(f);
            let at = |i: usize| self.v[self.loops[i] as usize];
            let p = at(l);
            let a = norm(sub(at(if l + 1 == r.end { r.start } else { l + 1 }), p));
            let b = norm(sub(at(if l == r.start { r.end - 1 } else { l - 1 }), p));
            dot(a, b).clamp(-1., 1.).acos()
        };
        let mut out = vec![[0f32; 3]; self.loops.len()];
        let mut groups: Vec<(u32, V3)> = vec![];
        for v in 0..self.v.len() {
            let list = &inc[head[v] as usize..head[v + 1] as usize];
            // Faces sharing any smoothing bit at this vertex form one normal; like 3ds Max, merging is transitive.
            groups.clear();
            for (f, l) in list {
                let s = self.smg[*f as usize];
                if s == 0 { continue }
                let n = mul(fnrm[*f as usize], angle(*f as usize, *l as usize));
                let mut acc = (s, n);
                groups.retain(|g| if g.0 & acc.0 != 0 { acc.0 |= g.0; acc.1 = add(acc.1, g.1); false } else { true });
                groups.push(acc);
            }
            for (f, l) in list {
                let s = self.smg[*f as usize];
                let own = fnrm[*f as usize];
                let n = groups.iter().find(|g| g.0 & s != 0).map(|g| norm(g.1)).filter(|n| dot(*n, *n) > 0.5).unwrap_or(own);
                out[*l as usize] = n.map(|c| c as f32);
            }
        }
        if let Some(e) = &self.normals {
            for (o, e) in out.iter_mut().zip(e) { if e.iter().any(|c| c.abs() > 1e-6) { *o = *e } }
        }
        out
    }
}

pub fn project(p: &[V3], n: V3) -> Vec<f64> {
    let a = n.map(f64::abs);
    let (u, v) = if a[2] >= a[0] && a[2] >= a[1] { (0, 1) } else if a[0] >= a[1] { (1, 2) } else { (2, 0) };
    p.iter().flat_map(|p| [p[u], p[v]]).collect()
}

/// Cut a polygon along its stored diagonals.
fn diagonals(n: usize, d: &[u32], out: &mut Vec<[u32; 3]>) -> bool {
    if d.len() != 2 * (n - 3) || d.iter().any(|i| *i as usize >= n) { return false }
    let mut parts: Vec<Vec<u32>> = vec![(0..n as u32).collect()];
    for e in d.chunks_exact(2) {
        let Some(k) = parts.iter().position(|p| p.contains(&e[0]) && p.contains(&e[1])) else { return false };
        let p = parts.swap_remove(k);
        let mut i = p.iter().position(|x| *x == e[0]).unwrap();
        let mut j = p.iter().position(|x| *x == e[1]).unwrap();
        if i > j { std::mem::swap(&mut i, &mut j) }
        if j - i < 2 || p.len() - (j - i) < 2 { return false }
        parts.push(p[i..=j].to_vec());
        parts.push(p[j..].iter().chain(&p[..=i]).copied().collect());
    }
    if parts.iter().any(|p| p.len() != 3) { return false }
    out.extend(parts.iter().map(|p| [p[0], p[1], p[2]]));
    true
}

#[derive(Clone, Default)]
pub struct Group {
    /// 3ds Max material ID (0-based) of these triangles.
    pub mat_id: u16,
    pub idx: Vec<u32>,
    /// Original polygons as `count, i0, i1, …`; empty when everything is a triangle.
    pub faces: Vec<u32>,
}

/// Indexed triangles ready for a GPU or an exporter.
#[derive(Clone, Default)]
pub struct TriMesh {
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub uv: Option<Vec<[f32; 2]>>,
    pub uv2: Option<Vec<[f32; 2]>>,
    pub col: Option<Vec<[f32; 3]>>,
    pub groups: Vec<Group>,
}

impl TriMesh {
    pub fn tri_count(&self) -> usize { self.groups.iter().map(|g| g.idx.len() / 3).sum() }
    pub fn from_poly(m: &PMesh) -> TriMesh {
        let nrm = m.corner_normals();
        let uv = m.maps.get(&1).or_else(|| m.maps.iter().find(|(c, _)| **c > 1).map(|x| x.1));
        let uv2 = m.maps.get(&2).filter(|_| m.maps.contains_key(&1));
        let col = m.maps.get(&0).filter(|c| c.tv.iter().any(|v| v.iter().any(|x| (x - 1.).abs() > 1e-3)) && c.tv.iter().any(|v| v.iter().any(|x| *x > 1e-3)));
        let mut out = TriMesh { uv: uv.map(|_| vec![]), uv2: uv2.map(|_| vec![]), col: col.map(|_| vec![]), ..Default::default() };
        let mut seen: HashMap<[u32; 5], u32> = HashMap::with_capacity(m.loops.len() / 2);
        let mut groups: BTreeMap<u16, Group> = BTreeMap::new();
        let mut tris = vec![];
        let mut ids: Vec<u32> = vec![];
        let ngons = (0..m.nf()).any(|f| m.range(f).len() > 3);
        for f in 0..m.nf() {
            let r = m.range(f);
            m.tris(f, &mut tris);
            ids.clear();
            for l in r.clone() {
                let n = nrm[l];
                let q = |v: f32| ((v * 511.).round() as i32 + 512) as u32;
                let key = [m.loops[l], q(n[0]) | q(n[1]) << 10 | q(n[2]) << 20, uv.map_or(0, |u| u.loops[l]), uv2.map_or(0, |u| u.loops[l]), col.map_or(0, |u| u.loops[l])];
                ids.push(*seen.entry(key).or_insert_with(|| {
                    out.pos.push(m.v[m.loops[l] as usize].map(|c| c as f32));
                    out.nrm.push(n);
                    if let (Some(o), Some(u)) = (&mut out.uv, uv) { let t = u.tv[u.loops[l] as usize]; o.push([fin(t[0]), fin(t[1])]) }
                    if let (Some(o), Some(u)) = (&mut out.uv2, uv2) { let t = u.tv[u.loops[l] as usize]; o.push([fin(t[0]), fin(t[1])]) }
                    if let (Some(o), Some(u)) = (&mut out.col, col) { o.push(u.tv[u.loops[l] as usize].map(|c| fin(c).clamp(0., 1.))) }
                    out.pos.len() as u32 - 1
                }));
            }
            let g = groups.entry(m.mat[f]).or_default();
            let (st, before) = (r.start, g.idx.len());
            for t in &tris {
                let p = t.map(|i| m.loops[st + i as usize]);
                if p[0] == p[1] || p[1] == p[2] || p[0] == p[2] { continue }
                g.idx.extend(t.map(|i| ids[i as usize]));
            }
            if ngons && g.idx.len() > before {
                // Polygons that visit a vertex twice (holes) only survive as triangles.
                let mut u: Vec<u32> = m.loops[r].to_vec();
                u.sort_unstable();
                if u.windows(2).any(|w| w[0] == w[1]) { for t in g.idx[before..].to_vec().chunks_exact(3) { g.faces.push(3); g.faces.extend(t) } }
                else { g.faces.push(ids.len() as u32); g.faces.extend(&ids) }
            }
        }
        out.groups = groups.into_iter().filter(|g| !g.1.idx.is_empty()).map(|(mat_id, g)| Group { mat_id, ..g }).collect();
        out
    }
}
fn fin(v: f32) -> f32 { if v.is_finite() { v } else { 0. } }
