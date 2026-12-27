// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-FileCopyrightText: 2023-2026 Sebastian Schrand
// SPDX-FileCopyrightText: 2017-2022 Jens M. Plonka
// SPDX-FileCopyrightText: 2005-2018 Philippe Lagadec
// SPDX-FileCopyrightText: 2026 BlenderMax contributors
// SPDX-FileCopyrightText: 2026 FengLvv/io_scene_max contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Parameter blocks (legacy `IParamBlock` and `ParamBlock2`) and controllers.
use crate::math::*;
use crate::ole::*;
use crate::scene::*;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub enum Val { F(f64), I(i32), C([f64; 3]), S(String) }

#[derive(Default, Clone, Debug)]
pub struct Params {
    pub map: HashMap<u16, Val>,
    /// Referenced objects (maps, sub-materials, nodes) by parameter id.
    pub refs: HashMap<u16, Vec<Option<usize>>>,
}

impl Params {
    pub fn f(&self, i: u16) -> Option<f64> {
        match self.map.get(&i)? { Val::F(v) if v.is_finite() => Some(*v), Val::I(v) => Some(*v as f64), _ => None }
    }
    pub fn i(&self, i: u16) -> Option<i32> {
        match self.map.get(&i)? { Val::I(v) => Some(*v), Val::F(v) => Some(*v as i32), _ => None }
    }
    pub fn on(&self, i: u16, d: bool) -> bool { self.i(i).map_or(d, |v| v != 0) }
    pub fn c(&self, i: u16) -> Option<[f64; 3]> {
        match self.map.get(&i)? { Val::C(v) if v.iter().all(|c| c.is_finite()) => Some(*v), _ => None }
    }
    pub fn r(&self, i: u16) -> Option<usize> { self.refs.get(&i)?.first().copied().flatten() }
}

const POS_XYZ: u64 = 0xFFEE238A118F7E02;
const SCL_XYZ: u64 = 0xFEEE238B118F7C01;
const ROT_WIRE: u64 = 0x3A90416731381913;

impl<'a> Graph<'a> {
    pub fn params(&self, i: usize) -> Params {
        match self.id(i) { 0x82 => self.pb2(i), _ => self.pb1(i) }
    }
    /// Parameters of the first block an object references.
    pub fn block(&self, i: usize) -> Option<Params> {
        self.refs(i).into_iter().flatten().find(|r| matches!(self.id(*r), 0x8 | 0x82)).map(|r| self.params(r))
    }
    fn pb1(&self, i: usize) -> Params {
        let mut p = Params::default();
        let mut ctl = self.refs(i).into_iter().flatten();
        let mut auto = 0u16;
        for e in self.objs[i].kids() {
            if matches!(e.id, 0xA | 0xE | 0x100E) { self.pb2_record(&e, &mut p, &mut std::iter::empty()); continue }
            if e.id != 2 || !e.container { continue }
            let id = e.first(3).and_then(|c| c.u32()).map(|v| v as u16).unwrap_or(auto);
            auto = id + 1;
            let v = e.kids().find_map(|c| match c.id {
                0x100 => f32le(c.data, 0).map(|v| Val::F(v as f64)),
                0x101 => i32le(c.data, 0).map(Val::I),
                0x102 if c.data.len() >= 12 => { let f = c.f32s(); Some(Val::C([f[0] as f64, f[1] as f64, f[2] as f64])) }
                _ => None,
            });
            // Animated parameters carry no inline value; their controllers follow in order.
            let v = v.or_else(|| ctl.next().and_then(|c| self.ctl_value(c)));
            if let Some(v) = v { p.map.insert(id, v); }
        }
        p
    }
    fn ctl_value(&self, c: usize) -> Option<Val> {
        match self.sup(c) {
            0x9003 => self.float(c).map(Val::F),
            0x9004 | 0x9005 => {
                let k = &self.objs[c];
                let d = k.first(0x2503).or_else(|| k.path(&[0x7127, 0x2503]))?.f32s();
                (d.len() >= 3).then(|| Val::C([d[0] as f64, d[1] as f64, d[2] as f64]))
            }
            _ => None,
        }
    }
    fn pb2_record(&self, e: &crate::chunk::Chunk, p: &mut Params, refs: &mut dyn Iterator<Item = Option<usize>>) {
        let head = match e.id { 0xA => 11, 0xE | 0x100E => 15, _ => return };
        let d = e.data;
        let (Some(id), Some(kind)) = (u16le(d, 0), u32le(d, 2)) else { return };
        let v = d.get(head..).unwrap_or(&[]);
        match kind & 0xFFFF {
            0 | 5 | 6 | 7 | 11 => if let Some(f) = f32le(v, 0) { p.map.insert(id, Val::F(f as f64)); },
            2 | 3 | 0x15 | 0x17 => if v.len() >= 12 {
                let c = [0, 4, 8].map(|o| f32le(v, o).unwrap() as f64);
                p.map.insert(id, Val::C(c));
            },
            1 | 4 | 10 => if let Some(f) = i32le(v, 0) { p.map.insert(id, Val::I(f)); },
            8 | 9 => if v.len() > 5 {
                // tag byte, byte count, text
                let n = u32le(v, 0).unwrap_or(0) as usize;
                let b = v.get(4..4 + n).or_else(|| v.get(5..)).unwrap_or(&[]);
                let t = if b.len() > 1 && b[1] == 0 { utf16(b) } else { ansi(b) };
                p.map.insert(id, Val::S(t));
            },
            0xC..=0x14 => { let r = refs.next().flatten(); p.refs.entry(id).or_default().push(r); }
            _ => {}
        }
    }
    fn pb2(&self, i: usize) -> Params {
        let mut p = Params::default();
        let refs = self.refs(i);
        let mut order: Vec<u16> = vec![];
        for e in self.objs[i].kids() {
            self.pb2_record(&e, &mut p, &mut std::iter::empty());
            if matches!(e.id, 0xA | 0xE | 0x100E) {
                let k = u32le(e.data, 2).unwrap_or(0) & 0xFFFF;
                if (0xC..=0x14).contains(&k) { order.push(u16le(e.data, 0).unwrap_or(0)) }
            }
        }
        // Reference parameters occupy the block's reference slots in record order.
        p.refs.clear();
        for (slot, id) in order.iter().enumerate() { p.refs.insert(*id, vec![refs.get(slot).copied().flatten()]); }
        p
    }

    pub fn float(&self, i: usize) -> Option<f64> { self.float_d(i, 0) }
    fn float_d(&self, i: usize, depth: usize) -> Option<f64> {
        if depth > 8 { return None }
        let o = &self.objs[i];
        if let Some(v) = o.first(0x2501).or_else(|| o.path(&[0x7127, 0x2501])).and_then(|c| f32le(c.data, 0)) { return Some(v as f64) }
        self.refs(i).into_iter().flatten().find_map(|r| if self.sup(r) == 0x9003 { self.float_d(r, depth + 1) } else { None })
    }
    fn floats3(&self, i: usize, d: f64) -> V3 {
        let r = self.refs(i);
        [0, 1, 2].map(|k| r.get(k).copied().flatten().and_then(|c| self.float(c)).unwrap_or(d))
    }
    fn vals(&self, i: usize, ids: &[u16]) -> Option<Vec<f64>> {
        let o = &self.objs[i];
        ids.iter().find_map(|id| o.first(*id).or_else(|| o.path(&[0x7127, *id]))).map(|c| c.f32s().iter().map(|v| *v as f64).collect())
    }
    /// List and constraint controllers: follow the first child of the same kind.
    fn inner(&self, i: usize, d: usize) -> Option<usize> {
        if d > 8 { return None }
        let s = self.sup(i);
        self.refs(i).into_iter().flatten().find(|r| self.sup(*r) == s)
    }
    pub fn position(&self, i: usize, d: usize) -> V3 {
        if self.id(i) == POS_XYZ { return self.floats3(i, 0.) }
        if let Some(v) = self.vals(i, &[0x2503]).filter(|v| v.len() >= 3) { return [v[0], v[1], v[2]] }
        self.inner(i, d).map(|r| self.position(r, d + 1)).unwrap_or([0.; 3])
    }
    pub fn rotation(&self, i: usize, d: usize) -> Mat {
        let id = self.id(i);
        if id == 0x2012 {
            let a = self.floats3(i, 0.);
            const O: [[usize; 3]; 9] = [[0, 1, 2], [0, 2, 1], [1, 2, 0], [1, 0, 2], [2, 0, 1], [2, 1, 0], [0, 1, 0], [1, 2, 1], [2, 0, 2]];
            let k = self.objs[i].first(0x1003).and_then(|c| c.u32()).unwrap_or(0) as usize;
            let o = O.get(k).unwrap_or(&O[0]);
            return Mat::rot(o[2], a[2]).mul(&Mat::rot(o[1], a[1])).mul(&Mat::rot(o[0], a[0]));
        }
        if id != ROT_WIRE {
            if let Some(v) = self.vals(i, &[0x2504]).filter(|v| v.len() >= 4) { return Mat::quat([-v[0], -v[1], -v[2], v[3]]) }
        }
        self.inner(i, d).map(|r| self.rotation(r, d + 1)).unwrap_or(Mat::ID)
    }
    pub fn scaling(&self, i: usize, d: usize) -> Mat {
        if self.id(i) == SCL_XYZ { return Mat::scale(self.floats3(i, 1.)) }
        if let Some(v) = self.vals(i, &[0x2505, 0x2501]).filter(|v| v.len() >= 3) { return scale_matrix(&v) }
        self.inner(i, d).map(|r| self.scaling(r, d + 1)).unwrap_or(Mat::ID)
    }
    /// Value of a transform controller at the current time.
    pub fn transform(&self, i: usize) -> Mat { self.transform_d(i, 0) }
    fn transform_d(&self, i: usize, d: usize) -> Mat {
        let r = self.refs(i);
        let at = |k: usize| r.get(k).copied().flatten();
        let m = match self.id(i) {
            0x2006 => {
                // Look At: target node, position, roll, scale. Orientation is resolved by the caller.
                let p = at(1).map(|p| self.position(p, 0)).unwrap_or([0.; 3]);
                let s = at(3).map(|p| self.scaling(p, 0)).unwrap_or(Mat::ID);
                Mat::translate(p).mul(&s)
            }
            _ => {
                let mut m = Mat::ID;
                let mut any = false;
                for k in r.iter().flatten().take(3) {
                    match self.sup(*k) {
                        0x9004 | 0x900B => { m = Mat::translate(self.position(*k, 0)).mul(&m); any = true }
                        0x900C => { m = m.mul(&self.rotation(*k, 0)); any = true }
                        0x900D => { m = m.mul(&self.scaling(*k, 0)); any = true }
                        _ => {}
                    }
                }
                if !any && d < 6 {
                    if let Some(k) = r.iter().flatten().find(|k| self.sup(**k) == 0x9008) { m = self.transform_d(*k, d + 1) }
                }
                m
            }
        };
        if m.finite() { m } else { Mat::ID }
    }
}

pub fn scale_matrix(v: &[f64]) -> Mat {
    let s = Mat::scale([v[0], v[1], v[2]]);
    if v.len() < 7 || (v[0] == v[1] && v[1] == v[2]) { return s }
    let q = Mat::quat([v[3], v[4], v[5], v[6]]);
    let t = Mat::quat([-v[3], -v[4], -v[5], v[6]]);
    t.mul(&s).mul(&q)
}
