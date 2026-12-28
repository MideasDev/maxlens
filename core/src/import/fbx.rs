// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! FBX 6 and 7, binary and text.
use super::obj::normal_map;
use super::*;
use std::borrow::Cow;

// ---------------------------------------------------------------- tree

#[derive(Clone)]
enum V<'a> {
    I(i64), F(f64), S(Cow<'a, [u8]>),
    /// Array still encoded: element type, compressed?, count, bytes.
    A(u8, bool, usize, &'a [u8]),
    N(Vec<f64>),
}
impl V<'_> {
    fn num(&self) -> Option<f64> { match self { V::I(i) => Some(*i as f64), V::F(f) => Some(*f), _ => None } }
    fn bytes(&self) -> Option<&[u8]> { match self { V::S(s) => Some(s), _ => None } }
}
struct E<'a> { name: Cow<'a, str>, p: Vec<V<'a>>, k: Vec<E<'a>> }

impl E<'_> {
    fn kid(&self, n: &str) -> Option<&E<'_>> { self.k.iter().find(|k| k.name == n) }
    fn kids<'b>(&'b self, n: &'b str) -> impl Iterator<Item = &'b E<'b>> + 'b { self.k.iter().filter(move |k| k.name == n) }
    fn str(&self, i: usize) -> String { self.p.get(i).and_then(|p| p.bytes()).map(crate::scene::ansi).unwrap_or_default() }
    fn text(&self, n: &str) -> String { self.kid(n).map(|k| k.str(0)).unwrap_or_default() }
    fn nums(&self) -> Vec<f64> {
        match self.p.first() {
            Some(V::N(v)) => v.clone(),
            Some(V::A(t, z, n, d)) => decode(*t, *z, *n, d),
            _ => self.p.iter().filter_map(|p| p.num()).collect(),
        }
    }
    fn list(&self, n: &str) -> Vec<f64> { self.kid(n).map(|k| k.nums()).unwrap_or_default() }
    fn ints(&self, n: &str) -> Vec<i64> { self.list(n).into_iter().map(|v| v as i64).collect() }
    fn trios(&self, n: &str) -> Vec<V3> { self.list(n).chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect() }
}

/// The high bit of the type marks big-endian numbers.
fn decode(t: u8, z: bool, n: usize, d: &[u8]) -> Vec<f64> {
    let (big, t) = (t & 128 != 0, t & 127);
    let s = match t { b'd' | b'l' => 8, b'f' | b'i' => 4, _ => 1 };
    let mut b = vec![];
    // Never trust the announced size: a small block could claim gigabytes.
    let raw: &[u8] = if z { let _ = std::io::Read::read_to_end(&mut std::io::Read::take(flate2::read::ZlibDecoder::new(d), (n as u64 * s as u64).min(1 << 31)), &mut b); &b } else { d };
    raw.chunks_exact(s).take(n).map(|c| {
        let mut turned = [0u8; 8];
        let c = if big { turned[..s].copy_from_slice(c); turned[..s].reverse(); &turned[..s] } else { c };
        let v = match t { b'd' => f64::from_le_bytes(c.try_into().unwrap()), b'l' => i64::from_le_bytes(c.try_into().unwrap()) as f64, b'f' => f32::from_le_bytes(c.try_into().unwrap()) as f64, b'i' => i32::from_le_bytes(c.try_into().unwrap()) as f64, _ => c[0] as f64 };
        if v.is_finite() { v } else { 0. }
    }).collect()
}

struct Bin<'a> { d: &'a [u8], wide: bool, big: bool }
impl<'a> Bin<'a> {
    /// `N` bytes in little-endian order.
    fn le<const N: usize>(&self, b: &[u8]) -> Option<[u8; N]> { let mut a: [u8; N] = b.try_into().ok()?; if self.big { a.reverse() } Some(a) }
    fn int(&self, o: usize) -> Option<usize> { if self.wide { usize::try_from(u64::from_le_bytes(self.le(self.d.get(o..o + 8)?)?)).ok() } else { Some(u32::from_le_bytes(self.le(self.d.get(o..o + 4)?)?) as usize) } }
    /// One record, and where the next one starts. `None` at the terminator or on damage.
    fn node(&self, o: usize, depth: usize) -> Option<(E<'a>, usize)> {
        let w = if self.wide { 8 } else { 4 };
        let (end, count, len) = (self.int(o)?, self.int(o + w)?, self.int(o + 2 * w)?);
        if end <= o || end > self.d.len() || depth > 40 { return None }
        let nl = *self.d.get(o + 3 * w)? as usize;
        let mut q = o + 3 * w + 1;
        let name = String::from_utf8_lossy(self.d.get(q..q + nl)?);
        q += nl;
        let stop = q.checked_add(len).filter(|s| *s <= end)?;
        let mut p = vec![];
        for _ in 0..count {
            if q >= stop { break }
            let t = self.d[q];
            q += 1;
            let mut take = |n: usize| { let r = self.d.get(q..q.checked_add(n)?).filter(|_| q + n <= stop); q += n; r };
            p.push(match t {
                b'Y' => V::I(i16::from_le_bytes(self.le(take(2)?)?) as i64),
                b'C' | b'B' => V::I((take(1)?[0] & 1) as i64),
                b'I' => V::I(i32::from_le_bytes(self.le(take(4)?)?) as i64),
                b'L' => V::I(i64::from_le_bytes(self.le(take(8)?)?)),
                b'F' => V::F(f32::from_le_bytes(self.le(take(4)?)?) as f64),
                b'D' => V::F(f64::from_le_bytes(self.le(take(8)?)?)),
                b'S' | b'R' => { let n = u32::from_le_bytes(self.le(take(4)?)?) as usize; V::S(Cow::Borrowed(take(n)?)) }
                b'f' | b'd' | b'l' | b'i' | b'b' | b'c' => {
                    let h = take(12)?;
                    let g = |i: usize| u32::from_le_bytes(self.le(&h[i..i + 4]).unwrap()) as usize;
                    let size = match t { b'd' | b'l' => 8, b'f' | b'i' => 4, _ => 1 };
                    let n = if g(4) == 1 { g(8) } else { g(0).checked_mul(size)? };
                    V::A(if self.big { t | 128 } else { t }, g(4) == 1, g(0), take(n)?)
                }
                _ => return None,
            });
        }
        let mut k = vec![];
        q = stop;
        while q < end { match self.node(q, depth + 1) { Some((e, n)) => { k.push(e); q = n } None => break } }
        Some((E { name, p, k }, end))
    }
}

struct Txt<'a> { d: &'a [u8], o: usize }
impl<'a> Txt<'a> {
    fn c(&self) -> u8 { self.d.get(self.o).copied().unwrap_or(0) }
    fn ws(&mut self) { while self.o < self.d.len() { match self.c() { b';' => while self.o < self.d.len() && self.c() != b'\n' { self.o += 1 }, c if c.is_ascii_whitespace() => self.o += 1, _ => break } } }
    fn blank(&mut self) { while matches!(self.c(), b' ' | b'\t' | b'\r') { self.o += 1 } }
    fn word(&mut self) -> &'a [u8] { let s = self.o; while self.o < self.d.len() && !matches!(self.c(), b',' | b'{' | b'}' | b':' | b';') && !self.c().is_ascii_whitespace() { self.o += 1 } &self.d[s..self.o] }
    fn block(&mut self, depth: usize) -> Vec<E<'a>> {
        let mut out = vec![];
        loop {
            self.ws();
            if self.o >= self.d.len() { return out }
            if self.c() == b'}' { self.o += 1; return out }
            let name = self.word();
            self.blank();
            if name.is_empty() || self.c() != b':' { if self.c() != b'}' { self.o += 1 } continue }
            self.o += 1;
            let mut e = E { name: String::from_utf8_lossy(name), p: vec![], k: vec![] };
            loop {
                self.blank();
                match self.c() {
                    0 | b'\n' | b'}' => break,
                    b';' => { while self.o < self.d.len() && self.c() != b'\n' { self.o += 1 } break }
                    b',' => { self.o += 1; self.ws() }
                    b'{' => { self.o += 1; if depth > 40 { return out } e.k = self.block(depth + 1); break }
                    b'"' => {
                        let s = self.o + 1;
                        self.o = self.d[s..].iter().position(|c| *c == b'"').map_or(self.d.len(), |i| s + i + 1);
                        let b = &self.d[s..self.o.saturating_sub(1).max(s)];
                        e.p.push(V::S(if b.windows(6).any(|w| w == b"&quot;") { Cow::Owned(String::from_utf8_lossy(b).replace("&quot;", "\"").into_bytes()) } else { Cow::Borrowed(b) }));
                    }
                    b'*' => {
                        while self.o < self.d.len() && self.c() != b'{' { self.o += 1 }
                        while self.o < self.d.len() && !matches!(self.c(), b':' | b'}') { self.o += 1 }
                        if self.c() == b':' { self.o += 1 }
                        let s = self.o;
                        while self.o < self.d.len() && self.c() != b'}' { self.o += 1 }
                        e.p.push(V::N(self.d[s..self.o].split(|c| *c == b',' || c.is_ascii_whitespace()).filter(|w| !w.is_empty()).map(|w| number(w).unwrap_or(0.)).collect()));
                        self.o += 1;
                        break;
                    }
                    _ => {
                        let s = self.o;
                        let w = self.word();
                        if self.o == s { self.o += 1; continue }
                        e.p.push(match std::str::from_utf8(w).ok().and_then(|s| s.parse::<i64>().ok()) { Some(i) => V::I(i), None => match number(w) { Some(f) => V::F(f), None => V::S(Cow::Borrowed(w)) } });
                    }
                }
            }
            out.push(e);
        }
    }
}

// ---------------------------------------------------------------- objects

/// `Name\0\x01Class` in binary files, `Class::Name` in text ones.
fn label(b: &[u8]) -> String {
    if let Some(i) = b.windows(2).position(|w| w == [0, 1]) { return crate::scene::ansi(&b[..i]) }
    let s = crate::scene::ansi(b);
    s.split_once("::").map_or(s.clone(), |x| x.1.to_string())
}

struct Obj<'a> { e: &'a E<'a>, id: i64, name: String, sub: String }

/// Named values of an object: `P` in version 7, `Property` in version 6.
fn prop<'b>(e: &'b E<'b>, n: &str) -> Option<&'b [V<'b>]> {
    e.k.iter().find_map(|b| {
        let (rec, skip) = match b.name.as_ref() { "Properties70" => ("P", 4), "Properties60" => ("Property", 3), _ => return None };
        b.k.iter().find(|p| p.name == rec && p.p.first().and_then(|x| x.bytes()) == Some(n.as_bytes())).and_then(|p| p.p.get(skip..))
    })
}

struct Doc<'a> { objs: Vec<Obj<'a>>, at: HashMap<i64, usize>, base: HashMap<String, &'a E<'a>>, down: HashMap<i64, Vec<(i64, String)>>, up: HashMap<i64, Vec<(i64, String)>> }
impl<'a> Doc<'a> {
    fn get(&self, o: &Obj<'a>, n: &str) -> Option<&'a [V<'a>]> { prop(o.e, n).or_else(|| prop(self.base.get(o.e.name.as_ref())?, n)) }
    fn num(&self, o: &Obj<'a>, n: &str) -> Option<f64> { self.get(o, n)?.first()?.num() }
    fn vec(&self, o: &Obj<'a>, n: &str) -> Option<V3> { let v = self.get(o, n)?; Some([v.first()?.num()?, v.get(1)?.num()?, v.get(2)?.num()?]) }
    /// Objects connected below `id`, with the property they feed.
    fn below(&self, id: i64) -> impl Iterator<Item = (&Obj<'a>, &str)> { self.down.get(&id).into_iter().flatten().filter_map(|(c, p)| Some((&self.objs[*self.at.get(c)?], p.as_str()))) }
}

fn turn(e: V3, order: usize) -> Mat {
    let r = [0, 1, 2].map(|a| Mat::rot(a, e[a].to_radians()));
    // Listed first = applied first.
    let [a, b, c] = [[0, 1, 2], [0, 2, 1], [1, 2, 0], [1, 0, 2], [2, 0, 1], [2, 1, 0]][order.min(5)];
    r[c].mul(&r[b]).mul(&r[a])
}

fn local(d: &Doc, o: &Obj) -> Mat {
    let v = |n: &str| d.vec(o, n).unwrap_or([0.; 3]);
    let s = d.vec(o, "Lcl Scaling").unwrap_or([1.; 3]);
    let order = d.num(o, "RotationOrder").unwrap_or(0.) as usize;
    let (rp, sp) = (v("RotationPivot"), v("ScalingPivot"));
    let t = |v: V3| Mat::translate(v);
    let neg = |v: V3| mul(v, -1.);
    let post = turn(v("PostRotation"), 0).inv().unwrap_or(Mat::ID);
    [t(v("RotationOffset")), t(rp), turn(v("PreRotation"), 0), turn(v("Lcl Rotation"), order), post, t(neg(rp)), t(v("ScalingOffset")), t(sp), Mat::scale(s), t(neg(sp))].iter().fold(t(v("Lcl Translation")), |m, x| m.mul(x))
}

/// Values of a layer element, one per polygon corner.
fn corners(l: &E, data: &str, index: &str, width: usize, m: &PMesh, ctrl: &[u32]) -> Option<MapCh> {
    let v = l.list(data);
    let tv: Vec<[f32; 3]> = v.chunks_exact(width).map(|c| [c[0] as f32, c[1] as f32, if width > 2 { c[2] as f32 } else { 0. }]).collect();
    if tv.is_empty() { return None }
    let ix = if l.text("ReferenceInformationType").starts_with("Index") { l.ints(index) } else { vec![] };
    let n = m.loops.len();
    let mut key: Vec<i64> = Vec::with_capacity(n);
    match l.text("MappingInformationType").as_str() {
        "ByPolygonVertex" => key.extend(0..n as i64),
        "ByVertex" | "ByVertice" => key.extend(ctrl.iter().map(|i| *i as i64)),
        "ByPolygon" => for f in 0..m.nf() { key.extend(m.range(f).map(|_| f as i64)) },
        "AllSame" => key.resize(n, 0),
        _ => return None,
    }
    let top = tv.len() as i64;
    let loops = key.into_iter().map(|k| { let k = if ix.is_empty() { k } else { ix.get(k as usize).copied().unwrap_or(0) }; if k >= 0 && k < top { k as u32 } else { 0 } }).collect();
    Some(MapCh { tv, loops })
}

fn geometry(e: &E) -> Option<PMesh> {
    let mut m = PMesh { v: e.trios("Vertices"), ..Default::default() };
    if m.v.is_empty() { return None }
    let ix = e.ints("PolygonVertexIndex");
    let mut f: Vec<u32> = vec![];
    for i in ix {
        let last = i < 0;
        f.push(if last { !i } else { i }.clamp(0, u32::MAX as i64) as u32);
        if last { m.push(&f, 0, 0); f.clear() }
    }
    let ctrl = m.loops.clone();
    // Smoothing: by polygon it holds 3ds Max style groups (or 0/1); by edge the hard edges are only needed when normals are missing.
    let sm = e.kid("LayerElementSmoothing");
    match sm.map(|s| (s.text("MappingInformationType"), s.ints("Smoothing"))) {
        Some((t, v)) if t == "ByPolygon" && v.len() == m.nf() => m.smg = v.iter().map(|v| *v as u32).collect(),
        _ => m.smg.iter_mut().for_each(|s| *s = 1),
    }
    if let Some(l) = e.kid("LayerElementNormal") { if let Some(c) = corners(l, "Normals", "NormalsIndex", 3, &m, &ctrl) { m.normals = Some(c.loops.iter().map(|i| c.tv[*i as usize]).collect()) } }
    for (i, l) in e.kids("LayerElementUV").take(2).enumerate() { if let Some(c) = corners(l, "UV", "UVIndex", 2, &m, &ctrl) { m.maps.insert(i as i32 + 1, c); } }
    if let Some(c) = e.kid("LayerElementColor").and_then(|l| corners(l, "Colors", "ColorIndex", 4, &m, &ctrl)) { m.maps.insert(0, c); }
    if let Some(l) = e.kid("LayerElementMaterial") {
        let v = l.ints("Materials");
        let id = |v: i64| v.clamp(0, 60000) as u16;
        if l.text("MappingInformationType") == "ByPolygon" { for (m, v) in m.mat.iter_mut().zip(&v) { *m = id(*v) } } else if let Some(v) = v.first() { m.mat.iter_mut().for_each(|m| *m = id(*v)) }
    }
    Some(m)
}

/// Shape keys and bones, evaluated as the scene is posed. Returns whether bones placed the vertices in world space.
fn deform(d: &Doc, owner: i64, m: &mut PMesh, geom: &Mat, world: &HashMap<i64, Mat>) -> bool {
    for (b, _) in d.below(owner).filter(|x| x.0.e.name == "Deformer" && x.0.sub == "BlendShape") {
        for (c, _) in d.below(b.id) {
            let w = d.num(c, "DeformPercent").or_else(|| c.e.kid("DeformPercent").and_then(|k| k.p.first()?.num())).unwrap_or(0.) / 100.;
            if w.abs() < 1e-6 { continue }
            if let Some((s, _)) = d.below(c.id).filter(|x| x.0.e.name == "Geometry").last() {
                for (i, v) in s.e.ints("Indexes").iter().zip(s.e.trios("Vertices")) { if let Some(p) = m.v.get_mut(*i as usize) { *p = add(*p, mul(v, w)) } }
            }
        }
    }
    let skins: Vec<_> = d.below(owner).filter(|x| x.0.e.name == "Deformer" && x.0.sub == "Skin").collect();
    let mut acc = vec![([[0f64; 4]; 3], 0f64); if skins.is_empty() { 0 } else { m.v.len() }];
    for (s, _) in &skins {
        for (c, _) in d.below(s.id) {
            let Some(bone) = d.below(c.id).filter(|x| x.0.e.name == "Model").find_map(|x| world.get(&x.0.id)) else { continue };
            let t = c.e.list("Transform");
            if t.len() < 16 { continue }
            let mut tm = Mat::ID;
            for q in 0..4 { for r in 0..3 { tm.0[r][q] = t[q * 4 + r] } }
            let k = bone.mul(&tm).mul(geom);
            if !k.finite() { continue }
            for (i, w) in c.e.ints("Indexes").iter().zip(c.e.list("Weights")) {
                let Some(a) = acc.get_mut(*i as usize) else { continue };
                for r in 0..3 { for q in 0..4 { a.0[r][q] += k.0[r][q] * w } }
                a.1 += w;
            }
        }
    }
    let total = acc.iter().filter(|a| a.1 > 1e-6).count();
    // A skin that reaches less than half of the mesh cannot place it.
    if total * 2 < m.v.len() || total == 0 { return false }
    let mats: Vec<Option<Mat>> = acc.iter().map(|a| if a.1 > 1e-6 { Some(Mat(a.0.map(|r| r.map(|v| v / a.1)))) } else { None }).collect();
    let rest = mats.iter().flatten().next().copied().unwrap_or(Mat::ID);
    if let Some(n) = &mut m.normals {
        let nm: Vec<Mat> = mats.iter().map(|k| k.unwrap_or(rest).normals()).collect();
        for (n, l) in n.iter_mut().zip(&m.loops) { if let Some(k) = nm.get(*l as usize) { *n = norm(k.dir(n.map(|c| c as f64))).map(|c| c as f32) } }
    }
    for (p, k) in m.v.iter_mut().zip(&mats) { *p = k.unwrap_or(rest).pt(*p) }
    true
}

fn texture(k: &mut Maker, d: &Doc, t: &Obj) -> Option<TexRef> {
    if t.e.name == "LayeredTexture" { return d.below(t.id).find(|x| x.0.e.name == "Texture").and_then(|x| texture(k, d, x.0)) }
    let file = |e: &E| ["RelativeFilename", "FileName", "Filename"].iter().map(|n| e.text(n)).find(|s| !s.trim().is_empty());
    let video = d.below(t.id).find(|x| x.0.e.name == "Video").map(|x| x.0);
    let name = file(t.e).or_else(|| video.and_then(|v| file(v.e))).unwrap_or_else(|| t.name.clone());
    if name.is_empty() { return None }
    let data = video.and_then(|v| v.e.kid("Content")).map(|c| {
        let raw: Vec<&[u8]> = c.p.iter().filter_map(|p| p.bytes()).collect();
        let b = raw.concat();
        // Text files carry it as base64.
        if b.len() > 16 && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'=' | b'\n' | b'\r')) { base64(&b) } else { b }
    }).filter(|b| b.len() > 16);
    let mut r = k.tex(&name, data);
    let pair = |p: &str, c: &str| d.vec(t, p).map(|v| [v[0], v[1]]).or_else(|| { let v = t.e.list(c); (v.len() >= 2).then(|| [v[0], v[1]]) });
    r = r.placed(pair("Scaling", "ModelUVScaling").unwrap_or([1.; 2]), pair("Translation", "ModelUVTranslation").unwrap_or([0.; 2]));
    r.wrap = [d.num(t, "WrapModeU") != Some(1.), d.num(t, "WrapModeV") != Some(1.)];
    Some(r)
}

fn material(k: &mut Maker, d: &Doc, o: &Obj, trusted: bool) -> usize {
    let model = o.e.text("ShadingModel");
    let mut m = Material { name: if o.name.is_empty() { "Material".into() } else { o.name.clone() }, class: if model.is_empty() || model.eq_ignore_ascii_case("unknown") { "FBX".into() } else { let mut c = model.chars(); c.next().map(|a| a.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }, ..Default::default() };
    // Values that shaders of 3ds Max, Maya or Stingray store under their own prefixes.
    let own = |names: &[&str]| o.e.kids("Properties70").flat_map(|b| b.k.iter()).find_map(|p| { let n = p.str(0); let (_, s) = n.rsplit_once('|')?; if names.contains(&s.to_lowercase().as_str()) { Some(p.p.get(4..)?.iter().filter_map(|v| v.num()).collect::<Vec<_>>()) } else { None } }).filter(|v| !v.is_empty());
    let f = d.num(o, "DiffuseFactor").unwrap_or(1.);
    if let Some(c) = d.vec(o, "DiffuseColor").or_else(|| d.vec(o, "Diffuse")) { m.color = mul(c, f) }
    if let Some(c) = own(&["base_color", "basecolor"]).filter(|c| c.len() >= 3) { m.color = [c[0], c[1], c[2]] }
    if let Some(s) = d.num(o, "ShininessExponent").or_else(|| d.num(o, "Shininess")) { m.roughness = (1. - s.max(0.).sqrt() / 10.).clamp(0.05, 1.) }
    if let Some(v) = own(&["roughness", "specular_roughness"]) { m.roughness = v[0].clamp(0., 1.) }
    // Old exporters fill this factor in without meaning a metal.
    if let Some(v) = d.num(o, "ReflectionFactor") { if trusted { m.metallic = v.clamp(0., 1.) } }
    if let Some(v) = own(&["metalness", "metallic"]) { m.metallic = v[0].clamp(0., 1.) }
    let t = d.num(o, "TransparencyFactor");
    m.opacity = match (prop(o.e, "Opacity").and_then(|v| v.first()?.num()), d.vec(o, "TransparentColor"), t) { (Some(v), ..) => v, (_, Some(c), t) => 1. - (c[0] + c[1] + c[2]) / 3. * t.unwrap_or(1.), (_, None, Some(t)) if t < 1. => 1. - t, _ => 1. }.clamp(0., 1.);
    // Nobody ships an invisible object: it is a wrong use of these values.
    if m.opacity < 0.004 { m.opacity = 1. }
    m.emissive = mul(d.vec(o, "EmissiveColor").unwrap_or([0.; 3]), d.num(o, "EmissiveFactor").unwrap_or(1.)).map(|v| v.max(0.));
    m.plain = m.color;
    let feeds: Vec<(String, &Obj)> = d.below(o.id).filter(|x| matches!(x.0.e.name.as_ref(), "Texture" | "LayeredTexture")).map(|(t, p)| (p.rsplit('|').next().unwrap_or(p).to_lowercase(), t)).collect();
    for (slot, t) in feeds {
        let Some(t) = texture(k, d, t) else { continue };
        let has = |l: &[&str]| l.iter().any(|w| slot.contains(w));
        let dst = if has(&["normal", "norm_map"]) { &mut m.normal } else if has(&["bump"]) { if normal_map(&k.s.textures[t.tex]) { &mut m.normal } else { &mut m.bump } }
            else if has(&["transparen", "opacity", "cutout"]) { &mut m.alpha } else if has(&["emissi", "emit"]) { &mut m.glow } else if has(&["rough"]) { &mut m.rough } else if has(&["metal"]) { &mut m.metal }
            else if has(&["diffuse", "base_color", "basecolor", "color_map", "albedo"]) || slot.is_empty() { &mut m.base } else { continue };
        if dst.is_none() { *dst = Some(t) }
    }
    if m.base.is_some() { m.color = [1.; 3] }
    if m.glow.is_some() && m.emissive == [0.; 3] { m.emissive = [1.; 3] }
    if let (Some(a), Some(b)) = (&mut m.alpha, &m.base) { if a.tex == b.tex { a.pick = 4 } }
    k.mat(m)
}

pub fn load(d: &[u8]) -> Result<Scene, String> {
    let bad = || "damaged".to_string();
    let (mut top, mut version) = (vec![], 0u32);
    if d.starts_with(b"Kaydara FBX Binary") {
        let mut b = Bin { d, wide: false, big: d.get(22) == Some(&1) };
        version = b.int(23).ok_or_else(bad)? as u32;
        b.wide = version >= 7500;
        let mut o = 27;
        while let Some((e, n)) = b.node(o, 0) { top.push(e); o = n }
    } else { top = Txt { d: text(d), o: 0 }.block(0) }
    let root = E { name: "".into(), p: vec![], k: top };
    if let Some(v) = root.kid("FBXHeaderExtension").and_then(|h| h.kid("FBXVersion")).and_then(|v| v.p.first()?.num()) { version = v as u32 }
    if version > 0 && version < 6000 { return Err("old".into()) }
    let list = root.kid("Objects").ok_or_else(bad)?;
    let mut k = Maker::new("fbx");
    k.s.version = format!("{}.{}", version / 1000, version / 100 % 10);
    let creator = [root.kid("FBXHeaderExtension").map(|h| h.text("Creator")), Some(root.text("Creator"))].into_iter().flatten().find(|s| !s.is_empty()).unwrap_or_default();
    if !creator.is_empty() { k.s.saved_by.push(creator.clone()) }
    let trusted = creator.contains("Blender") || creator.contains("MaxLens");

    // Version 6 identifies objects by name; give those names numbers.
    let mut doc = Doc { objs: vec![], at: HashMap::new(), base: HashMap::new(), down: HashMap::new(), up: HashMap::new() };
    let mut names: HashMap<Vec<u8>, i64> = HashMap::new();
    for e in &list.k {
        let (id, n, s) = match e.p.first() {
            Some(V::I(i)) => (*i, 1, 2),
            Some(V::S(b)) => { let i = names.len() as i64 + 1; names.insert(b.to_vec(), i); (i, 0, 1) }
            _ => continue,
        };
        doc.at.insert(id, doc.objs.len());
        doc.objs.push(Obj { e, id, name: e.p.get(n).and_then(|p| p.bytes()).map(label).unwrap_or_default(), sub: e.str(s) });
    }
    if let Some(c) = root.kid("Connections") { for c in &c.k {
        let end = |i: usize| match c.p.get(i) { Some(V::I(i)) => Some(*i), Some(V::S(b)) => Some(names.get(&b[..]).copied().unwrap_or(0)), _ => None };
        if let (Some(a), Some(b)) = (end(1), end(2)) { let p = c.str(3); doc.down.entry(b).or_default().push((a, p.clone())); doc.up.entry(a).or_default().push((b, p)) }
    } }
    if let Some(d) = root.kid("Definitions") { for t in d.kids("ObjectType") { if let Some(p) = t.kid("PropertyTemplate") { doc.base.insert(t.str(0), p); } } }

    // ---- axes and unit
    let set = root.kid("GlobalSettings").or_else(|| list.kid("GlobalSettings"));
    let num = |n: &str| set.and_then(|s| prop(s, n)?.first()?.num());
    let axis = |n: &str, s: &str, d: usize| (num(n).map_or(d, |v| v as usize), if num(s).unwrap_or(1.) < 0. { -1. } else { 1. });
    let (u, fr, c) = (axis("UpAxis", "UpAxisSign", 1), axis("FrontAxis", "FrontAxisSign", 2), axis("CoordAxis", "CoordAxisSign", 0));
    let mut axes = Z_UP;
    if u.0 < 3 && fr.0 < 3 && c.0 < 3 && u.0 != fr.0 && fr.0 != c.0 && u.0 != c.0 {
        axes = Mat([[0.; 4]; 3]);
        axes.0[0][c.0] = c.1;
        axes.0[1][fr.0] = -fr.1;
        axes.0[2][u.0] = u.1;
    }
    k.s.y_up = u.0 == 1;
    let metres = num("UnitScaleFactor").filter(|v| *v > 0. && v.is_finite()).unwrap_or(1.) / 100.;
    match [0.0254, 0.001, 0.01, 1., 0.3048].into_iter().find(|u| (u / metres - 1.).abs() < 1e-3) { Some(u) => k.s.unit = Some(u), None => { k.s.unit = Some(0.01); axes = axes.mul(&Mat::scale([metres / 0.01; 3])) } }

    // ---- nodes
    let models: Vec<usize> = (0..doc.objs.len()).filter(|i| { let o = &doc.objs[*i]; o.e.name == "Model" && o.sub != "CameraSwitcher" && !(version < 7000 && o.name.starts_with("Producer ")) }).collect();
    let mut at: HashMap<i64, usize> = HashMap::new();
    for i in &models { let o = &doc.objs[*i]; let n = k.node(&o.name, None, local(&doc, o), Kind::Group, match o.sub.as_str() { "LimbNode" | "Limb" | "Root" => "Bone", "" | "Null" => "Null", s => s }); at.insert(o.id, n); }
    for i in &models {
        let id = doc.objs[*i].id;
        let n = at[&id];
        k.s.nodes[n].parent = doc.up.get(&id).into_iter().flatten().filter(|x| x.1.is_empty()).find_map(|(p, _)| at.get(p).copied()).filter(|p| *p != n);
    }
    settle(&mut k.s.nodes);
    let world: HashMap<i64, Mat> = at.iter().map(|(i, n)| (*i, k.s.nodes[*n].world)).collect();

    // ---- contents of every node
    let mut mats: HashMap<i64, usize> = HashMap::new();
    let mut made: HashMap<(i64, Vec<usize>, [u64; 12]), (Option<usize>, bool)> = HashMap::new();
    let mut hide = vec![];
    for i in &models {
        let o = &doc.objs[*i];
        let n = at[&o.id];
        if doc.num(o, "Visibility") == Some(0.) || prop(o.e, "Show").and_then(|v| v.first()?.num()) == Some(0.) { hide.push(n) }
        let attr = doc.below(o.id).filter(|x| x.0.e.name == "NodeAttribute").map(|x| x.0).next().unwrap_or(o);
        if attr.sub == "LodGroup" || attr.sub == "LODGroup" || o.sub == "LodGroup" {
            // Every level sits in the same place: show the detailed one.
            hide.extend(doc.below(o.id).filter_map(|x| at.get(&x.0.id).copied()).skip(1));
        }
        if o.sub == "Camera" {
            k.s.nodes[n].camera = Some(Camera { hfov: doc.num(attr, "FieldOfView").unwrap_or(40.).clamp(1., 175.).to_radians(), distance: 1. / metres, ortho: doc.num(attr, "CameraProjectionType") == Some(1.) });
            k.s.nodes[n].kind = Kind::Camera;
        }
        if o.sub == "Light" {
            let kind = match doc.num(attr, "LightType").unwrap_or(0.) as i32 { 1 => "directional", 2 => "spot", 0 => "omni", _ => "area" };
            let a = |x: &str, y: &str, v: f64| doc.num(attr, x).or_else(|| doc.num(attr, y)).unwrap_or(v);
            k.s.nodes[n].light = Some(Light { kind, color: doc.vec(attr, "Color").unwrap_or([1.; 3]), power: doc.num(attr, "Intensity").unwrap_or(100.) / 100., hot: a("InnerAngle", "HotSpot", 45.), fall: a("OuterAngle", "Cone angle", 45.), on: doc.num(attr, "CastLightOnObject") != Some(0.) });
            k.s.nodes[n].kind = Kind::Light;
        }
        let geo = doc.below(o.id).filter(|x| x.0.e.name == "Geometry" && x.0.sub != "Shape").map(|x| x.0).next().or(if o.e.kid("Vertices").is_some() { Some(o) } else { None });
        let Some(geo) = geo else { continue };
        if geo.e.kid("PolygonVertexIndex").is_none() { if geo.e.kid("Points").is_some() || matches!(geo.sub.as_str(), "NurbsSurface" | "NurbsCurve" | "Line" | "Patch" | "NurbsCurveArray") { k.s.nodes[n].issues.push(Issue { code: "object", what: geo.sub.clone() }) } continue }
        let ids: Vec<usize> = doc.below(o.id).filter(|x| x.0.e.name == "Material").map(|(m, _)| match mats.get(&m.id) { Some(m) => *m, None => { let i = material(&mut k, &doc, m, trusted); mats.insert(m.id, i); i } }).collect();
        let v = |n: &str, d: V3| prop(o.e, n).and_then(|v| Some([v.first()?.num()?, v.get(1)?.num()?, v.get(2)?.num()?])).unwrap_or(d);
        let gm = Mat::translate(v("GeometricTranslation", [0.; 3])).mul(&turn(v("GeometricRotation", [0.; 3]), 0)).mul(&Mat::scale(v("GeometricScaling", [1.; 3])));
        let key = (geo.id, ids.clone(), std::array::from_fn(|i| gm.0[i / 4][i % 4].to_bits()));
        let (mesh, posed) = match made.get(&key) { Some(m) => *m, None => {
            let mut r = (None, false);
            if let Some(mut m) = geometry(geo.e) {
                m.sanitize();
                let posed = deform(&doc, geo.id, &mut m, &gm, &world);
                if !posed && !gm.is_id() { m.transform(&gm); if gm.det() < 0. { m.flip() } }
                r = (k.mesh(if geo.name.is_empty() { &o.name } else { &geo.name }, m, &ids), posed);
            }
            made.insert(key, r);
            r
        } };
        k.s.nodes[n].mesh = mesh;
        if posed { k.s.nodes[n].parent = None; k.s.nodes[n].local = Mat::ID }
    }

    // Children inherit being hidden.
    let mut off = vec![false; k.s.nodes.len()];
    for n in hide { off[n] = true }
    for i in 0..off.len() { let (mut c, mut g) = (Some(i), 0); while let Some(p) = c { if off[p] { k.s.nodes[i].hidden = true; break } g += 1; c = k.s.nodes[p].parent.filter(|_| g < 500) } }
    // Cameras look along +X here and along −Z inside; lights along −Y.
    for i in 0..k.s.nodes.len() {
        let r = if k.s.nodes[i].camera.is_some() { Mat([[0., 0., -1., 0.], [0., 1., 0., 0.], [1., 0., 0., 0.]]) } else if k.s.nodes[i].light.is_some() { Mat([[1., 0., 0., 0.], [0., 0., 1., 0.], [0., -1., 0., 0.]]) } else { continue };
        k.s.nodes[i].local = k.s.nodes[i].local.mul(&r);
        let inv = r.inv().unwrap();
        for j in 0..k.s.nodes.len() { if k.s.nodes[j].parent == Some(i) { k.s.nodes[j].local = inv.mul(&k.s.nodes[j].local) } }
    }
    for n in &mut k.s.nodes { if n.parent.is_none() { n.local = axes.mul(&n.local) } }
    // Colours painted on vertices are usually masks for shaders; show them only when nothing else gives colour.
    k.s.colors = k.s.textures.is_empty() && k.s.meshes.iter().any(|m| m.tri.col.is_some());
    if k.s.colors { for m in &mut k.s.meshes { let n = m.tri.pos.len(); m.tri.col.get_or_insert_with(|| vec![[1.; 3]; n]); } }
    if doc.objs.iter().any(|o| o.e.name == "AnimationCurve") || root.kid("Takes").is_some_and(|t| t.kids("Take").any(|t| t.kid("Model").is_some())) { k.note("animation", "") }
    k.done()
}
