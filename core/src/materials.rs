// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-FileCopyrightText: 2023-2026 Sebastian Schrand
// SPDX-FileCopyrightText: 2017-2022 Jens M. Plonka
// SPDX-FileCopyrightText: 2005-2018 Philippe Lagadec
// SPDX-FileCopyrightText: 2026 BlenderMax contributors
// SPDX-FileCopyrightText: 2026 FengLvv/io_scene_max contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Materials converted to a metallic–roughness description.
use crate::math::*;
use crate::ole::*;
use crate::params::*;
use crate::scene::*;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct TexRef {
    pub tex: usize,
    pub offset: [f64; 2],
    pub tiling: [f64; 2],
    pub angle: f64,
    pub mirror: [bool; 2],
    pub wrap: [bool; 2],
    pub channel: i32,
    pub tint: Option<[f64; 3]>,
    pub amount: f64,
    /// Which part of the image to read: 0 brightness, 1–3 red, green or blue (times the material's own factor), 4 only its alpha channel.
    pub pick: u8,
}
impl TexRef {
    pub fn new(tex: usize) -> TexRef { TexRef { tex, offset: [0.; 2], tiling: [1.; 2], angle: 0., mirror: [false; 2], wrap: [true; 2], channel: 1, tint: None, amount: 1., pick: 0 } }
    /// Placement given as `uv * scale + shift`.
    pub fn placed(mut self, scale: [f64; 2], shift: [f64; 2]) -> TexRef {
        for k in 0..2 { if scale[k].abs() > 1e-9 && scale[k].is_finite() && shift[k].is_finite() && (scale[k] != 1. || shift[k] != 0.) { self.tiling[k] = scale[k]; self.offset[k] = (0.5 - shift[k]) / scale[k] - 0.5; } }
        self
    }
}

#[derive(Clone, Debug)]
pub struct Material {
    pub name: String,
    pub class: String,
    pub color: [f64; 3],
    /// Diffuse colour under the map, shown when the image file is missing.
    pub plain: [f64; 3],
    pub opacity: f64,
    pub metallic: f64,
    pub roughness: f64,
    pub emissive: [f64; 3],
    pub two_sided: bool,
    pub base: Option<TexRef>,
    pub normal: Option<TexRef>,
    pub bump: Option<TexRef>,
    pub alpha: Option<TexRef>,
    pub rough: Option<TexRef>,
    pub metal: Option<TexRef>,
    pub glow: Option<TexRef>,
    /// `false` when the class is unknown and only its colours were guessed.
    pub known: bool,
}

impl Default for Material {
    fn default() -> Self {
        Material { name: String::new(), class: String::new(), color: [0.6; 3], plain: [0.6; 3], opacity: 1., metallic: 0., roughness: 0.6, emissive: [0.; 3], two_sided: false,
            base: None, normal: None, bump: None, alpha: None, rough: None, metal: None, glow: None, known: true }
    }
}

/// How the face material IDs of an object map to materials.
#[derive(Clone, Debug)]
pub enum Slots { One(usize), Multi(HashMap<u16, usize>, usize) }

#[derive(Default)]
pub struct Library { pub mats: Vec<Material>, pub textures: Vec<String>, seen: HashMap<usize, Slots> }

#[derive(Clone)]
enum Tex { Map(TexRef, bool), Flat([f64; 3]) }

fn is_image(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    ["jpg", "jpeg", "png", "tga", "bmp", "tif", "tiff", "psd", "dds", "exr", "hdr", "gif", "webp", "rgb", "iff", "tx"].iter().any(|e| l.ends_with(&format!(".{e}")))
}
fn lum(c: [f64; 3]) -> f64 { c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722 }

pub struct Reader<'g, 'a> { pub g: &'g Graph<'a>, pub lib: Library }

impl<'g, 'a> Reader<'g, 'a> {
    fn path(&self, i: usize, d: usize) -> Option<String> {
        fn scan(g: &Graph, c: &crate::chunk::Chunk, d: usize) -> Option<String> {
            for k in c.kids() {
                if k.id == 0x1230 { let t = k.text(); if !t.is_empty() { return Some(t) } }
                if k.id == 0x1260 {
                    let e = k.kids().next().map(|e| e.data).unwrap_or(k.data);
                    if let Some(p) = e.get(..16).and_then(|b| g.raw.assets.get(b)) { return Some(p.clone()) }
                }
                if k.container && d < 5 { if let Some(p) = scan(g, &k, d + 1) { return Some(p) } }
            }
            None
        }
        if let Some(p) = scan(self.g, &self.g.objs[i], 0) { return Some(p) }
        if self.g.id(i) == 0x82 {
            let p = self.g.params(i);
            if let Some(s) = p.map.values().find_map(|v| match v { Val::S(s) if is_image(s) => Some(s.clone()), _ => None }) { return Some(s) }
        }
        if d == 0 { return None }
        self.g.refs(i).into_iter().flatten().filter(|r| !matches!(self.g.sup(*r), 1 | 0xC00)).find_map(|r| self.path(r, d - 1))
    }

    fn texture(&mut self, p: String) -> usize {
        if let Some(i) = self.lib.textures.iter().position(|t| t.eq_ignore_ascii_case(&p)) { return i }
        self.lib.textures.push(p);
        self.lib.textures.len() - 1
    }

    fn tex(&mut self, i: Option<usize>, d: usize) -> Option<Tex> {
        let i = i?;
        if d > 8 || self.g.sup(i) != 0xC10 { return None }
        let refs = self.g.refs(i);
        let at = |k: usize| refs.get(k).copied().flatten();
        let name = self.g.class_name(i);
        match self.g.id(i) {
            0x240 => {
                let p = self.path(i, 3)?;
                let mut t = TexRef::new(self.texture(p));
                if let Some(u) = at(0).filter(|u| self.g.sup(*u) == 0xC20) { self.placement(u, &mut t) }
                return Some(Tex::Map(t, false));
            }
            0x224 => {
                let p = self.g.block(i).unwrap_or_default();
                let k = [0u16, 1, 2].map(|c| p.c(c).map_or(1., |v| v[c as usize]));
                return match self.tex(at(1), d + 1)? {
                    Tex::Map(mut t, n) => { let o = t.tint.unwrap_or([1.; 3]); t.tint = Some([0, 1, 2].map(|c| o[c] * k[c])); Some(Tex::Map(t, n)) }
                    Tex::Flat(c) => Some(Tex::Flat([0, 1, 2].map(|x| c[x] * k[x]))),
                };
            }
            _ => {}
        }
        // Wrappers such as Normal Bump, V-Ray/Corona normal maps, Color Correction, Mix, Composite…
        let normal = name.to_ascii_lowercase().contains("normal");
        let mut blocks: Vec<usize> = refs.iter().flatten().copied().filter(|r| self.g.id(*r) == 0x82).collect();
        blocks.dedup();
        let inner: Vec<usize> = refs.iter().flatten().copied().chain(blocks.iter().flat_map(|b| self.g.refs(*b)).flatten()).filter(|r| self.g.sup(*r) == 0xC10 && *r != i).collect();
        for r in inner { if let Some(Tex::Map(mut t, n)) = self.tex(Some(r), d + 1) {
            if normal { if let Some(p) = self.g.block(i) { t.amount = p.f(0).filter(|v| *v > 0. && *v < 10.).unwrap_or(1.) } }
            return Some(Tex::Map(t, n || normal));
        } }
        for b in &blocks { if let Some(p) = self.path(*b, 1).filter(|p| is_image(p)) {
            let t = TexRef::new(self.texture(p));
            return Some(Tex::Map(t, normal));
        } }
        // Procedurals become the average of their colours.
        let mut c: Vec<(u16, [f64; 3])> = blocks.iter().flat_map(|b| self.g.params(*b).map.into_iter().filter_map(|(k, v)| match v { Val::C(c) => Some((k, c)), _ => None }).collect::<Vec<_>>()).collect();
        c.sort_by_key(|c| c.0);
        if c.is_empty() { return None }
        // A Falloff shows its first colour on surfaces facing the viewer.
        let n = if name.contains("Falloff") || self.g.id(i) == 0x6EC3730C { 1 } else { c.len().min(3) };
        let s = c.iter().take(n).fold([0.; 3], |a, b| add(a, b.1));
        Some(Tex::Flat(mul(s, 1. / n as f64)))
    }

    fn placement(&self, u: usize, t: &mut TexRef) {
        let o = &self.g.objs[u];
        let int = |id| o.first(id).and_then(|c| c.u32());
        let p = self.g.block(u).unwrap_or_default();
        let old = !p.map.is_empty() && p.map.keys().all(|k| *k <= 10);
        let ch = int(0x900B).or_else(|| int(0x9004).map(|c| if old { c + 1 } else { c })).unwrap_or(1);
        if (1..100).contains(&ch) { t.channel = ch as i32 }
        if int(0x9005).unwrap_or(0) != 0 { return }
        let f = |i, d: f64| p.f(i).unwrap_or(d);
        t.offset = [f(0, 0.), f(1, 0.)];
        t.tiling = [f(2, 1.), f(3, 1.)];
        t.angle = if old { f(4, 0.) } else { f(6, 0.) };
        let fl = int(0x9002).unwrap_or(3);
        t.wrap = [fl & 1 != 0 || fl & 4 != 0, fl & 2 != 0 || fl & 8 != 0];
        t.mirror = [fl & 4 != 0, fl & 8 != 0];
        for k in 0..2 { if t.mirror[k] { t.tiling[k] *= 2. } }
    }

    fn name(&self, i: usize) -> String {
        let o = &self.g.objs[i];
        o.first(0x4001).or_else(|| o.path(&[0x4000, 0x4001])).or_else(|| o.path(&[0x0100, 0x4001])).or_else(|| o.path(&[0x1000, 0x4001])).or_else(|| o.kids().filter(|k| k.container).find_map(|k| k.first(0x4001)))
            .map(|c| c.text()).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("Material {i}"))
    }

    fn diffuse(&mut self, m: &mut Material, i: Option<usize>, mix: f64) {
        m.plain = m.color;
        match self.tex(i, 0) {
            Some(Tex::Map(t, _)) => { m.base = Some(t); if mix >= 0.999 { m.color = [1.; 3] } }
            Some(Tex::Flat(c)) => m.color = [0, 1, 2].map(|k| m.color[k] * (1. - mix) + c[k] * mix),
            None => {}
        }
    }
    fn map(&mut self, i: Option<usize>) -> Option<TexRef> { match self.tex(i, 0) { Some(Tex::Map(t, _)) => Some(t), _ => None } }
    fn bump(&mut self, m: &mut Material, i: Option<usize>, amount: f64) {
        if let Some(Tex::Map(mut t, n)) = self.tex(i, 0) { t.amount *= amount; if n { m.normal = Some(t) } else { m.bump = Some(t) } }
    }

    /// Resolve a material to one slot or a table of face IDs.
    pub fn slots(&mut self, i: usize, d: usize) -> Slots {
        if let Some(s) = self.lib.seen.get(&i) { return s.clone() }
        let s = self.slots_new(i, d);
        self.lib.seen.insert(i, s.clone());
        s
    }
    fn slots_new(&mut self, i: usize, d: usize) -> Slots {
        let id = self.g.id(i);
        let refs = self.g.refs(i);
        let subs = |g: &Graph| -> Vec<usize> { refs.iter().flatten().copied().filter(|r| g.sup(*r) == 0xC00).collect() };
        if id == 0x200 && d < 6 {
            let pb = refs.first().copied().flatten().filter(|r| self.g.id(*r) == 0x82);
            let list = if pb.is_some() || refs.first() == Some(&None) { &refs[1..] } else { &refs[..] };
            let n = self.g.objs[i].first(0x4002).and_then(|c| c.u32()).map(|n| n as usize).unwrap_or(list.len()).min(list.len());
            let ids = pb.and_then(|p| self.sub_ids(p, n)).unwrap_or_else(|| (0..n as u16).collect());
            let dense = ids.iter().enumerate().all(|(a, b)| a == *b as usize);
            let mut map = HashMap::new();
            for (k, r) in list.iter().take(n).enumerate() {
                if let Some(r) = r {
                    let v = match self.slots(*r, d + 1) { Slots::One(m) => m, Slots::Multi(t, _) => match t.get(&ids[k]).or_else(|| t.values().min()) { Some(m) => *m, None => continue } };
                    map.entry(ids[k]).or_insert(v);
                }
            }
            if map.is_empty() { return Slots::One(self.add(Material { name: self.name(i), class: self.g.class_name(i), ..Default::default() })) }
            return Slots::Multi(map, if dense { n } else { 0 });
        }
        let mut m = Material { name: self.name(i), class: self.g.class_name(i), ..Default::default() };
        if !self.read(i, id, &refs, &mut m) {
            // Blends, wrappers and scripted materials show their first sub-material.
            if d < 6 {
                let mut s = subs(self.g);
                for b in refs.iter().flatten().filter(|r| self.g.id(**r) == 0x82) { s.extend(self.g.refs(*b).into_iter().flatten().filter(|r| self.g.sup(*r) == 0xC00)) }
                if let Some(s) = s.into_iter().find(|s| *s != i) { return self.slots(s, d + 1) }
            }
            m.known = false;
            self.guess(i, &refs, &mut m);
        }
        Slots::One(self.add(m))
    }
    fn add(&mut self, m: Material) -> usize { self.lib.mats.push(m); self.lib.mats.len() - 1 }

    fn sub_ids(&self, p: usize, n: usize) -> Option<Vec<u16>> {
        for c in self.g.objs[p].kids() {
            let h = match c.id { 0xA => 11, 0xE | 0x100E => 15, _ => continue };
            if u16le(c.data, 2) != Some(0x801) || u32le(c.data, h) != Some(n as u32) { continue }
            let v: Vec<u16> = (0..n).filter_map(|k| i32le(c.data, h + 4 + k * 5 + 1)).filter(|v| *v > 0 && *v < 65536).map(|v| (v - 1) as u16).collect();
            if v.len() == n { return Some(v) }
        }
        None
    }

    fn read(&mut self, i: usize, id: u64, refs: &[Option<usize>], m: &mut Material) -> bool {
        let at = |k: usize| refs.get(k).copied().flatten();
        match id {
            0x2 | 0x6 => self.standard(refs, m),
            0xDEADC0013D6B1CEC => {
                let Some(b) = at(0) else { return false };
                let p = self.g.params(b);
                let r = self.g.refs(b);
                let r = |k: usize| r.get(k).copied().flatten();
                m.color = mul(p.c(2).unwrap_or([0.5; 3]), p.f(1).unwrap_or(1.));
                m.roughness = p.f(4).unwrap_or(0.5);
                if p.on(5, false) { m.roughness = 1. - m.roughness }
                m.metallic = p.f(6).unwrap_or(0.);
                let tr = p.f(0x1E).unwrap_or(0.);
                m.opacity = 1. - tr * 0.85;
                m.emissive = mul(p.c(0x33).unwrap_or([0.; 3]), p.f(0x32).unwrap_or(0.));
                self.diffuse(m, r(1), 1.);
                m.rough = self.map(r(4));
                m.metal = self.map(r(5));
                m.glow = self.map(r(17));
                if m.glow.is_some() { m.emissive = [1.; 3] }
                self.bump(m, r(21), p.f(0x8C).unwrap_or(0.3) / 0.3);
                m.alpha = self.map(r(24));
                true
            }
            0x7034695C37BF3F2F => {
                let mut p = Params::default();
                for b in refs.iter().flatten().filter(|r| self.g.id(**r) == 0x82).collect::<Vec<_>>() { for (k, v) in self.g.params(*b).map { p.map.entry(k).or_insert(v); } }
                m.color = p.c(1).unwrap_or([0.5; 3]);
                let refl = p.c(2).unwrap_or([0.; 3]);
                let gloss = p.f(3).unwrap_or(1.).clamp(0., 1.);
                self.spec(m, refl, gloss, p.on(0x0B, true));
                m.opacity = 1. - lum(p.c(5).unwrap_or([0.; 3])) * 0.85;
                m.emissive = p.c(0x33).unwrap_or([0.; 3]);
                self.diffuse(m, at(7), 1.);
                self.bump(m, at(10), 1.);
                m.alpha = self.map(at(19));
                true
            }
            0x448931DD70BE6506 | 0x44CFDE95BEC41C73 | 0xCA41F54622C05DD6 | 0x871517206912AB89 => {
                let Some(b) = at(0) else { return false };
                let k: Vec<_> = self.g.objs[b].kids().collect();
                let col = |n: usize| k.get(n).and_then(|c| { let d = c.data; let o = d.len().checked_sub(12)?; Some([0, 4, 8].map(|x| f32le(d, o + x).unwrap() as f64)) }).filter(|c| c.iter().all(|v| (0. ..=100.).contains(v)));
                let val = |n: usize| k.get(n).and_then(|c| f32le(c.data, c.data.len().checked_sub(4)?)).map(|v| v as f64).filter(|v| (0. ..=10.).contains(v));
                let r = self.g.refs(b);
                let r = |k: usize| r.get(k).copied().flatten();
                if id == 0x871517206912AB89 {
                    m.color = col(0x52).unwrap_or([0.5; 3]);
                    m.roughness = val(0x0F).unwrap_or(0.5).min(1.);
                    m.metallic = val(0x56).unwrap_or(0.).min(1.);
                    self.diffuse(m, r(0), 1.);
                    self.bump(m, r(20), 1.);
                } else {
                    m.color = col(3).unwrap_or([0.5; 3]);
                    if id == 0x448931DD70BE6506 {
                        let lv = val(0x0E).unwrap_or(0.).min(1.);
                        self.spec(m, mul(col(5).unwrap_or([0.; 3]), lv), val(0x0D).unwrap_or(1.).min(1.), true);
                        m.opacity = 1. - val(0x0B).unwrap_or(0.).min(1.) * 0.85;
                    }
                    self.diffuse(m, r(0), 1.);
                    self.bump(m, r(6), 1.);
                    if id == 0x448931DD70BE6506 { m.alpha = self.map(r(5)) }
                }
                true
            }
            0x62F74B4C7E73161F => {
                let Some(s) = at(1) else { return false };
                let mut any = false;
                let mut base_w = 1.;
                for q in self.g.refs(s).into_iter().flatten() {
                    let o = &self.g.objs[q];
                    let Some(n) = o.first(1).map(|c| c.text()) else { continue };
                    let v = o.first(3).map(|c| c.data.to_vec()).unwrap_or_default();
                    let f = v.len().checked_sub(4).and_then(|o| f32le(&v, o)).unwrap_or(0.) as f64;
                    let c = v.len().checked_sub(12).map(|o| [0, 4, 8].map(|x| f32le(&v, o + x).unwrap() as f64)).unwrap_or([0.; 3]);
                    any = true;
                    let ok = f.is_finite() && (0. ..=100.).contains(&f);
                    match n.as_str() {
                        "base" if ok => base_w = f,
                        "base_color" => m.color = c,
                        "metalness" if ok => m.metallic = f.min(1.),
                        "specular_roughness" if ok => m.roughness = f.min(1.),
                        "transmission" if ok => m.opacity = 1. - f.min(1.) * 0.85,
                        "emission" if ok && f == 0. => m.emissive = [0.; 3],
                        _ => if let Some(slot) = n.strip_suffix(".shader") {
                            let t = self.g.refs(q).into_iter().flatten().find_map(|r| self.deep(r));
                            match slot { "base_color" => if let Some(t) = t { m.plain = m.color; m.base = Some(t); m.color = [1.; 3] }, "normal" => m.normal = t, "opacity" => m.alpha = t, "specular_roughness" => m.rough = t, "metalness" => m.metal = t, "emission_color" => m.glow = t, _ => {} }
                        }
                    }
                }
                if m.base.is_none() { m.color = mul(m.color, base_w) }
                any
            }
            0x329B106E27190FF4 => {
                let Some(b) = at(0) else { return false };
                let p = self.g.params(b);
                let Some(c) = p.c(3).or_else(|| p.c(1)) else { return false };
                m.color = c;
                m.emissive = p.c(7).unwrap_or([0.; 3]);
                self.guess_map(i, refs, m);
                true
            }
            0x4A16365470B05735 => {
                // mental ray Arch & Design
                let Some(b) = refs.iter().flatten().find(|r| self.g.id(**r) == 0x82) else { return false };
                let p = self.g.params(*b);
                let cs = |k| p.c(k);
                m.color = cs(1).or_else(|| cs(0x1A)).unwrap_or([0.5; 3]);
                m.roughness = 1. - p.f(5).unwrap_or(0.4).clamp(0., 1.);
                self.guess_map(i, refs, m);
                true
            }
            0x691E303713D11BBE => {
                // Architectural: the first colour of the block is the diffuse one.
                self.guess(i, refs, m);
                true
            }
            _ => false,
        }
    }

    fn deep(&mut self, i: usize) -> Option<TexRef> {
        if let Some(t) = self.map(Some(i)) { return Some(t) }
        let p = self.path(i, 5).filter(|p| is_image(p))?;
        Some(TexRef::new(self.texture(p)))
    }

    /// Specular/gloss parameters to metallic–roughness.
    fn spec(&self, m: &mut Material, refl: [f64; 3], gloss: f64, fresnel: bool) {
        let s = lum(refl);
        m.roughness = if s < 0.01 { 0.7 } else { (1. - gloss).sqrt().clamp(0.03, 1.) };
        if !fresnel && s > 0.05 {
            // Without Fresnel the surface mirrors at every angle, like a metal.
            m.metallic = s.clamp(0., 1.);
            m.color = [0, 1, 2].map(|k| m.color[k] * (1. - s) + refl[k] * s);
        }
    }

    fn standard(&mut self, refs: &[Option<usize>], m: &mut Material) -> bool {
        let g = self.g;
        let maps = refs.iter().flatten().copied().find(|r| g.id(*r) == 0x1200 && g.sup(*r) == 0x1080);
        let shader = refs.iter().flatten().copied().find(|r| g.sup(*r) == 0x10B0);
        let (mut level, mut gloss) = (0., 0.1);
        if let Some(s) = shader {
            let Some(p) = g.block(s) else { return false };
            m.color = p.c(1).unwrap_or([0.6; 3]);
            if g.id(s) == 0x38 || g.id(s) == 0x37 || g.id(s) == 0x36 {
                level = p.f(9).unwrap_or(0.); gloss = p.f(10).unwrap_or(0.1);
                m.emissive = if p.on(5, false) { p.c(8).unwrap_or([0.; 3]) } else { mul(m.color, p.f(7).unwrap_or(0.)) };
            }
            if g.id(s) == 0x36 { m.metallic = 0.8 }
            let blocks: Vec<Params> = refs.iter().flatten().filter(|r| g.id(**r) == 0x82).map(|r| g.params(*r)).collect();
            if let Some(b) = blocks.iter().find(|b| matches!(b.map.get(&2), Some(Val::I(_))) && b.c(2).is_none() && b.map.len() <= 8) { m.two_sided = b.on(2, false) }
            if let Some(b) = blocks.iter().find(|b| b.c(2).is_some() && b.f(1).is_some()) { m.opacity = b.f(1).unwrap().clamp(0., 1.) }
        } else {
            let Some(b) = refs.first().copied().flatten() else { return false };
            let p = g.params(b);
            m.color = p.c(1).unwrap_or([0.6; 3]);
            gloss = p.f(3).unwrap_or(0.1); level = p.f(4).unwrap_or(0.);
            m.emissive = mul(m.color, p.f(5).unwrap_or(0.).clamp(0., 1.));
            m.opacity = p.f(6).unwrap_or(1.).clamp(0., 1.);
        }
        m.roughness = if level > 0.01 { (1. - gloss.clamp(0., 1.) * 0.85 - level.min(1.) * 0.1).clamp(0.08, 1.) } else { 0.85 };
        if let Some(t) = maps {
            let o = &g.objs[t];
            let mask = o.first(0x5003).and_then(|c| c.u32()).unwrap_or(u32::MAX);
            let r = g.refs(t);
            let slot = |k: usize| if mask >> k & 1 == 1 { r.get(2 * k + 1).copied().flatten() } else { None };
            let amt = |k: usize| o.first(0x5100 + k as u16).and_then(|c| f32le(c.data, 0)).map_or(1., |v| v as f64);
            self.diffuse(m, slot(1), amt(1).clamp(0., 1.));
            if m.base.is_none() { self.diffuse(m, slot(0), 0.) }
            m.glow = self.map(slot(5));
            if m.glow.is_some() { m.emissive = [1.; 3] } else if m.base.is_some() && lum(m.emissive) > 0.01 { m.glow = m.base.clone(); let v = m.emissive.iter().fold(0f64, |a, b| a.max(*b)); m.emissive = [v.min(1.); 3] }
            m.alpha = self.map(slot(6));
            self.bump(m, slot(8), amt(8));
        }
        true
    }

    fn guess(&mut self, i: usize, refs: &[Option<usize>], m: &mut Material) {
        let mut best: Option<(u16, [f64; 3])> = None;
        for b in refs.iter().flatten().filter(|r| matches!(self.g.id(**r), 0x82 | 0x8)) {
            for (k, v) in self.g.params(*b).map { if let Val::C(c) = v { if c.iter().all(|x| (0. ..=1.001).contains(x)) && best.map_or(true, |b| k < b.0) { best = Some((k, c)) } } }
            if best.is_some() { break }
        }
        if let Some(b) = best { m.color = b.1 }
        self.guess_map(i, refs, m);
    }
    fn guess_map(&mut self, i: usize, refs: &[Option<usize>], m: &mut Material) {
        let mut l: Vec<usize> = refs.iter().flatten().copied().collect();
        for b in l.clone() { if matches!(self.g.id(b), 0x82 | 0x1200) { l.extend(self.g.refs(b).into_iter().flatten()) } }
        for r in l { if r != i { if let Some(Tex::Map(t, n)) = self.tex(Some(r), 0) { if !n { m.plain = m.color; m.base = Some(t); m.color = [1.; 3]; return } } } }
    }
}
