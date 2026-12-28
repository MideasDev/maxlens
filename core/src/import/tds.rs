// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! 3D Studio .3ds (DOS and 3ds Max exports).
use super::*;
use crate::scene::ansi;

/// Chunks inside `d`: id and contents. A wrong size stops the walk.
fn kids(d: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    let mut o = 0;
    std::iter::from_fn(move || {
        let h = d.get(o..o + 6)?;
        let n = u32::from_le_bytes([h[2], h[3], h[4], h[5]]) as usize;
        if n < 6 { return None }
        let e = (o + n).min(d.len());
        let r = (u16::from_le_bytes([h[0], h[1]]), &d[o + 6..e]);
        o += n;
        Some(r)
    })
}
fn u16s(d: &[u8], o: usize) -> Option<u16> { Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?)) }
fn f(d: &[u8], o: usize) -> Option<f64> { Some(f32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?) as f64).filter(|v| v.is_finite()) }
fn v3(d: &[u8], o: usize) -> Option<V3> { Some([f(d, o)?, f(d, o + 4)?, f(d, o + 8)?]) }
fn cstr(d: &[u8]) -> (String, &[u8]) { let n = d.iter().position(|c| *c == 0).unwrap_or(d.len()); (ansi(&d[..n]), d.get(n + 1..).unwrap_or(&[])) }
/// Colour chunk to linear. The gamma-corrected variants only exist next to the plain ones.
fn colour(d: &[u8]) -> Option<[f64; 3]> {
    kids(d).find_map(|(i, c)| match i { 0x0010 | 0x0013 => v3(c, 0).map(linear), 0x0011 | 0x0012 => Some(linear([*c.first()?, *c.get(1)?, *c.get(2)?].map(|v| v as f64 / 255.))), _ => None })
}
fn percent(d: &[u8]) -> Option<f64> { kids(d).find_map(|(i, c)| match i { 0x0030 => u16s(c, 0).map(|v| v as i16 as f64 / 100.), 0x0031 => f(c, 0).map(|v| if v > 1. { v / 100. } else { v }), _ => None }) }

struct Obj { name: String, mesh: Option<PMesh>, m: Mat, groups: Vec<(String, Vec<u16>)>, hidden: bool }
struct Key { name: String, inst: String, id: usize, parent: Option<usize>, pivot: V3, t: V3, r: ([f64; 3], f64), s: V3 }

fn mesh(d: &[u8], o: &mut Obj) {
    let mut p = PMesh::default();
    let mut uv: Vec<[f32; 3]> = vec![];
    for (i, c) in kids(d) {
        match i {
            0x4110 => p.v = c.get(2..).unwrap_or(&[]).chunks_exact(12).take(u16s(c, 0).unwrap_or(0) as usize).map(|b| v3(b, 0).unwrap_or([0.; 3])).collect(),
            0x4140 => uv = c.get(2..).unwrap_or(&[]).chunks_exact(8).take(u16s(c, 0).unwrap_or(0) as usize).map(|b| [f(b, 0).unwrap_or(0.) as f32, f(b, 4).unwrap_or(0.) as f32, 0.]).collect(),
            0x4160 => { let r: Vec<f32> = c.chunks_exact(4).take(12).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect(); if r.len() == 12 { o.m = Mat::from_rows(&r) } }
            0x4120 => {
                let n = u16s(c, 0).unwrap_or(0) as usize;
                let faces = c.get(2..).unwrap_or(&[]);
                for b in faces.chunks_exact(8).take(n) { p.push(&[0, 2, 4].map(|k| u16s(b, k).unwrap() as u32), 0, 0) }
                for (i, c) in kids(faces.get(n * 8..).unwrap_or(&[])) {
                    match i {
                        0x4130 => { let (name, r) = cstr(c); let n = u16s(r, 0).unwrap_or(0) as usize; o.groups.push((name, r.get(2..).unwrap_or(&[]).chunks_exact(2).take(n).map(|b| u16::from_le_bytes([b[0], b[1]])).collect())) }
                        0x4150 => for (s, b) in p.smg.iter_mut().zip(c.chunks_exact(4)) { *s = u32::from_le_bytes(b.try_into().unwrap()) },
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    if !uv.is_empty() && uv.len() >= p.v.len() { p.maps.insert(1, MapCh { tv: uv, loops: p.loops.clone() }); }
    if p.nf() > 0 { o.mesh = Some(p) }
}

fn material(k: &mut Maker, d: &[u8]) -> usize {
    let mut m = Material { class: "3D Studio".into(), ..Default::default() };
    let mut glow = 0.;
    for (i, c) in kids(d) {
        match i {
            0xA000 => m.name = cstr(c).0,
            0xA020 => if let Some(c) = colour(c) { m.color = c; m.plain = c },
            0xA040 => if let Some(p) = percent(c) { m.roughness = (1. - 0.8 * p.clamp(0., 1.)).clamp(0.1, 1.) },
            0xA050 => if let Some(p) = percent(c) { m.opacity = (1. - p).clamp(0., 1.) },
            0xA081 => m.two_sided = true,
            0xA084 => glow = percent(c).unwrap_or(0.).clamp(0., 1.),
            0xA200 | 0xA210 | 0xA230 | 0xA33D => {
                let (mut file, mut flags, mut scale, mut off, mut ang) = (String::new(), 0, [1.; 2], [0.; 2], 0.);
                for (i, c) in kids(c) { match i { 0xA300 => file = cstr(c).0, 0xA351 => flags = u16s(c, 0).unwrap_or(0), 0xA354 => scale[1] = f(c, 0).unwrap_or(1.), 0xA356 => scale[0] = f(c, 0).unwrap_or(1.), 0xA358 => off[0] = f(c, 0).unwrap_or(0.), 0xA35A => off[1] = f(c, 0).unwrap_or(0.), 0xA35C => ang = f(c, 0).unwrap_or(0.).to_radians(), _ => {} } }
                if file.is_empty() { continue }
                let mut t = k.tex(&file, None);
                for q in 0..2 { if scale[q].abs() > 1e-6 { t.tiling[q] = scale[q] } t.offset[q] = off[q]; t.mirror[q] = flags & 2 != 0; t.wrap[q] = flags & 0x10 == 0 }
                t.angle = ang;
                t.amount = percent(c).unwrap_or(1.);
                match i { 0xA200 => m.base = Some(t), 0xA210 => m.alpha = Some(t), 0xA230 => m.bump = Some(t), _ => m.glow = Some(t) }
            }
            _ => {}
        }
    }
    if m.base.is_some() { m.color = [1.; 3] }
    m.emissive = if m.glow.is_some() { [1.; 3] } else { m.plain.map(|c| c * glow) };
    if let (Some(a), Some(b)) = (&mut m.alpha, &m.base) { if a.tex == b.tex { a.pick = 4 } }
    k.mat(m)
}

fn key(d: &[u8], next: usize) -> Key {
    let mut k = Key { name: String::new(), inst: String::new(), id: next, parent: None, pivot: [0.; 3], t: [0.; 3], r: ([0., 0., 1.], 0.), s: [1.; 3] };
    // Only the first key of every track. After the frame number, its flags announce up to five extra floats.
    let first = |c: &[u8]| -> Option<usize> { if u16s(c, 10)? == 0 { return None } Some(14 + 2 + (u16s(c, 18)? & 0x1F).count_ones() as usize * 4 + 4) };
    for (i, c) in kids(d) {
        match i {
            0xB030 => k.id = u16s(c, 0).unwrap_or(0) as usize,
            0xB010 => { let (n, r) = cstr(c); k.name = n; k.parent = u16s(r, 4).filter(|p| *p != 0xFFFF).map(|p| p as usize) }
            0xB011 => k.inst = cstr(c).0,
            0xB013 => k.pivot = v3(c, 0).unwrap_or([0.; 3]),
            0xB020 => if let Some(v) = first(c).and_then(|o| v3(c, o)) { k.t = v },
            0xB021 => if let Some((a, v)) = first(c).and_then(|o| Some((f(c, o)?, v3(c, o + 4)?))) { k.r = (v, a) },
            0xB022 => if let Some(v) = first(c).and_then(|o| v3(c, o)) { k.s = v },
            _ => {}
        }
    }
    k
}

pub fn load(d: &[u8]) -> Result<Scene, String> {
    let mut k = Maker::new("3ds");
    let body = &d[6..];
    let (mut objs, mut mats, mut keys): (Vec<Obj>, HashMap<String, usize>, Vec<Key>) = (vec![], HashMap::new(), vec![]);
    let mut others: Vec<(String, u16, &[u8], bool)> = vec![];
    let mut version = 0;
    for (i, c) in kids(body) {
        match i {
            0x0002 => version = u16s(c, 0).unwrap_or(0),
            0x3D3D => for (i, c) in kids(c) {
                if i == 0xAFFF { let m = material(&mut k, c); mats.insert(k.s.materials[m].name.clone(), m); }
                if i != 0x4000 { continue }
                let (name, r) = cstr(c);
                let hidden = kids(r).any(|(i, _)| i == 0x4010);
                for (i, c) in kids(r) {
                    if i == 0x4100 { let mut o = Obj { name: name.clone(), mesh: None, m: Mat::ID, groups: vec![], hidden }; mesh(c, &mut o); objs.push(o) }
                    if matches!(i, 0x4600 | 0x4700) { others.push((name.clone(), i, c, hidden)) }
                }
            },
            0xB000 => for (i, c) in kids(c) { if i == 0xB002 { let n = keys.len(); keys.push(key(c, n)) } },
            _ => {}
        }
    }
    if version > 0 { k.s.version = version.to_string() }

    // Vertices are stored in scene coordinates; the matrix only tells where the object's own axes are.
    let mut place: Vec<Mat> = vec![];
    let mut geo: Vec<Option<usize>> = vec![];
    for o in &mut objs {
        let w = if o.m.finite() && o.m.det() > 1e-12 && o.m.inv().is_some_and(|i| i.finite()) { o.m } else { Mat::ID };
        place.push(w);
        let Some(mut m) = o.mesh.take() else { geo.push(None); continue };
        if !w.is_id() { m.transform(&w.inv().unwrap()) }
        let mut ids = vec![k.grey()];
        for (n, faces) in &o.groups {
            let id = *mats.entry(n.clone()).or_insert_with(|| k.grey());
            ids.push(id);
            let at = ids.len() as u16 - 1;
            for f in faces { if let Some(m) = m.mat.get_mut(*f as usize) { *m = at } }
        }
        geo.push(k.mesh(&o.name, m, &ids));
    }

    // Transforms of the keyframer, which holds the hierarchy, the instances and the empties.
    let at: HashMap<usize, usize> = keys.iter().enumerate().map(|(i, k)| (k.id, i)).collect();
    let up = |i: usize| keys[i].parent.and_then(|p| at.get(&p).copied()).filter(|p| *p != i);
    let pose = |i: usize| -> Mat {
        let (mut w, mut c, mut n) = (Mat::ID, Some(i), 0);
        while let Some(i) = c {
            let q = &keys[i];
            let (a, h) = (norm(q.r.0), -q.r.1 / 2.);
            w = Mat::translate(q.t).mul(&Mat::quat([a[0] * h.sin(), a[1] * h.sin(), a[2] * h.sin(), h.cos()])).mul(&Mat::scale(q.s)).mul(&w);
            n += 1;
            c = up(i).filter(|_| n < 200);
        }
        w
    };
    let find: HashMap<&str, usize> = objs.iter().enumerate().rev().map(|(i, o)| (o.name.as_str(), i)).collect();
    let mut first: HashMap<usize, Mat> = HashMap::new();
    let mut worlds: Vec<Mat> = vec![];
    let mut nodes: Vec<usize> = vec![];
    for (i, q) in keys.iter().enumerate() {
        let me = pose(i).mul(&Mat::translate(mul(q.pivot, -1.)));
        let (w, n) = match find.get(q.name.as_str()) {
            Some(o) => {
                // The first node sits where the mesh was stored; further ones are instances placed relative to it.
                let w = match first.get(o) { None => { first.insert(*o, me); place[*o] } Some(f) => f.inv().map_or(place[*o], |f| { let rel = me.mul(&f); if rel.finite() { rel.mul(&place[*o]) } else { place[*o] } }) };
                let n = k.node(if q.inst.is_empty() { &q.name } else { &q.inst }, None, w, Kind::Mesh, "Mesh");
                k.s.nodes[n].mesh = geo[*o];
                k.s.nodes[n].hidden = objs[*o].hidden;
                (w, n)
            }
            None => { let w = pose(i); (w, k.node(if q.name == "$$$DUMMY" && !q.inst.is_empty() { &q.inst } else { &q.name }, None, w, Kind::Group, "Dummy")) }
        };
        worlds.push(w);
        nodes.push(n);
    }
    for i in 0..keys.len() {
        // A parent without a usable inverse would lose its children: leave them at the root.
        if let Some(p) = up(i) { if let Some(inv) = worlds[p].inv().filter(|m| m.finite()) { k.s.nodes[nodes[i]].parent = Some(nodes[p]); k.s.nodes[nodes[i]].local = inv.mul(&worlds[i]) } }
    }
    for (i, o) in objs.iter().enumerate() {
        if first.contains_key(&i) || geo[i].is_none() { continue }
        let n = k.node(&o.name, None, place[i], Kind::Mesh, "Mesh");
        k.s.nodes[n].mesh = geo[i];
        k.s.nodes[n].hidden = o.hidden;
    }
    for (name, id, c, hidden) in others {
        let Some(p) = v3(c, 0) else { continue };
        if id == 0x4700 {
            let (Some(q), lens) = (v3(c, 12), f(c, 28).unwrap_or(45.)) else { continue };
            let Some(w) = Mat::aim(p, q) else { continue };
            let n = k.node(&name, None, w, Kind::Camera, "Camera");
            k.s.nodes[n].camera = Some(Camera { hfov: (2400. / lens.max(1.)).clamp(1., 175.).to_radians(), distance: len(sub(p, q)), ortho: false });
        } else {
            let r = c.get(12..).unwrap_or(&[]);
            let spot = kids(r).find(|x| x.0 == 0x4610).map(|x| x.1);
            let q = spot.and_then(|s| v3(s, 0));
            let n = k.node(&name, None, q.and_then(|q| Mat::aim(p, q)).unwrap_or(Mat::translate(p)), Kind::Light, if spot.is_some() { "Spot" } else { "Omni" });
            k.s.nodes[n].light = Some(Light { kind: if spot.is_some() { "spot" } else { "omni" }, color: colour(r).unwrap_or([1.; 3]), power: kids(r).find(|x| x.0 == 0x465B).and_then(|x| f(x.1, 0)).unwrap_or(1.), hot: spot.and_then(|s| f(s, 12)).unwrap_or(43.), fall: spot.and_then(|s| f(s, 16)).unwrap_or(45.), on: !kids(r).any(|x| x.0 == 0x4620) });
            k.s.nodes[n].hidden = hidden;
        }
    }
    k.done()
}
