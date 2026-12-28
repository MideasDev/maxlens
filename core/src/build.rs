// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-FileCopyrightText: 2023-2026 Sebastian Schrand
// SPDX-FileCopyrightText: 2017-2022 Jens M. Plonka
// SPDX-FileCopyrightText: 2005-2018 Philippe Lagadec
// SPDX-FileCopyrightText: 2026 BlenderMax contributors
// SPDX-FileCopyrightText: 2026 FengLvv/io_scene_max contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Turn the object graph into a scene of nodes, meshes and materials.
use crate::chunk::*;
use crate::csg;
use crate::geom;
use crate::materials::*;
use crate::math::*;
use crate::mesh::*;
use crate::modifiers::{self as md, Outcome};
use crate::ole::*;
use crate::params::*;
use crate::prims;
use crate::scene::*;
use crate::splines::{self, Shape};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Group, Mesh, Shape, Camera, Light, Helper }

#[derive(Clone, Debug)]
pub struct Camera { pub hfov: f64, pub distance: f64, pub ortho: bool }
#[derive(Clone, Debug)]
pub struct Light { pub kind: &'static str, pub color: [f64; 3], pub power: f64, pub hot: f64, pub fall: f64, pub on: bool }

/// Something that was approximated or could not be reproduced.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue { pub code: &'static str, pub what: String }

pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub local: Mat,
    pub world: Mat,
    pub kind: Kind,
    pub class: String,
    pub modifiers: Vec<String>,
    pub layer: String,
    pub hidden: bool,
    pub wire: [u8; 3],
    pub mesh: Option<usize>,
    pub lines: Vec<(Vec<[f32; 3]>, bool)>,
    pub camera: Option<Camera>,
    pub light: Option<Light>,
    pub issues: Vec<Issue>,
}

pub struct Mesh { pub name: String, pub tri: TriMesh, /// material index for every group
    pub mats: Vec<usize>, pub polys: usize, pub lo: [f32; 3], pub hi: [f32; 3] }

#[derive(Default)]
pub struct Scene {
    pub nodes: Vec<Node>,
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub textures: Vec<String>,
    /// File contents supplied by the host for each texture.
    pub images: Vec<Option<Vec<u8>>>,
    pub version: String,
    pub saved_by: Vec<String>,
    pub issues: Vec<Issue>,
    /// Extension of the format it was read from.
    pub format: &'static str,
    /// Metres per unit, when the file or its format says so.
    pub unit: Option<f64>,
    /// The file does not say which axis points up: `y_up` is what was assumed.
    pub guess_up: bool,
    pub y_up: bool,
    /// Vertex colours are part of the look, not hidden data.
    pub colors: bool,
    /// Other files this one refers to, besides textures.
    pub needs: Vec<String>,
    /// Those that nobody could supply.
    pub lacks: Vec<String>,
}

struct Geo { mesh: Option<PMesh>, shape: Option<Shape>, issues: Vec<Issue>, live: bool }

struct Eval<'g, 'a> { g: &'g Graph<'a> }

impl<'g, 'a> Eval<'g, 'a> {
    fn object(&self, i: usize, depth: usize) -> Geo {
        let mut o = Geo { mesh: None, shape: None, issues: vec![], live: false };
        if depth > 12 { return o }
        let g = self.g;
        let c = &g.objs[i];
        if matches!(c.id, 0x2032 | 0x2033) || g.id(i) == 0x405F22F529263A68 { return self.stack(i, depth) }
        let (id, sup, name) = (g.id(i), g.sup(i), g.class_name(i));
        let issue = |code, what: &str| Issue { code, what: what.to_string() };
        if sup == 0x40 {
            o.shape = self.shape(i);
            if o.shape.is_none() { o.issues.push(issue("object", &name)) }
            if let (Some(s), Some(p)) = (&o.shape, g.rf(i, 0).filter(|r| matches!(g.id(*r), 8 | 0x82)).map(|r| g.params(r))) { o.mesh = splines::rendered(s, &p); o.live = o.mesh.is_some() }
            return o;
        }
        if sup != 0x10 { return o }
        // Bones, targets and helper-like geometry are never rendered.
        if matches!(id, 0x1020 | 0x2ECCA84028BF6E8D | 0x9125) || matches!(name.as_str(), "Particle Sys" | "Wave Maker") { return o }
        if let Some(s) = c.first(0x08FE).filter(|s| s.container) {
            let mut notes = vec![];
            if let Some(m) = geom::stored(&s, &mut notes) {
                for n in notes { o.issues.push(issue("damaged", n.split(':').nth(1).unwrap_or(""))) }
                o.mesh = Some(m);
                if id == 0x192F60981BF8338D {
                    if let Some(p) = g.block(i).filter(|p| p.on(23, false)) { if let Some(n) = p.i(25).filter(|n| *n > 0) { md::subdivide(o.mesh.as_mut().unwrap(), n); } }
                }
                return o;
            }
            if matches!(id, 0xE44F10B3 | 0x192F60981BF8338D | 0x5D21369A) { return o } // an empty mesh
        }
        if let Some(p) = g.block(i) {
            if let Some((mut m, approx)) = prims::build(id, &name, &p) {
                m.sanitize();
                if approx { o.issues.push(issue("approx", &name)) }
                o.mesh = Some(m);
                return o;
            }
        }
        if matches!(id, 0x1C596B1A51DB4F2F | 0x01BBAC5F7BC209AF) || name == "Boolean" { return self.boolean(i, depth) }
        // Compound objects: show the first operand that has geometry.
        for r in g.refs(i).into_iter().flatten() {
            if matches!(g.sup(r), 0x10) || matches!(g.objs[r].id, 0x2032 | 0x2033) {
                let mut s = self.object(r, depth + 1);
                if s.mesh.is_some() { s.issues.push(issue("compound", &name)); return s }
            }
        }
        o.issues.push(issue(if id == 0x92AAB38C { "xref" } else if name.to_ascii_lowercase().contains("proxy") { "proxy" } else { "object" }, &name));
        o
    }

    fn shape(&self, i: usize) -> Option<Shape> {
        let g = self.g;
        if let 0x1993 = g.id(i) {
            // reference 0: rendering, 1: size/kerning/leading, 2: interpolation
            let r: Vec<Params> = g.refs(i).into_iter().flatten().filter(|r| g.id(*r) == 8).map(|r| g.params(r)).collect();
            return splines::text(&g.objs[i], r.get(1).or(r.first())?, r.get(2));
        }
        let blocks: Vec<Params> = g.refs(i).into_iter().flatten().filter(|r| matches!(g.id(*r), 8 | 0x82)).map(|r| g.params(r)).collect();
        let par = blocks.iter().rev().chain(blocks.iter()).find_map(|p| if p.map.len() < 11 { splines::parametric(g.id(i), p) } else { None });
        splines::stored(&g.objs[i]).or(par)
    }

    fn boolean(&self, i: usize, depth: usize) -> Geo {
        let g = self.g;
        let r = g.refs(i);
        let at = |k: usize| r.get(k).copied().flatten();
        let mut o = Geo { mesh: None, shape: None, issues: vec![], live: false };
        let side = |k: usize, o: &mut Geo| -> Option<PMesh> {
            let s = self.object(at(k)?, depth + 1);
            o.issues.extend(s.issues);
            let mut m = s.mesh?;
            if let Some(t) = at(k + 2).filter(|t| g.sup(*t) == 0x9008) { let t = g.transform(t); m.transform(&t); if t.det() < 0. { m.flip() } }
            Some(m)
        };
        let (a, b) = (side(0, &mut o), side(1, &mut o));
        let p = at(4).map(|p| g.params(p)).unwrap_or_default();
        o.mesh = match (a, b) {
            (Some(a), Some(b)) => {
                if a.nf() + b.nf() > csg::LIMIT { o.issues.push(Issue { code: "boolean", what: String::new() }); Some(a) } else {
                    // 0 union, 1 intersection, 2 A−B, 3 B−A, 4 cut
                    let m = match p.i(0).unwrap_or(2) { 0 => csg::boolean(&a, &b, csg::Op::Union), 1 => csg::boolean(&a, &b, csg::Op::Intersect), 3 => csg::boolean(&b, &a, csg::Op::Subtract), _ => csg::boolean(&a, &b, csg::Op::Subtract) };
                    if m.nf() == 0 { o.issues.push(Issue { code: "boolean", what: String::new() }); Some(a) } else { Some(m) }
                }
            }
            (a, b) => a.or(b),
        };
        o
    }

    fn stack(&self, i: usize, depth: usize) -> Geo {
        let g = self.g;
        let r = g.refs(i);
        let Some((base, mods)) = r.split_last() else { return Geo { mesh: None, shape: None, issues: vec![], live: false } };
        let apps: Vec<Chunk> = g.objs[i].kids().filter(|c| c.id == 0x2500 && c.container).collect();
        let app = |k: usize| if apps.len() == mods.len() { apps.get(k) } else { None };
        let Some(base) = base else { return Geo { mesh: None, shape: None, issues: vec![], live: false } };
        let mut o = self.object(*base, depth + 1);
        for k in (0..mods.len()).rev() {
            let Some(m) = mods[k] else { continue };
            self.modifier(m, app(k), &mut o);
        }
        o
    }

    fn modifier(&self, m: usize, app: Option<&Chunk>, o: &mut Geo) {
        let g = self.g;
        let (id, name) = (g.id(m), g.class_name(m));
        let refs = g.refs(m);
        let c = &g.objs[m];
        // 0x2505-style "disabled" flags are not stored uniformly; modifiers are assumed on.
        let p = g.block(m).unwrap_or_default();
        let ctx = md::context(app);
        let giz = refs.iter().flatten().find(|r| g.sup(**r) == 0x9008).map(|r| g.transform(*r)).unwrap_or(Mat::ID);
        let note = |o: &mut Geo, code: &'static str| o.issues.push(Issue { code, what: name.clone() });
        match id {
            0x60 => { // Edit Spline keeps the resulting shape in its local data
                match app.and_then(|a| a.first(0x2512)).and_then(|c| splines::stored(&c)) { Some(s) => o.shape = Some(s), None => note(o, "modifier") }
                return;
            }
            0xA0 | 0xB0 | 0x7F9E00001017 => {
                let Some(s) = &o.shape else { return };
                let l = splines::sample(&s.s, s.steps, s.optimize);
                let r = match id {
                    0xB0 => { let t = giz.inv().map(|i| i.mul(&ctx)); t.and_then(|t| splines::lathe(&l, &p, &t)) }
                    0xA0 => splines::extrude_levels(&p).map(|v| splines::extrude(&l, &v)),
                    _ => splines::bevel_levels(&p).map(|v| splines::extrude(&l, &v)),
                };
                match r { Some(mut r) => { r.sanitize(); o.mesh = Some(r); o.live = false; o.shape = None } None => note(o, "modifier") }
                return;
            }
            0x1F88220F25EBC866 => { // Sweep
                let Some(s) = &o.shape else { return };
                let l = splines::sample(&s.s, s.steps, s.optimize);
                let k = p.i(3).unwrap_or(3).max(0) as usize;
                let sec = refs.get(2 + k).copied().flatten().and_then(|r| self.shape(r));
                match sec {
                    Some(sc) if p.i(1).unwrap_or(0) == 0 && sc.s.len() == 1 => {
                        let sl = splines::sample(&sc.s, sc.steps, sc.optimize);
                        let v: Vec<[f64; 2]> = sl[0].p.iter().map(|p| [p[0], p[1]]).collect();
                        o.mesh = Some(splines::tube(&l, &v, true, true)); o.shape = None;
                        note(o, "approx");
                    }
                    _ => note(o, "modifier"),
                }
                return;
            }
            // Deformers whose saved pose is the mesh itself, and modifiers with no effect on shape.
            0x000156660095C723 | 0xA5CBA2A317BB6854 => { note(o, "pose"); return }
            0x100 if g.sup(m) == 0x810 => { note(o, "pose"); return }
            _ => {}
        }
        // Mesh modifiers convert a closed shape into a flat surface.
        if o.mesh.is_none() {
            if let Some(s) = &o.shape {
                let l = splines::sample(&s.s, s.steps, s.optimize);
                if l.iter().any(|l| l.closed) && !matches!(id, 0x25215824) {
                    let v = splines::Levels { l: vec![(0., 0.)], breaks: vec![], caps: [false, true], ids: false, smooth: true, across: true };
                    o.mesh = Some(splines::extrude(&l, &v));
                }
            }
        }
        let Some(mesh) = o.mesh.as_mut() else { return };
        let r = match id {
            0xF72B1 => md::uvw_map(mesh, &p, giz, ctx),
            0x72BA4E1F02DF2E3A | 0x72BA4F2902DF2E3A => md::unwrap(mesh, c),
            0x50 => md::edit_mesh(mesh, app),
            0x71A075B779AA6E1D => md::edit_poly(mesh, app),
            0x25215824 => {
                if let Some(i) = ctx.inv() { let t = i.mul(&giz).mul(&ctx); mesh.transform(&t); if t.det() < 0. { mesh.flip() } }
                Outcome::Done
            }
            0xF8612 => { let v = p.i(0).unwrap_or(1).clamp(1, 65535) as u16 - 1; for x in &mut mesh.mat { *x = v } Outcome::Done }
            0xF8613 => md::smooth(mesh, &p),
            0xF8614 => { if p.on(1, false) { mesh.flip() } Outcome::Done }
            0x0BE41A6E2D7E702B => md::symmetry(mesh, &p, giz, ctx, false),
            0x511BBE75EF92AA7C => { let r = md::symmetry(mesh, &p, giz, ctx, true); if let Outcome::Done = r { Outcome::Approx } else { r } }
            0x491D29A70D727B3E => { let n = p.i(0).unwrap_or(1); md::subdivide(mesh, n) }
            0x00007F9E00000032 => md::subdivide(mesh, p.i(4).unwrap_or(0)),
            0x6D84E8D03B9B1A16 => md::shell(mesh, &p),
            0x10 => md::warp(mesh, md::Warp::Bend, &p, giz, ctx),
            0x20 => md::warp(mesh, md::Warp::Taper, &p, giz, ctx),
            0x30 => md::warp(mesh, md::Warp::Twist, &p, giz, ctx),
            0x35CA1CDE4AA52AE3 => {
                let s = app.and_then(|a| a.first(0x2512)).and_then(|l| l.first(0x250).map(|s| (s, false)).or_else(|| l.first(0x240).map(|s| (s, true))));
                match s.and_then(|(s, poly)| geom::normal_spec(&s, poly, mesh)) { Some(n) => { mesh.normals = Some(n); Outcome::Done } None => Outcome::Skipped }
            }
            _ if name.starts_with("SWTPlug") || name.contains("Light") || name.contains("Material By") || name.contains("Select") || name == "MapScaler" => Outcome::Done,
            _ => Outcome::Skipped,
        };
        mesh.sanitize();
        match r { Outcome::Done => {} Outcome::Approx => note(o, "approx"), Outcome::Skipped => note(o, "modifier") }
    }
}

fn mat_from_offset(c: &Chunk) -> Mat {
    let f = |id| c.first(id).map(|c| c.f32s().iter().map(|v| *v as f64).collect::<Vec<_>>()).unwrap_or_default();
    let (t, r, s) = (f(0x96A), f(0x96B), f(0x96C));
    let mut m = if t.len() >= 3 { Mat::translate([t[0], t[1], t[2]]) } else { Mat::ID };
    if r.len() >= 4 { m = m.mul(&Mat::quat([-r[0], -r[1], -r[2], r[3]])) }
    if s.len() >= 3 { m = m.mul(&scale_matrix(&s)) }
    if m.finite() && m.det() != 0. { m } else { Mat::ID }
}

/// Bake a texture placement into UVs, so every export format shows it.
fn place(uv: [f32; 2], t: &TexRef) -> [f32; 2] {
    let (x, y) = (uv[0] as f64 - 0.5, uv[1] as f64 - 0.5);
    let (s, c) = t.angle.sin_cos();
    let r = [x * c - y * s - t.offset[0], x * s + y * c - t.offset[1]];
    [(r[0] * t.tiling[0] + 0.5) as f32, (r[1] * t.tiling[1] + 0.5) as f32]
}

pub(crate) fn finish(name: &str, p: &PMesh, slots: Option<&Slots>, wire: usize, mats: &[Material]) -> Mesh {
    let pick = |id: u16| match slots { None => wire, Some(Slots::One(m)) => *m, Some(Slots::Multi(t, n)) => t.get(&id).or_else(|| if *n > 0 { t.get(&(id % *n as u16)) } else { None }).or_else(|| t.values().min()).copied().unwrap_or(wire) };
    let mut t = TriMesh::from_poly(p);
    // Merge the groups that ended up with the same material.
    let mut by: BTreeMap<usize, Group> = BTreeMap::new();
    for g in std::mem::take(&mut t.groups) { let e = by.entry(pick(g.mat_id)).or_default(); e.idx.extend(g.idx); e.faces.extend(g.faces) }
    let main = |m: &Material| m.base.clone().or(m.alpha.clone()).or(m.normal.clone()).or(m.bump.clone()).or(m.rough.clone()).or(m.glow.clone());
    let moved = |r: &TexRef| r.offset != [0.; 2] || r.tiling != [1.; 2] || r.angle != 0. || r.channel != 1;
    if t.uv.is_some() && by.keys().any(|m| main(&mats[*m]).is_some_and(|r| moved(&r))) {
        let src = std::mem::take(&mut t);
        for r in [true] { if r { t.uv = Some(vec![]); if src.col.is_some() { t.col = Some(vec![]) } } }
        for (m, idx) in by.iter_mut() {
            let r = main(&mats[*m]).filter(|r| moved(r));
            let set = match &r { Some(r) if r.channel == 2 => src.uv2.as_ref().or(src.uv.as_ref()), _ => src.uv.as_ref() }.unwrap();
            let mut map = vec![u32::MAX; src.pos.len()];
            let Group { idx, faces, .. } = idx;
            let mut left = 0;
            let corners = faces.iter_mut().filter(|i| if left == 0 { left = **i; false } else { left -= 1; true });
            for i in idx.iter_mut().chain(corners) {
                let k = *i as usize;
                if map[k] == u32::MAX {
                    map[k] = t.pos.len() as u32;
                    t.pos.push(src.pos[k]); t.nrm.push(src.nrm[k]);
                    t.uv.as_mut().unwrap().push(match &r { Some(r) => place(set[k], r), None => set[k] });
                    if let (Some(d), Some(s)) = (&mut t.col, &src.col) { d.push(s[k]) }
                }
                *i = map[k];
            }
        }
    }
    let keys: Vec<usize> = by.keys().copied().collect();
    t.groups = by.into_iter().map(|(m, g)| Group { mat_id: m as u16, ..g }).collect();
    t.uv2 = None;
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &t.pos { for c in 0..3 { lo[c] = lo[c].min(p[c]); hi[c] = hi[c].max(p[c]) } }
    Mesh { name: name.into(), tri: t, mats: keys, polys: p.nf(), lo, hi }
}

/// World transforms, parents first whatever their order in the file.
pub(crate) fn settle(nodes: &mut Vec<Node>) {
    let mut done = vec![0u8; nodes.len()];
    fn world(i: usize, n: &mut Vec<Node>, d: &mut Vec<u8>, depth: usize) {
        if d[i] != 0 { return }
        d[i] = 1;
        let mut w = n[i].local;
        if let Some(p) = n[i].parent { if depth > 2000 || d[p] == 1 { n[i].parent = None } else { world(p, n, d, depth + 1); w = n[p].world.mul(&w) } }
        n[i].world = w;
        d[i] = 2;
    }
    for i in 0..nodes.len() { world(i, nodes, &mut done, 0) }
}

/// Read a 3ds Max scene.
pub fn load(data: &[u8]) -> Result<Scene, String> {
    let raw = Raw::read(data)?;
    let g = Graph::new(&raw);
    if g.objs.is_empty() { return Err("empty".into()) }
    let mut out = Scene { format: "max", ..Default::default() };
    for s in &raw.summary {
        if let Some(v) = s.strip_prefix("3ds Max Version:") { out.version = v.trim().replace(',', ".") }
        if s.starts_with("User Name=") { out.saved_by.push(s[10..].into()) }
    }
    let ids: Vec<usize> = (0..g.objs.len()).filter(|i| g.sup(*i) == 1 && g.id(*i) != 2 && g.objs[*i].first(0x0962).is_some()).collect();
    let index: HashMap<usize, usize> = ids.iter().enumerate().map(|(a, b)| (*b, a)).collect();
    let mut rd = Reader { g: &g, lib: Library::default() };
    let mut wires: HashMap<[u8; 3], usize> = HashMap::new();
    struct Job { obj: usize, off: Mat, slots: Option<Slots>, wire: usize, name: String }
    let mut jobs: Vec<Job> = vec![];
    let mut keys: HashMap<(usize, Option<usize>, [u64; 12], usize), usize> = HashMap::new();
    let mut job_of: Vec<Option<usize>> = vec![];
    for i in &ids {
        let c = &g.objs[*i];
        let r = g.refs(*i);
        let at = |k: usize| r.get(k).copied().flatten();
        let head = c.first(0x960).map(|c| c.u32s()).unwrap_or_default();
        let flags = head.get(1).copied().unwrap_or(0);
        let w = c.first(0x99C).map(|c| c.data.to_vec()).unwrap_or_default();
        let wire = if w.len() >= 3 { [w[0], w[1], w[2]] } else { [150, 150, 150] };
        let layer = at(6).and_then(|l| g.objs[l].first(0x1010)).map(|c| { let d = c.data; if d.len() > 1 && d[1] == 0 { utf16(d) } else { ansi(d) } }).unwrap_or_default();
        let (mut base, mut mods, mut guard) = (at(1), vec![], 0);
        while let Some(b) = base {
            guard += 1;
            if guard > 12 || !matches!(g.objs[b].id, 0x2032 | 0x2033) { break }
            let r = g.refs(b);
            mods.extend(r[..r.len().saturating_sub(1)].iter().flatten().map(|m| g.class_name(*m)));
            base = r.last().copied().flatten();
        }
        let sup = base.map_or(0, |b| g.sup(b));
        let kind = match sup { 0x10 if g.id(base.unwrap()) != 0x1020 => Kind::Mesh, 0x20 => Kind::Camera, 0x30 => Kind::Light, 0x40 => Kind::Shape, _ => if flags & 0x40 != 0 { Kind::Group } else { Kind::Helper } };
        let mut n = Node { name: c.first(0x962).map(|c| c.text()).unwrap_or_default(), parent: head.first().and_then(|p| index.get(&(*p as usize)).copied()), local: at(0).map(|t| g.transform(t)).unwrap_or(Mat::ID), world: Mat::ID,
            kind, class: base.map(|b| g.class_name(b)).unwrap_or_default(), modifiers: mods, layer, hidden: flags & 0x0010_0000 != 0, wire, mesh: None, lines: vec![], camera: None, light: None, issues: vec![] };
        if let Some(b) = base {
            let p = if matches!(kind, Kind::Camera | Kind::Light) { g.block(b).unwrap_or_default() } else { Params::default() };
            if kind == Kind::Camera {
                let mut f = p.f(0).filter(|f| *f > 0.01 && *f < 3.1).unwrap_or(0.785);
                if g.id(b) == 0x28E8008D46697218 { if let (Some(w), Some(l)) = (p.f(4), p.f(5)) { if w > 0. && l > 0. { f = 2. * (w / 2. / l).atan() } } }
                n.camera = Some(Camera { hfov: f, distance: p.f(1).unwrap_or(100.), ortho: g.objs[b].first(0x268C).is_some() });
            }
            if kind == Kind::Light {
                let k = match g.id(b) { 0x1011 => "omni", 0x1012 | 0x1014 => "spot", 0x1013 | 0x1015 => "directional", _ => if n.class.contains("Sky") { "sky" } else { "area" } };
                n.light = Some(Light { kind: k, color: p.c(0).unwrap_or([1.; 3]).map(|c| c.clamp(0., 1.)), power: p.f(1).filter(|v| *v >= 0. && *v < 1e6).unwrap_or(1.), hot: p.f(4).unwrap_or(43.), fall: p.f(5).unwrap_or(45.), on: g.objs[b].first(0x2580).map_or(true, |c| c.data.iter().any(|b| *b != 0)) });
            }
        }
        job_of.push(None);
        if matches!(kind, Kind::Mesh | Kind::Shape) {
            let obj = at(1).unwrap();
            let off = mat_from_offset(c);
            let mat = at(3).filter(|m| g.sup(*m) == 0xC00);
            let wi = if mat.is_none() { *wires.entry(wire).or_insert_with(|| { rd.lib.mats.push(Material { name: format!("Wire {:02X}{:02X}{:02X}", wire[0], wire[1], wire[2]), class: "Wire".into(), color: wire.map(|c| (c as f64 / 255.).powf(2.2)), ..Default::default() }); rd.lib.mats.len() - 1 }) } else { 0 };
            let mut k = [0u64; 12];
            for r in 0..3 { for q in 0..4 { k[r * 4 + q] = off.0[r][q].to_bits() } }
            let j = *keys.entry((obj, mat, k, wi)).or_insert_with(|| { jobs.push(Job { obj, off, slots: mat.map(|m| rd.slots(m, 0)), wire: wi, name: n.name.clone() }); jobs.len() - 1 });
            job_of[out.nodes.len()] = Some(j);
        }
        out.nodes.push(n);
    }
    let lib = rd.lib;
    let ev = Eval { g: &g };
    type Done = (Option<Mesh>, Vec<(Vec<[f32; 3]>, bool)>, Vec<Issue>);
    let run = |j: &Job| -> Done {
        let work = || {
            let mut o = ev.object(j.obj, 0);
            let lines = o.shape.iter().flat_map(|s| splines::sample(&s.s, s.steps, s.optimize)).map(|l| (l.p.iter().map(|p| j.off.pt(*p).map(|c| c as f32)).collect(), l.closed)).collect();
            let m = o.mesh.as_mut().map(|m| {
                if !j.off.is_id() { m.transform(&j.off); if j.off.det() < 0. { m.flip() } }
                finish(&j.name, m, j.slots.as_ref(), j.wire, &lib.mats)
            }).filter(|m| m.tri.tri_count() > 0);
            o.issues.dedup();
            (m, lines, o.issues)
        };
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| (None, vec![], vec![Issue { code: "damaged", what: String::new() }]))
    };
    let mut res: Vec<Option<Done>> = jobs.iter().map(|_| None).collect();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let cells = std::sync::Mutex::new(&mut res);
        std::thread::scope(|s| for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(jobs.len().max(1)) {
            let _ = std::thread::Builder::new().stack_size(16 << 20).spawn_scoped(s, || loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= jobs.len() { break }
                let r = run(&jobs[i]);
                cells.lock().unwrap()[i] = Some(r);
            });
        });
    }
    for (i, r) in res.iter_mut().enumerate() { if r.is_none() { *r = Some(run(&jobs[i])) } }
    let mut mesh_of = vec![None; jobs.len()];
    let mut extra: Vec<(Vec<(Vec<[f32; 3]>, bool)>, Vec<Issue>)> = vec![];
    for (i, r) in res.into_iter().enumerate() {
        let (m, l, s) = r.unwrap();
        if let Some(m) = m { out.meshes.push(m); mesh_of[i] = Some(out.meshes.len() - 1) }
        extra.push((l, s));
    }
    for (n, j) in out.nodes.iter_mut().zip(&job_of) {
        if let Some(j) = j { n.mesh = mesh_of[*j]; n.lines = extra[*j].0.clone(); n.issues = extra[*j].1.clone(); if n.mesh.is_some() { n.kind = Kind::Mesh } }
    }
    settle(&mut out.nodes);
    // Aim cameras and lights at their targets.
    for (k, i) in ids.iter().enumerate() {
        let Some(t) = g.rf(*i, 0) else { continue };
        let target = match g.id(t) { 0x2006 => g.refs(t).into_iter().flatten().find_map(|r| index.get(&r).copied()), _ => None };
        if let Some(t) = target {
            let (p, q) = (out.nodes[k].world.col(3), out.nodes[t].world.col(3));
            let Some(w) = Mat::aim(p, q) else { continue };
            out.nodes[k].world = w;
            if let Some(pw) = out.nodes[k].parent.map(|p| out.nodes[p].world).unwrap_or(Mat::ID).inv() { out.nodes[k].local = pw.mul(&w) }
            if let Some(c) = &mut out.nodes[k].camera { c.distance = len(sub(p, q)) }
        }
    }
    // Scenes saved without gamma correction store display colours; convert them to linear.
    let gamma = chunks(&raw.config).find(|c| c.id == 0x2160).and_then(|c| c.first(0x100)).and_then(|c| c.u32()).unwrap_or(0);
    out.materials = lib.mats;
    if gamma == 0 {
        let lin = |c: &mut [f64; 3]| for v in c { *v = v.max(0.).powf(2.2) };
        for m in out.materials.iter_mut().filter(|m| m.class != "Wire") { lin(&mut m.color); lin(&mut m.plain); lin(&mut m.emissive) }
    }
    out.images = lib.textures.iter().map(|_| None).collect();
    out.textures = lib.textures;
    Ok(out)
}
