// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Wavefront OBJ with its MTL materials.
use super::*;

fn words(l: &[u8]) -> impl Iterator<Item = &[u8]> { l.split(|c| c.is_ascii_whitespace()).filter(|w| !w.is_empty()) }
fn str(b: &[u8]) -> String { crate::scene::ansi(b.trim_ascii()) }
/// Lines with their continuations (`\` at the end) joined.
fn lines(d: &[u8], mut f: impl FnMut(&[u8])) {
    let mut long: Vec<u8> = vec![];
    for l in text(d).split(|c| matches!(c, b'\n' | b'\r')) {
        if l.last() == Some(&b'\\') { long.extend_from_slice(&l[..l.len() - 1]); long.push(b' '); continue }
        if long.is_empty() { f(l.trim_ascii()) } else { if l.is_empty() { continue } long.extend_from_slice(l); f(long.trim_ascii()); long.clear() }
    }
}

struct Part { name: String, m: PMesh, uv: Vec<u32>, nrm: Vec<u32>, mats: Vec<usize>, pos: HashMap<u32, u32> }

pub fn load(d: &[u8], o: &Open) -> Result<Scene, String> {
    let mut k = Maker::new("obj");
    // Not written in the file: metres and Y up are what most programs assume.
    k.s.guess_up = true;
    k.s.y_up = o.y_up.unwrap_or(true);
    let up = k.s.y_up;
    let mut objects = false;
    lines(d, |l| {
        if l.starts_with(b"mtllib") && l.len() > 7 {
            let s = str(&l[7..]);
            // Several libraries on one line, or one name with spaces.
            let l: Vec<String> = if s.to_lowercase().matches(".mtl").count() > 1 { s.split_inclusive(".mtl").map(|x| x.trim().to_string()).collect() } else { vec![s] };
            for n in l { if !k.s.needs.contains(&n) && k.s.needs.len() < 64 { k.s.needs.push(n) } }
        }
        objects |= l.starts_with(b"o ");
    });
    if !o.last && !k.s.needs.is_empty() { return Ok(k.s) }
    let mut lib: HashMap<String, usize> = HashMap::new();
    for n in k.s.needs.clone() { if let Some(b) = o.side.get(&n) { mtl(b, &mut k, &mut lib) } }

    let (mut v, mut vt, mut vn, mut vc): (Vec<V3>, Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 3]>) = (vec![], vec![], vec![], vec![]);
    let mut parts: Vec<Part> = vec![];
    let mut by: HashMap<String, usize> = HashMap::new();
    let (mut cur, mut mat, mut smg) = (usize::MAX, usize::MAX, 0u32);
    let mut name = String::from("Model");
    let mut f: Vec<[u32; 3]> = vec![];
    lines(d, |l| {
        let Some((key, rest)) = l.iter().position(|c| c.is_ascii_whitespace()).map(|i| (&l[..i], &l[i + 1..])) else { return };
        match key {
            b"v" => {
                let mut p = [0f64; 7];
                let mut n = 0;
                for w in words(rest).take(7) { p[n] = number(w).unwrap_or(0.); n += 1 }
                let q = [p[0], p[1], p[2]];
                v.push(if up { Z_UP.pt(q) } else { q });
                if n >= 6 { vc.resize(v.len() - 1, [1.; 3]); let c = if n == 6 { [p[3], p[4], p[5]] } else { [p[4], p[5], p[6]] }; vc.push(linear(c).map(|c| c as f32)) }
            }
            b"vt" => { let mut p = [0f32; 3]; for (i, w) in words(rest).take(2).enumerate() { p[i] = number(w).unwrap_or(0.) as f32 } vt.push(p) }
            b"vn" => { let mut p = [0f64; 3]; for (i, w) in words(rest).take(3).enumerate() { p[i] = number(w).unwrap_or(0.) } vn.push(if up { Z_UP.dir(p) } else { p }.map(|c| c as f32)) }
            b"f" | b"fo" => {
                f.clear();
                for w in words(rest) {
                    let mut c = [u32::MAX; 3];
                    for (i, x) in w.split(|c| *c == b'/').take(3).enumerate() {
                        let n = [v.len(), vt.len(), vn.len()][i] as i64;
                        let j = std::str::from_utf8(x).ok().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
                        let j = if j < 0 { n + j } else { j - 1 };
                        if j >= 0 && j < n { c[i] = j as u32 }
                    }
                    f.push(c);
                }
                // Repeating the first corner at the end is a common slip.
                if f.len() > 3 && f[0][0] == f[f.len() - 1][0] { f.pop(); }
                if f.len() < 3 || f.iter().any(|c| c[0] == u32::MAX) { return }
                if cur == usize::MAX {
                    cur = *by.entry(name.clone()).or_insert_with(|| { parts.push(Part { name: name.clone(), m: PMesh::default(), uv: vec![], nrm: vec![], mats: vec![], pos: HashMap::new() }); parts.len() - 1 });
                }
                if mat == usize::MAX { mat = k.grey() }
                let p = &mut parts[cur];
                let id = p.mats.iter().rposition(|m| *m == mat).unwrap_or_else(|| { p.mats.push(mat); p.mats.len() - 1 });
                let g: Vec<u32> = f.iter().map(|c| *p.pos.entry(c[0]).or_insert_with(|| { p.m.v.push(v[c[0] as usize]); p.m.v.len() as u32 - 1 })).collect();
                p.m.push(&g, smg, id.min(65535) as u16);
                p.uv.extend(f.iter().map(|c| c[1]));
                p.nrm.extend(f.iter().map(|c| c[2]));
            }
            b"o" => { name = str(rest); cur = usize::MAX }
            b"g" if !objects => { name = str(rest); cur = usize::MAX }
            b"s" => smg = match rest.trim_ascii() { b"off" | b"0" => 0, n => std::str::from_utf8(n).ok().and_then(|s| s.parse::<u32>().ok()).map_or(1, |n| 1 << (n.max(1) - 1) % 32) },
            b"usemtl" => { let n = str(rest); mat = match lib.get(&n) { Some(m) => *m, None => { let m = k.mat(Material { name: n.clone(), class: "MTL".into(), known: false, ..Default::default() }); lib.insert(n, m); m } } }
            _ => {}
        }
    });
    if parts.is_empty() { return Err(if v.is_empty() { "empty" } else { "points" }.into()) }
    if !vc.is_empty() { vc.resize(v.len(), [1.; 3]); k.s.colors = true }
    for mut p in parts {
        // Texture coordinates and normals are optional corner by corner.
        let used = |ix: &[u32], tv: &[[f32; 3]]| -> Option<MapCh> {
            if ix.iter().all(|i| *i == u32::MAX) { return None }
            let (mut m, mut at) = (MapCh::default(), HashMap::new());
            m.loops = ix.iter().map(|i| *at.entry(*i).or_insert_with(|| { m.tv.push(tv.get(*i as usize).copied().unwrap_or([0.; 3])); m.tv.len() as u32 - 1 })).collect();
            Some(m)
        };
        if let Some(m) = used(&p.uv, &vt) { p.m.maps.insert(1, m); }
        if p.nrm.iter().any(|i| *i != u32::MAX) { p.m.normals = Some(p.nrm.iter().map(|i| vn.get(*i as usize).copied().unwrap_or([0.; 3])).collect()) }
        if k.s.colors { let mut back = vec![0u32; p.m.v.len()]; for (g, l) in &p.pos { back[*l as usize] = *g } p.m.maps.insert(0, MapCh { tv: back.iter().map(|g| vc[*g as usize]).collect(), loops: p.m.loops.clone() }); }
        let n = if p.name.is_empty() { "Model" } else { &p.name };
        if let Some(i) = k.mesh(n, p.m, &p.mats) { let n = k.node(n, None, Mat::ID, Kind::Mesh, "Mesh"); k.s.nodes[n].mesh = Some(i) }
    }
    if k.s.colors { if let Some(g) = k.grey { k.s.materials[g].color = [1.; 3]; k.s.materials[g].plain = [1.; 3] } }
    k.done()
}

/// `-option value …` pairs, then a file name that may contain spaces.
fn map(k: &mut Maker, rest: &[u8]) -> Option<TexRef> {
    let s = str(rest);
    let (mut scale, mut shift, mut amount, mut clamp) = ([1.; 2], [0.; 2], 1., false);
    let mut left = s.as_str();
    while left.starts_with('-') {
        let mut w = left.split_whitespace();
        let op = w.next()?;
        let vals: Vec<&str> = w.clone().take(3).take_while(|x| x.parse::<f64>().is_ok()).collect();
        let v: Vec<f64> = vals.iter().filter_map(|x| x.parse().ok()).collect();
        let used = match op {
            "-s" | "-o" | "-t" => {
                if op != "-t" { let d = if op == "-s" { &mut scale } else { &mut shift }; for i in 0..2 { if let Some(x) = v.get(i) { d[i] = *x } } }
                v.len()
            }
            "-mm" => v.len().min(2),
            "-bm" => { amount = v.first().copied().unwrap_or(1.); 1 }
            "-clamp" => { clamp = w.next() == Some("on"); 1 }
            _ => 1,
        };
        // Skip the option and the words it used.
        for _ in 0..=used { let t = left.trim_start(); left = t.find(char::is_whitespace).map_or("", |i| &t[i..]) }
        left = left.trim_start();
    }
    if left.is_empty() { return None }
    let mut t = k.tex(left, None).placed(scale, shift);
    t.amount = amount;
    t.wrap = [!clamp; 2];
    Some(t)
}

fn mtl(d: &[u8], k: &mut Maker, lib: &mut HashMap<String, usize>) {
    let mut cur: Option<usize> = None;
    let mut illum: Vec<(usize, Option<f64>)> = vec![];
    lines(d, |l| {
        let Some((key, rest)) = l.iter().position(|c| c.is_ascii_whitespace()).map(|i| (l[..i].to_ascii_lowercase(), &l[i + 1..])) else { return };
        if key == b"newmtl" {
            let n = str(rest);
            let i = k.mat(Material { name: n.clone(), class: "MTL".into(), ..Default::default() });
            lib.insert(n, i);
            cur = Some(i);
            illum.push((i, None));
            return;
        }
        let Some(c) = cur else { return };
        let v: Vec<f64> = words(rest).filter_map(number).collect();
        let one = v.first().copied();
        let rgb = one.map(|a| [a, v.get(1).copied().unwrap_or(a), v.get(2).copied().unwrap_or(a)]);
        let tex = if key.starts_with(b"map_") || key.starts_with(b"bump") || key == b"norm" { map(k, rest) } else { None };
        let m = &mut k.s.materials[c];
        match &key[..] {
            b"kd" => if let Some(c) = rgb { m.color = c; m.plain = c },
            b"ke" => if let Some(c) = rgb { m.emissive = c },
            b"d" => if let Some(v) = one { m.opacity = v.clamp(0., 1.) },
            b"tr" => if let Some(v) = one { m.opacity = (1. - v).clamp(0., 1.) },
            b"ns" => if let Some(v) = one { illum.last_mut().unwrap().1.get_or_insert((2. / (v.max(0.) + 2.)).powf(0.25)); },
            b"pr" => if let Some(v) = one { m.roughness = v.clamp(0., 1.); illum.last_mut().unwrap().1 = Some(m.roughness) },
            b"pm" => if let Some(v) = one { m.metallic = v.clamp(0., 1.) },
            b"map_kd" => m.base = tex,
            b"map_ke" => m.glow = tex,
            b"map_d" => m.alpha = tex,
            b"map_pr" => m.rough = tex,
            b"map_pm" => m.metal = tex,
            b"norm" | b"map_kn" => m.normal = tex,
            b"map_bump" | b"bump" => if let Some(t) = tex { if normal_map(&k.s.textures[t.tex]) { m.normal = Some(t) } else { m.bump = Some(t) } },
            _ => {}
        }
    });
    for (i, r) in illum {
        let m = &mut k.s.materials[i];
        if let Some(r) = r { m.roughness = r.clamp(0.05, 1.) }
        // With a map, Kd is ignored by almost every program and often left at black.
        if m.base.is_some() { m.color = [1.; 3] }
        if m.glow.is_some() && m.emissive == [0.; 3] { m.emissive = [1.; 3] }
        if let (Some(a), Some(b)) = (&mut m.alpha, &m.base) { if a.tex == b.tex { a.pick = 4 } }
    }
}

/// Exporters put normal maps in the bump slot: only the name tells them apart.
pub(crate) fn normal_map(p: &str) -> bool {
    let b = crate::export::base_name(p).to_lowercase();
    let s = b.rsplit_once('.').map_or(b.as_str(), |x| x.0);
    b.contains("normal") || b.contains("nrm") || b.contains("_norm") || s.ends_with("_n") || s.ends_with("-n") || s.ends_with("_nm")
}
