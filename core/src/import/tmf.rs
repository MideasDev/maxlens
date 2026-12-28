// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! 3MF: the core format, its materials, production and beam lattice extensions, and what
//! Bambu Studio, OrcaSlicer, PrusaSlicer and Cura add about filaments and helper volumes.
use super::unzip::{key, Zip};
use super::*;

// ------------------------------------------------------------- XML
/// One tag. Prefixes are dropped: no two extensions use the same name for different things.
struct Tag<'a> { name: &'a [u8], body: &'a [u8], close: bool, empty: bool }
fn local(n: &[u8]) -> &[u8] { n.iter().rposition(|c| *c == b':').map_or(n, |i| &n[i + 1..]) }
impl<'a> Tag<'a> {
    fn attrs(&self) -> Attrs<'a> { Attrs(self.body) }
    fn get(&self, k: &str) -> Option<&'a [u8]> { self.attrs().find(|a| a.0 == k.as_bytes()).map(|a| a.1) }
    fn text(&self, k: &str) -> Option<String> { self.get(k).map(plain).filter(|s| !s.is_empty()) }
    fn id(&self, k: &str) -> Option<u32> { whole(self.get(k)?) }
    fn num(&self, k: &str) -> Option<f64> { number(self.get(k)?.trim_ascii()) }
}
struct Attrs<'a>(&'a [u8]);
impl<'a> Iterator for Attrs<'a> {
    type Item = (&'a [u8], &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let e = self.0.iter().position(|c| *c == b'=')?;
            let n = self.0[..e].trim_ascii();
            let r = self.0[e + 1..].trim_ascii_start();
            let q = *r.first().filter(|c| matches!(c, b'"' | b'\''))?;
            let z = r[1..].iter().position(|c| *c == q)?;
            self.0 = &r[z + 2..];
            if !n.starts_with(b"xmlns") { return Some((local(n), &r[1..z + 1])) }
        }
    }
}
fn whole(b: &[u8]) -> Option<u32> { std::str::from_utf8(b.trim_ascii()).ok()?.parse().ok() }
fn plain(b: &[u8]) -> String {
    let s = String::from_utf8_lossy(b);
    if !s.contains('&') { return s.trim().to_string() }
    let (mut o, mut r) = (String::new(), &*s);
    while let Some(i) = r.find('&') {
        o.push_str(&r[..i]);
        r = &r[i..];
        let Some(e) = r.find(';').filter(|e| *e < 12) else { o.push('&'); r = &r[1..]; continue };
        let c = match &r[1..e] { "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''), n => n.strip_prefix('#').and_then(|n| char::from_u32(n.strip_prefix('x').map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?)) };
        match c { Some(c) => { o.push(c); r = &r[e + 1..] } None => { o.push('&'); r = &r[1..] } }
    }
    o.push_str(r);
    o.trim().to_string()
}

/// Calls `f` for every tag, with the text that came before it.
fn walk<'a>(d: &'a [u8], mut f: impl FnMut(&Tag<'a>, &'a [u8])) {
    let mut at = 0;
    while let Some(i) = d[at..].iter().position(|c| *c == b'<') {
        let s = at + i;
        let before = &d[at..s];
        let r = &d[s..];
        let skip = |end: &[u8]| r.windows(end.len()).position(|w| w == end).map(|i| s + i + end.len());
        if r.starts_with(b"<!--") { match skip(b"-->") { Some(e) => { at = e; continue } None => return } }
        if r.starts_with(b"<![CDATA[") { match skip(b"]]>") { Some(e) => { at = e; continue } None => return } }
        let mut q = 0;
        let Some(e) = r.iter().position(|c| { if q != 0 { if *c == q { q = 0 } } else if matches!(c, b'"' | b'\'') { q = *c } else if *c == b'>' { return true } false }) else { return };
        at = s + e + 1;
        let t = &r[1..e];
        if matches!(t.first(), None | Some(b'?' | b'!')) { continue }
        let close = t[0] == b'/';
        let t = if close { &t[1..] } else { t };
        let empty = t.ends_with(b"/");
        let t = if empty { &t[..t.len() - 1] } else { t };
        let n = t.iter().position(|c| c.is_ascii_whitespace()).unwrap_or(t.len());
        f(&Tag { name: local(&t[..n]), body: &t[n..], close, empty }, before);
    }
}

/// Text in UTF-8, whatever the file used.
fn utf8(d: Vec<u8>) -> Vec<u8> {
    let big = match d.get(..2) { Some([0xFF, 0xFE]) => false, Some([0xFE, 0xFF]) => true, _ => return d };
    let u: Vec<u16> = d[2..].chunks_exact(2).map(|b| if big { u16::from_be_bytes([b[0], b[1]]) } else { u16::from_le_bytes([b[0], b[1]]) }).collect();
    String::from_utf16_lossy(&u).into_bytes()
}

// ------------------------------------------------------------- contents
#[derive(Clone, Copy)]
struct Tri { v: [u32; 3], pid: u32, p: [u32; 3] }
#[derive(Default)]
struct Object {
    name: String, hidden: bool, pid: u32, index: u32,
    v: Vec<V3>, t: Vec<Tri>, paint: HashMap<u32, Vec<u8>>,
    parts: Vec<Item>, beams: Vec<([u32; 2], [f64; 2])>, balls: HashMap<u32, f64>, lattice: Lattice,
    notes: Vec<(&'static str, &'static str)>,
}
#[derive(Default)]
struct Lattice { r: f64, ball: f64, every: bool, round: bool, short: f64, stand_in: Option<u32>, cut: bool }
struct Item { path: Option<String>, id: u32, m: Mat, name: String }
type Rgba = [f64; 4];
enum Group {
    Base(Vec<(String, Rgba)>, u32), Color(Vec<Rgba>, u32), Coord(u32, Vec<[f32; 2]>, u32),
    Mix(u32, Vec<u32>, Vec<Vec<f64>>), Multi(Vec<u32>, Vec<bool>, Vec<Vec<u32>>),
    Image(String, [bool; 2], [bool; 2]), Shine(Vec<(f64, f64)>),
}
#[derive(Default)]
struct Model { objects: HashMap<u32, Object>, order: Vec<u32>, groups: HashMap<u32, Group>, items: Vec<Item>, unit: Option<f64>, title: String, app: String, needs: Vec<String> }

fn rgba(b: &[u8]) -> Rgba {
    let h = std::str::from_utf8(b).unwrap_or("").trim().trim_start_matches('#');
    let c = |i: usize| h.get(i * 2..i * 2 + 2).and_then(|x| u8::from_str_radix(x, 16).ok());
    let l = linear([0, 1, 2].map(|i| c(i).unwrap_or(153) as f64 / 255.));
    [l[0], l[1], l[2], c(3).map_or(1., |a| a as f64 / 255.)]
}
fn list(b: &[u8]) -> Vec<f64> { b.split(|c| c.is_ascii_whitespace()).filter(|t| !t.is_empty()).map(|t| number(t).unwrap_or(0.)).collect() }
fn ids(b: Option<&[u8]>) -> Vec<u32> { b.map(|b| list(b).into_iter().map(|v| v as u32).collect()).unwrap_or_default() }
fn matrix(b: Option<&[u8]>) -> Mat {
    let l = b.map(list).unwrap_or_default();
    if l.len() < 12 { return Mat::ID }
    let mut m = Mat::ID;
    for c in 0..4 { for r in 0..3 { m.0[r][c] = l[c * 3 + r] } }
    m
}

fn parse(d: &[u8]) -> Model {
    let mut m = Model::default();
    let mut cur: Option<(u32, Object)> = None;
    let mut group: Option<(u32, Group)> = None;
    let mut meta = String::new();
    walk(d, |t, before| {
        if t.close {
            match t.name {
                b"object" => if let Some((id, o)) = cur.take() { if m.objects.insert(id, o).is_none() { m.order.push(id) } },
                b"basematerials" | b"colorgroup" | b"texture2dgroup" | b"compositematerials" | b"multiproperties" | b"pbmetallicdisplayproperties" | b"pbspeculardisplayproperties" => if let Some((id, g)) = group.take() { m.groups.insert(id, g); },
                b"metadata" => {
                    let v = plain(before);
                    match &mut cur {
                        // Volumes that Cura only uses to change settings or to cut others.
                        Some((_, o)) => if ["cura:infill_mesh", "cura:cutting_mesh", "cura:support_mesh", "cura:anti_overhang_mesh"].contains(&meta.as_str()) && v.eq_ignore_ascii_case("true") { o.hidden = true },
                        None => match meta.as_str() { "title" => m.title = v, "application" => m.app = v, _ => {} },
                    }
                }
                _ => {}
            }
            return;
        }
        let id = || t.id("id").unwrap_or(0);
        let shine = || t.id("displaypropertiesid").unwrap_or(0);
        match (t.name, &mut cur, &mut group) {
            (b"vertex", Some((_, o)), _) => {
                let mut p = [0.; 3];
                for (k, v) in t.attrs() { if let [c @ b'x'..=b'z'] = k { p[(c - b'x') as usize] = number(v.trim_ascii()).unwrap_or(0.) } }
                o.v.push(p);
            }
            (b"triangle", Some((_, o)), _) => {
                let mut r = Tri { v: [u32::MAX; 3], pid: 0, p: [u32::MAX; 3] };
                for (k, v) in t.attrs() { match k {
                    [b'v', c @ b'1'..=b'3'] => r.v[(c - b'1') as usize] = whole(v).unwrap_or(u32::MAX),
                    [b'p', c @ b'1'..=b'3'] => r.p[(c - b'1') as usize] = whole(v).unwrap_or(u32::MAX),
                    b"pid" => r.pid = whole(v).unwrap_or(0),
                    b"paint_color" | b"mmu_segmentation" => if !v.is_empty() { o.paint.insert(o.t.len() as u32, v.to_vec()); },
                    _ => {}
                } }
                o.t.push(r);
            }
            (b"model", ..) => m.unit = Some(match t.get("unit") { Some(b"micron") => 1e-6, Some(b"centimeter") => 0.01, Some(b"inch") => 0.0254, Some(b"foot") => 0.3048, Some(b"meter") => 1., _ => 0.001 }),
            (b"metadata", ..) => { meta = t.text("name").unwrap_or_default().to_lowercase(); }
            (b"object", ..) => {
                let o = Object { name: t.text("name").or(t.text("partnumber")).unwrap_or_default(), hidden: matches!(t.get("type"), Some(b"support" | b"solidsupport")), pid: t.id("pid").unwrap_or(0), index: t.id("pindex").unwrap_or(0), ..Default::default() };
                if t.empty { return }
                cur = Some((id(), o));
            }
            (b"component", Some((_, o)), _) => o.parts.push(Item { path: t.text("path"), id: t.id("objectid").unwrap_or(0), m: matrix(t.get("transform")), name: String::new() }),
            (b"item", ..) => {
                let i = Item { path: t.text("path"), id: t.id("objectid").unwrap_or(0), m: matrix(t.get("transform")), name: t.text("partnumber").unwrap_or_default() };
                m.items.push(i);
            }
            (b"boolean" | b"booleanshape", Some((_, o)), _) => {
                // Only the piece that is being cut can be shown.
                if t.name == b"booleanshape" { o.parts.push(Item { path: t.text("path"), id: t.id("objectid").unwrap_or(0), m: matrix(t.get("transform")), name: String::new() }) }
                o.notes.push(("boolean", ""));
            }
            (b"levelset", Some((_, o)), _) => o.notes.push(("object", "Volumetric")),
            (b"displacementmesh", Some((_, o)), _) => o.notes.push(("modifier", "Displacement")),
            (b"beamlattice", Some((_, o)), _) => {
                let r = t.num("radius").unwrap_or(0.);
                let mode = t.get("ballmode").unwrap_or(b"none");
                o.lattice = Lattice { r, ball: t.num("ballradius").unwrap_or(r), every: mode == b"all", round: !matches!(t.get("cap"), Some(b"butt")), short: t.num("minlength").unwrap_or(0.), stand_in: t.id("representationmesh"), cut: t.get("clippingmode").is_some_and(|c| c != b"none") };
            }
            (b"beam", Some((_, o)), _) => {
                let a = t.num("r1").unwrap_or(o.lattice.r);
                if let (Some(v), Some(w)) = (t.id("v1"), t.id("v2")) { o.beams.push(([v, w], [a, t.num("r2").unwrap_or(a)])) }
            }
            (b"ball", Some((_, o)), _) => if let Some(v) = t.id("vindex") { let r = t.num("r").unwrap_or(o.lattice.ball); o.balls.insert(v, r); },
            (b"basematerials", ..) => group = Some((id(), Group::Base(vec![], shine()))),
            (b"colorgroup", ..) => group = Some((id(), Group::Color(vec![], shine()))),
            (b"texture2dgroup", ..) => group = Some((id(), Group::Coord(t.id("texid").unwrap_or(0), vec![], shine()))),
            (b"compositematerials", ..) => group = Some((id(), Group::Mix(t.id("matid").unwrap_or(0), ids(t.get("matindices")), vec![]))),
            (b"multiproperties", ..) => group = Some((id(), Group::Multi(ids(t.get("pids")), plain(t.get("blendmethods").unwrap_or(b"")).split_whitespace().map(|b| b == "multiply").collect(), vec![]))),
            (b"pbmetallicdisplayproperties" | b"pbspeculardisplayproperties", ..) => group = Some((id(), Group::Shine(vec![]))),
            (b"base", _, Some((_, Group::Base(l, _)))) => l.push((t.text("name").unwrap_or_default(), rgba(t.get("displaycolor").unwrap_or(b"")))),
            (b"color", _, Some((_, Group::Color(l, _)))) => l.push(rgba(t.get("color").unwrap_or(b""))),
            (b"tex2coord", _, Some((_, Group::Coord(_, l, _)))) => l.push([t.num("u").unwrap_or(0.) as f32, t.num("v").unwrap_or(0.) as f32]),
            (b"composite", _, Some((_, Group::Mix(_, _, l)))) => l.push(t.get("values").map(list).unwrap_or_default()),
            (b"multi", _, Some((_, Group::Multi(_, _, l)))) => l.push(ids(t.get("pindices"))),
            (b"pbmetallic", _, Some((_, Group::Shine(l)))) => l.push((t.num("metallicness").unwrap_or(0.).clamp(0., 1.), t.num("roughness").unwrap_or(1.).clamp(0., 1.))),
            (b"pbspecular", _, Some((_, Group::Shine(l)))) => l.push((0., 1. - t.num("glossiness").unwrap_or(0.).clamp(0., 1.))),
            (b"texture2d", ..) => {
                let tile = |k: &str| t.get(k).unwrap_or(b"wrap").to_vec();
                let (u, v) = (tile("tilestyleu"), tile("tilestylev"));
                let is = |x: &[&[u8]]| [x.contains(&&u[..]), x.contains(&&v[..])];
                m.groups.insert(id(), Group::Image(t.text("path").unwrap_or_default(), is(&[b"wrap", b"mirror"]), is(&[b"mirror"])));
            }
            _ => {}
        }
    });
    // Cut short in the middle of an object: keep what there is of it.
    if let Some((id, o)) = cur { if m.objects.insert(id, o).is_none() { m.order.push(id) } }
    m.needs = m.objects.values().flat_map(|o| &o.parts).chain(&m.items).filter_map(|i| i.path.clone()).collect();
    m
}

// ------------------------------------------------------------- slicers
/// Part of an object as a slicer sees it: a range of triangles or one of its components.
#[derive(Default, Clone)]
struct Volume { id: u32, range: Option<(usize, usize)>, name: String, extruder: u32, helper: bool, cuts: bool }
#[derive(Default)]
struct Slicer { on: bool, colors: Vec<Option<Rgba>>, objects: HashMap<u32, (String, u32, Vec<Volume>)> }

fn slicer(z: &Zip) -> Slicer {
    let mut s = Slicer::default();
    let hex = |c: &str| { let c = c.trim().trim_matches('"'); (c.len() >= 7 && c.starts_with('#')).then(|| rgba(c[..7].as_bytes())) };
    if let Some(j) = z.read("Metadata/project_settings.config").and_then(|d| json::parse(&d)) { s.colors = j.get("filament_colour").list().iter().map(|c| c.str().and_then(hex)).collect() }
    if let Some(d) = z.read("Metadata/Slic3r_PE.config") {
        let d = String::from_utf8_lossy(&d);
        let read = |k: &str| -> Vec<Option<Rgba>> { d.lines().find_map(|l| l.trim_start_matches([';', ' ']).strip_prefix(k)?.trim_start().strip_prefix('=')).map(|v| v.split(';').map(hex).collect()).unwrap_or_default() };
        let (own, other) = (read("extruder_colour"), read("filament_colour"));
        s.colors = (0..own.len().max(other.len())).map(|i| own.get(i).copied().flatten().or(other.get(i).copied().flatten())).collect();
    }
    for f in ["Metadata/model_settings.config", "Metadata/Slic3r_PE_model.config"] {
        let Some(d) = z.read(f) else { continue };
        s.on = true;
        let (mut obj, mut vol): (Option<(u32, (String, u32, Vec<Volume>))>, Option<Volume>) = (None, None);
        walk(&d, |t, _| match t.name {
            b"object" if t.close => if let Some((id, o)) = obj.take() { s.objects.insert(id, o); },
            b"object" if !t.empty => obj = t.id("id").map(|i| (i, Default::default())),
            b"part" | b"volume" if t.close => if let (Some(o), Some(v)) = (&mut obj, vol.take()) { o.1.2.push(v) },
            b"part" | b"volume" => {
                let kind = t.get("subtype").unwrap_or(b"normal_part");
                vol = Some(Volume { id: t.id("id").unwrap_or(0), range: t.id("firstid").zip(t.id("lastid")).map(|(a, b)| (a as usize, b as usize + 1)), helper: kind != b"normal_part", cuts: kind == b"negative_part", ..Default::default() });
            }
            b"metadata" if !t.close => {
                let (Some(k), Some(v)) = (t.get("key"), t.text("value")) else { return };
                match (k, &mut vol, &mut obj) {
                    (b"name", Some(o), _) => o.name = v,
                    (b"name", None, Some(o)) => o.1.0 = v,
                    (b"extruder", Some(o), _) => o.extruder = v.parse().unwrap_or(0),
                    (b"extruder", None, Some(o)) => o.1.1 = v.parse().unwrap_or(0),
                    (b"volume_type", Some(o), _) => { o.helper = v != "ModelPart"; o.cuts = v == "NegativeVolume" }
                    // Older PrusaSlicer files.
                    (b"modifier", Some(o), _) if v == "1" => o.helper = true,
                    _ => {}
                }
            }
            _ => {}
        });
    }
    s
}

/// Hand-painted triangles: a tree of splits written backwards, four bits at a time.
struct Brush<'a> { code: &'a [u8], at: usize }
impl Brush<'_> {
    fn next(&mut self) -> Option<u32> { self.at = self.at.checked_sub(1)?; (self.code[self.at] as char).to_digit(16) }
    fn paint(&mut self, t: [u32; 3], mid: &mut impl FnMut(u32, u32) -> u32, out: &mut Vec<([u32; 3], u32)>, deep: usize) -> Option<()> {
        let c = self.next()?;
        if c & 3 == 0 {
            let mut s = c >> 2;
            if s == 3 { let mut n = self.next()?; while n == 15 { s += 15; n = self.next()? } s += n }
            out.push((t, s));
            return Some(());
        }
        if deep > 24 { return None }
        let k = (c >> 2) as usize % 3;
        let [a, b, c2] = [t[k], t[(k + 1) % 3], t[(k + 2) % 3]];
        let kids: Vec<[u32; 3]> = match c & 3 {
            1 => { let m = mid(b, c2); vec![[a, b, m], [m, c2, a]] }
            2 => { let (m, n) = (mid(a, b), mid(c2, a)); vec![[a, m, n], [m, b, n], [b, c2, n]] }
            _ => { let (m, n, o) = (mid(a, b), mid(b, c2), mid(c2, a)); vec![[a, m, o], [m, b, n], [n, c2, o], [m, n, o]] }
        };
        for t in kids.into_iter().rev() { self.paint(t, mid, out, deep + 1)? }
        Some(())
    }
}
/// Triangles next to a finer one are split at the same points, so that the surface stays closed.
fn close(t: [u32; 3], s: u32, mids: &HashMap<(u32, u32), u32>, out: &mut Vec<([u32; 3], u32)>) {
    let m = [0, 1, 2].map(|i| { let (a, b) = (t[i], t[(i + 1) % 3]); mids.get(&(a.min(b), a.max(b))).copied() });
    let Some(k) = m.iter().position(|m| m.is_some()) else { out.push((t, s)); return };
    let (a, b, c, m) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3], m[k].unwrap());
    close([a, m, c], s, mids, out);
    close([m, b, c], s, mids, out);
}

// ------------------------------------------------------------- looks
/// What a triangle corner looks like.
#[derive(Clone, PartialEq)]
struct Look { name: String, c: Rgba, tex: Option<(u32, [f32; 2])>, shine: Option<(f64, f64)>, /// What is seen through the transparent parts of the picture, from the bottom up.
    under: Vec<Layer>, /// Some layer could not be combined.
    lost: bool }
#[derive(Clone, PartialEq, Debug)]
enum Layer { Flat(Rgba), Picture(u32) }

fn look(m: &Model, pid: u32, i: u32, deep: usize) -> Option<Look> {
    let of = |g: u32| match m.groups.get(&g) { Some(Group::Shine(l)) => l.get(i as usize).copied(), _ => None };
    let flat = |c: Rgba, s: Option<(f64, f64)>| Look { name: String::new(), c, tex: None, shine: s, under: vec![], lost: false };
    Some(match m.groups.get(&pid)? {
        Group::Base(l, s) => { let b = l.get(i as usize)?; Look { name: b.0.clone(), ..flat(b.1, of(*s)) } }
        Group::Color(l, s) => flat(*l.get(i as usize)?, of(*s)),
        Group::Coord(t, l, s) => Look { tex: Some((*t, *l.get(i as usize)?)), ..flat([1.; 4], of(*s)) },
        Group::Mix(base, which, l) => {
            let Some(Group::Base(b, _)) = m.groups.get(base) else { return None };
            let (mut c, mut sum) = ([0.; 4], 0.);
            for (w, k) in l.get(i as usize)?.iter().zip(which) { if let Some(b) = b.get(*k as usize) { let w = w.max(0.); sum += w; for q in 0..4 { c[q] += b.1[q] * w } } }
            flat(if sum > 0. { c.map(|v| v / sum) } else { b.get(*which.first()? as usize)?.1 }, None)
        }
        Group::Multi(pids, times, l) if deep < 4 => {
            let at = l.get(i as usize)?;
            let mut o: Option<Look> = None;
            for (k, p) in pids.iter().enumerate() {
                let Some(n) = look(m, *p, at.get(k).copied().unwrap_or(0), deep + 1) else { continue };
                o = Some(match o {
                    None => n,
                    Some(a) => {
                        let times = k > 0 && times.get(k - 1).copied().unwrap_or(false);
                        let mut lost = a.lost || n.lost;
                        let (mut c, mut under) = (n.c, vec![]);
                        let mut tex = n.tex;
                        if times {
                            c = std::array::from_fn(|q| a.c[q] * n.c[q]);
                            lost |= a.tex.is_some() && n.tex.is_some();
                            tex = n.tex.or(a.tex);
                            under = a.under;
                        } else if let Some(t) = n.tex {
                            // Pictures laid out in the same way can be merged into one.
                            match a.tex { None => under.push(Layer::Flat(a.c)), Some(b) if b.1 == t.1 => { under = a.under; under.push(Layer::Picture(b.0)) } _ => lost = true }
                        } else {
                            let w = n.c[3];
                            c = std::array::from_fn(|q| if q == 3 { w + a.c[3] * (1. - w) } else { n.c[q] * w + a.c[q] * (1. - w) });
                            if w < 0.99 && a.tex.is_some() { lost = true; c = a.c; tex = a.tex; under = a.under }
                        }
                        Look { name: a.name, c, tex, shine: a.shine.or(n.shine), under, lost }
                    }
                });
            }
            o?
        }
        _ => return None,
    })
}

// ------------------------------------------------------------- scene
struct Build<'a> { z: &'a Zip<'a>, models: HashMap<String, Model>, root: String, slicer: Slicer, k: Maker, mats: HashMap<String, usize>, made: HashMap<(String, u32, u32, u32), Vec<(String, Option<usize>, bool)>>, white: bool, nodes: usize }

impl Build<'_> {
    fn filament(&mut self, n: u32) -> usize {
        let c = self.slicer.colors.get(n.max(1) as usize - 1).copied().flatten();
        let c = c.unwrap_or([0.6, 0.6, 0.6, 1.]);
        self.material(&Look { name: format!("Filament {}", n.max(1)), c, tex: None, shine: Some((0., 0.6)), under: vec![], lost: false }, "")
    }
    fn material(&mut self, l: &Look, path: &str) -> usize {
        let id = format!("{}|{:?}|{:?}|{:?}|{:?}|{path}", l.name, l.c.map(|c| (c * 1000.) as i32), l.tex.map(|t| t.0), l.shine, l.under);
        if let Some(m) = self.mats.get(&id) { return *m }
        let mut q = Material { class: "3MF".into(), color: [l.c[0], l.c[1], l.c[2]], plain: [l.c[0], l.c[1], l.c[2]], opacity: l.c[3], roughness: l.shine.map_or(0.7, |s| s.1), metallic: l.shine.map_or(0., |s| s.0), ..Default::default() };
        if let Some(Group::Image(p, wrap, mirror)) = l.tex.and_then(|t| self.models.get(path)?.groups.get(&t.0)) {
            let (p, wrap, mirror) = (p.clone(), *wrap, *mirror);
            let name = p.rsplit('/').next().unwrap_or("texture").to_string();
            let mut data = self.z.read(&p);
            if !l.under.is_empty() {
                let below: Vec<_> = l.under.iter().filter_map(|u| Some(match u { Layer::Flat(c) => (Some(*c), None), Layer::Picture(t) => (None, match self.models.get(path)?.groups.get(t)? { Group::Image(p, ..) => self.z.read(p), _ => None }) })).collect();
                data = data.map(|d| flatten(&d, &below).unwrap_or(d));
            }
            // Two parts of the package may use the same file name.
            let name = if self.k.s.textures.iter().zip(&self.k.s.images).any(|(n, d)| *n == name && *d != data) { format!("{}_{name}", self.k.s.textures.len()) } else { name };
            q.base = Some(TexRef { wrap, mirror, ..self.k.tex(&name, data) });
            q.plain = [0.6; 3];
        }
        let h = l.c.map(|c| (c.max(0.).powf(1. / 2.2) * 255.).round() as u8);
        q.name = if !l.name.is_empty() { l.name.clone() } else if let Some(t) = &q.base { self.k.s.textures[t.tex].rsplit_once('.').map_or(self.k.s.textures[t.tex].clone(), |n| n.0.to_string()) } else { format!("#{:02X}{:02X}{:02X}", h[0], h[1], h[2]) };
        let i = self.k.mat(q);
        self.mats.insert(id, i);
        i
    }

    /// Meshes of an object: more than one when a slicer keeps several volumes in it.
    fn meshes(&mut self, path: &str, id: u32, top: u32, part: Option<&Volume>) -> Vec<(String, Option<usize>, bool)> {
        let extruder = part.map_or(0, |p| p.extruder);
        let key = (path.to_string(), id, extruder, if part.is_some() { 0 } else { top });
        if let Some(m) = self.made.get(&key) { return m.clone() }
        let Some(mut o) = self.models.get_mut(path).and_then(|m| m.objects.get_mut(&id)).map(std::mem::take) else { return vec![] };
        for (code, what) in &o.notes { self.k.note(code, what) }
        let set = if part.is_none() { self.slicer.objects.get(&top).cloned() } else { None };
        let mut ranges: Vec<(Option<(usize, usize)>, Volume)> = match (&set, part) {
            (Some((_, e, l)), _) if l.iter().any(|v| v.range.is_some()) => l.iter().filter(|v| v.range.is_some()).map(|v| (v.range, Volume { extruder: if v.extruder > 0 { v.extruder } else { *e }, ..v.clone() })).collect(),
            (Some((_, e, l)), _) => vec![(None, Volume { extruder: l.first().map_or(0, |v| v.extruder).max(if l.len() == 1 { 0 } else { *e }).max(if l.first().is_some_and(|v| v.extruder > 0) { 0 } else { *e }), ..Default::default() })],
            (None, Some(p)) => vec![(None, p.clone())],
            _ => vec![(None, Volume::default())],
        };
        if ranges.len() == 1 { ranges[0].0 = None }
        let stand_in = o.lattice.stand_in.filter(|_| !o.beams.is_empty());
        let mut out = vec![];
        for (r, v) in ranges {
            let (a, b) = r.map_or((0, o.t.len()), |(a, b)| (a.min(o.t.len()), b.min(o.t.len())));
            if a >= b { continue }
            if v.cuts { self.k.note("boolean", "") }
            let name = if v.name.is_empty() || part.is_some() { o.name.clone() } else { v.name.clone() };
            let m = self.surface(path, &o, a..b, &v, &name);
            out.push((v.name, m, v.helper || o.hidden));
        }
        if !o.beams.is_empty() {
            if o.lattice.cut { self.k.note("boolean", "") }
            let m = match stand_in {
                Some(s) => self.meshes(path, s, 0, None).into_iter().find_map(|m| m.1),
                None => { self.k.note("approx", "Beam lattice"); let l = lattice(&o); let look = look(&self.models[path], o.pid, o.index, 0); let g = match look { Some(l) => self.material(&l, path), None => self.k.grey() }; self.k.mesh(&o.name, l, &[g]) }
            };
            out.push((String::new(), m, o.hidden));
        }
        // The same data may be asked for again with another filament.
        if let Some(m) = self.models.get_mut(path) { std::mem::swap(m.objects.entry(id).or_default(), &mut o) }
        self.made.insert(key, out.clone());
        out
    }

    fn surface(&mut self, path: &str, o: &Object, range: std::ops::Range<usize>, v: &Volume, name: &str) -> Option<usize> {
        let mut m = PMesh::default();
        let mut slots: Vec<usize> = vec![];
        let mut slot_of: HashMap<usize, u16> = HashMap::new();
        let mut slot = |g: usize, slots: &mut Vec<usize>| *slot_of.entry(g).or_insert_with(|| { slots.push(g); (slots.len() - 1).min(60000) as u16 });
        let own = self.slicer.on && !o.t[range.clone()].iter().any(|t| t.pid != 0) && o.pid == 0;
        let nv = o.v.len() as u32;
        let good = |t: &Tri| t.v.iter().all(|i| *i < nv) && t.v[0] != t.v[1] && t.v[1] != t.v[2] && t.v[0] != t.v[2];

        if own {
            let base = self.filament(v.extruder);
            let mut mids: HashMap<(u32, u32), u32> = HashMap::new();
            let (mut pts, mut leaves) = (o.v.clone(), vec![]);
            for i in range {
                let t = &o.t[i];
                if !good(t) { continue }
                let n = leaves.len();
                let ok = o.paint.get(&(i as u32)).map(|c| {
                    let mut mid = |a: u32, b: u32| *mids.entry((a.min(b), a.max(b))).or_insert_with(|| { pts.push(mul(add(pts[a as usize], pts[b as usize]), 0.5)); pts.len() as u32 - 1 });
                    Brush { code: c, at: c.len() }.paint(t.v, &mut mid, &mut leaves, 0)
                });
                if !matches!(ok, Some(Some(()))) { leaves.truncate(n); leaves.push((t.v, 0)) }
            }
            if !mids.is_empty() { let old = std::mem::take(&mut leaves); for (t, s) in old { close(t, s, &mids, &mut leaves) } }
            let mut of: HashMap<u32, u16> = HashMap::new();
            for (t, s) in leaves {
                let g = match of.get(&s) { Some(g) => *g, None => { let g = if s == 0 { base } else { self.filament(s) }; let g = slot(g, &mut slots); of.insert(s, g); g } };
                m.push(&t, 0, g);
            }
            m.v = pts;
            return self.k.mesh(name, m, &slots);
        }

        // Looks are shared by many triangles.
        let mut seen: HashMap<(u32, u32), Option<Look>> = HashMap::new();
        let model = &self.models[path];
        let mut get = |pid: u32, i: u32| seen.entry((pid, i)).or_insert_with(|| look(model, pid, i, 0)).clone();
        let mut faces: Vec<([u32; 3], [Option<Look>; 3])> = vec![];
        let (mut blends, mut plain) = (false, std::collections::HashSet::new());
        for t in &o.t[range] {
            if !good(t) { continue }
            let pid = if t.pid != 0 { t.pid } else { o.pid };
            let l = if pid == 0 { [None, None, None] } else if t.p[0] == u32::MAX { let l = get(o.pid, o.index); [l.clone(), l.clone(), l] } else {
                let (b, c) = if t.p[1] == u32::MAX || t.p[2] == u32::MAX { (t.p[0], t.p[0]) } else { (t.p[1], t.p[2]) };
                [get(pid, t.p[0]), get(pid, b), get(pid, c)]
            };
            if let [Some(a), Some(b), Some(c)] = &l { if a.c != b.c || a.c != c.c { blends = true } else if a.name.is_empty() && a.tex.is_none() && plain.len() <= 64 { plain.insert(a.c.map(|c| (c * 1000.) as i32)); } }
            faces.push((t.v, l));
        }
        if faces.iter().any(|f| f.1.iter().flatten().any(|l| l.lost)) { self.k.note("approx", "Multiproperties") }
        // Too many colours for a material each: they go on the vertices.
        let spread = plain.len() > 64;
        let coloured = blends || spread;
        let textured = faces.iter().any(|f| f.1.iter().flatten().any(|l| l.tex.is_some()));
        let (mut col, mut uv) = (MapCh::default(), MapCh::default());
        let mut last: Option<(Look, u16)> = None;
        for (f, l) in faces {
            let varies = matches!(&l, [Some(a), Some(b), Some(c)] if a.c != b.c || a.c != c.c || (spread && a.name.is_empty() && a.tex.is_none()));
            let key = l[0].clone().map(|mut k| { if varies { k.c = [1.; 4] } if let Some(t) = &mut k.tex { t.1 = [0.; 2] } k });
            let g = match (&key, &last) { (Some(k), Some((q, g))) if k == q => *g, _ => { let g = match &key { Some(k) => self.material(k, path), None => self.k.grey() }; let g = slot(g, &mut slots); if let Some(k) = key { last = Some((k, g)) } g } };
            m.push(&f, 0, g);
            if coloured { for l in &l { col.loops.push(col.tv.len() as u32); col.tv.push(match l { Some(l) if varies => [l.c[0] as f32, l.c[1] as f32, l.c[2] as f32], _ => [1.; 3] }) } }
            if textured { for l in &l { uv.loops.push(uv.tv.len() as u32); let t = l.as_ref().and_then(|l| l.tex).map_or([0.; 2], |t| t.1); uv.tv.push([t[0], t[1], 0.]) } }
        }
        if coloured { m.maps.insert(0, col); self.white = true }
        if textured { m.maps.insert(1, uv); }
        m.v = o.v.clone();
        self.k.mesh(name, m, &slots)
    }

    fn place(&mut self, path: &str, i: &Item, parent: Option<usize>, top: u32, deep: usize) {
        let path = i.path.as_ref().map_or(path.to_string(), |p| key(p));
        self.nodes += 1;
        if deep > 32 || self.nodes > 200_000 { return }
        let Some(o) = self.models.get(&path).and_then(|m| m.objects.get(&i.id)) else { return };
        let first = deep == 0;
        let top = if first && path == self.root { i.id } else { top };
        let set = self.slicer.objects.get(&top);
        let part = if first { None } else { set.and_then(|s| s.2.iter().find(|v| v.id == i.id && v.range.is_none()).map(|v| Volume { extruder: if v.extruder > 0 { v.extruder } else { s.1 }, ..v.clone() }).or(Some(Volume { extruder: s.1, ..Default::default() }))) };
        let names = [part.as_ref().map(|p| p.name.clone()), if first { set.map(|s| s.0.clone()) } else { None }, Some(o.name.clone()), Some(i.name.clone())];
        let name = names.into_iter().flatten().find(|n| !n.is_empty()).unwrap_or(format!("Object {}", i.id));
        let (helper, cuts) = part.as_ref().map_or((false, false), |p| (p.helper, p.cuts));
        if cuts { self.k.note("boolean", "") }
        let kids: Vec<Item> = o.parts.iter().map(|p| Item { path: p.path.clone(), id: p.id, m: p.m, name: p.name.clone() }).collect();
        let mut made = self.meshes(&path, i.id, top, part.as_ref());
        let n = self.k.node(&name, parent, i.m, if made.len() == 1 { Kind::Mesh } else { Kind::Group }, "Object");
        if made.len() == 1 { let m = made.pop().unwrap(); self.k.s.nodes[n].mesh = m.1; self.k.s.nodes[n].hidden = m.2 || helper }
        for (q, m, hidden) in made { let q = if q.is_empty() { name.clone() } else { q }; let c = self.k.node(&q, Some(n), Mat::ID, Kind::Mesh, "Volume"); self.k.s.nodes[c].mesh = m; self.k.s.nodes[c].hidden = hidden || helper }
        for c in &kids { self.place(&path, c, Some(n), top, deep + 1) }
    }
}

/// The picture over the colour and the other pictures below it, when it has transparent parts.
fn flatten(d: &[u8], below: &[(Option<Rgba>, Option<Vec<u8>>)]) -> Option<Vec<u8>> {
    let top = crate::images::decode(d, "")?;
    if !top.color().has_alpha() { return None }
    let (w, h) = (top.width(), top.height());
    let mut o = image::RgbaImage::from_pixel(w, h, image::Rgba([153, 153, 153, 255]));
    let mut lay = |i: &image::RgbaImage| for (p, q) in o.pixels_mut().zip(i.pixels()) { let a = q[3] as f32 / 255.; for k in 0..3 { p[k] = (q[k] as f32 * a + p[k] as f32 * (1. - a)).round() as u8 } };
    for (c, i) in below {
        if let Some(c) = c { let v = |k: usize| (c[k].max(0.).powf(1. / 2.2) * 255.).round() as u8; lay(&image::RgbaImage::from_pixel(w, h, image::Rgba([v(0), v(1), v(2), 255]))) }
        if let Some(i) = i.as_ref().and_then(|d| crate::images::decode(d, "")) { let i = i.to_rgba8(); lay(&if i.dimensions() == (w, h) { i } else { image::imageops::resize(&i, w, h, image::imageops::FilterType::Triangle) }) }
    }
    lay(&top.to_rgba8());
    let mut b = std::io::Cursor::new(vec![]);
    image::DynamicImage::ImageRgba8(o).to_rgb8().write_to(&mut b, image::ImageFormat::Png).ok()?;
    Some(b.into_inner())
}

/// Beams as closed prisms, with balls where they meet.
fn lattice(o: &Object) -> PMesh {
    let mut m = PMesh::default();
    let n = match o.beams.len() { 0..=3000 => 12, 3001..=30000 => 8, _ => 5 };
    let mut ends: std::collections::BTreeMap<u32, f64> = Default::default();
    for (v, r) in &o.beams {
        let (Some(a), Some(b)) = (o.v.get(v[0] as usize), o.v.get(v[1] as usize)) else { continue };
        let d = sub(*b, *a);
        if len(d) < o.lattice.short.max(1e-12) || !(r[0] > 0. || r[1] > 0.) { continue }
        let z = norm(d);
        let x = norm(cross(z, if z[0].abs() < 0.8 { [1., 0., 0.] } else { [0., 1., 0.] }));
        let y = cross(z, x);
        let s = m.v.len() as u32;
        for (p, r) in [(a, r[0]), (b, r[1])] { for i in 0..n { let (q, w) = (i as f64 / n as f64 * std::f64::consts::TAU).sin_cos(); m.v.push(add(*p, add(mul(x, w * r), mul(y, q * r)))) } }
        let n = n as u32;
        for i in 0..n { let j = (i + 1) % n; m.push(&[s + i, s + j, s + n + j, s + n + i], 1, 0) }
        m.push(&(0..n).rev().map(|i| s + i).collect::<Vec<_>>(), 0, 0);
        m.push(&(0..n).map(|i| s + n + i).collect::<Vec<_>>(), 0, 0);
        for (v, r) in v.iter().zip(r) { let e = ends.entry(*v).or_insert(0.); if o.lattice.round { *e = e.max(*r) } if o.lattice.every { *e = e.max(o.lattice.ball) } }
    }
    for (v, r) in &o.balls { let e = ends.entry(*v).or_insert(0.); *e = e.max(*r) }
    let rings = (n / 2) as u32;
    let n = n as u32;
    for (v, r) in ends {
        let Some(c) = o.v.get(v as usize).filter(|_| r > 0.) else { continue };
        let s = m.v.len() as u32;
        m.v.push(add(*c, [0., 0., -r]));
        for i in 1..rings { let (h, w) = (i as f64 / rings as f64 * std::f64::consts::PI).sin_cos(); for j in 0..n { let (q, p) = (j as f64 / n as f64 * std::f64::consts::TAU).sin_cos(); m.v.push(add(*c, [h * p * r, h * q * r, -w * r])) } }
        m.v.push(add(*c, [0., 0., r]));
        let end = m.v.len() as u32 - 1;
        let at = |i: u32, j: u32| s + 1 + (i - 1) * n + j % n;
        for j in 0..n {
            m.push(&[s, at(1, j + 1), at(1, j)], 1, 0);
            for i in 1..rings - 1 { m.push(&[at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)], 1, 0) }
            m.push(&[end, at(rings - 1, j), at(rings - 1, j + 1)], 1, 0);
        }
    }
    m
}

/// A package with a 3D model in it.
pub fn is(d: &[u8]) -> bool {
    if !d.starts_with(b"PK\x03\x04") { return false }
    match Zip::open(d) { Some(z) => root(&z).is_some(), None => d.windows(12).any(|w| w.eq_ignore_ascii_case(b"3dmodel.mode")) }
}
fn root(z: &Zip) -> Option<String> {
    let mut to = None;
    if let Some(d) = z.read("_rels/.rels") {
        walk(&utf8(d), |t, _| if t.name == b"Relationship" && t.get("Type").is_some_and(|k| k.ends_with(b"/3dmodel")) && to.is_none() { to = t.text("Target") });
    }
    let has = |n: &String| z.names().any(|x| x == n);
    to.map(|t| key(&t)).filter(has).or_else(|| { let mut l: Vec<&str> = z.names().filter(|n| n.ends_with(".model")).collect(); l.sort_by_key(|n| (n.len(), n.to_string())); l.first().map(|n| n.to_string()) })
}

pub fn load(d: &[u8]) -> Result<Scene, String> {
    let bad = || "damaged".to_string();
    let z = Zip::open(d).ok_or_else(bad)?;
    let root = root(&z).ok_or_else(bad)?;
    let first = parse(&utf8(z.read(&root).ok_or_else(bad)?));
    let mut k = Maker::new("3mf");
    k.s.unit = Some(first.unit.ok_or_else(bad)?);
    if !first.app.is_empty() { k.s.saved_by.push(first.app.clone()) }
    let mut more: Vec<String> = first.needs.iter().map(|p| key(p)).collect();
    let mut models = HashMap::from([(root.clone(), first)]);
    while let Some(p) = more.pop() {
        if models.contains_key(&p) { continue }
        let m = match z.read(&p) { Some(d) => parse(&utf8(d)), None => { k.note("damaged", ""); Model::default() } };
        more.extend(m.needs.iter().map(|p| key(p)));
        models.insert(p, m);
    }
    let r = &models[&root];
    let copy = |i: &Item| Item { path: i.path.clone(), id: i.id, m: i.m, name: i.name.clone() };
    let mut items: Vec<Item> = r.items.iter().map(copy).collect();
    if !items.iter().any(|i| models.get(&i.path.as_ref().map_or(root.clone(), |p| key(p))).is_some_and(|m| m.objects.contains_key(&i.id))) {
        // Nothing marked for printing: show whatever is not part of something else.
        let used: std::collections::HashSet<u32> = r.objects.values().flat_map(|o| &o.parts).filter(|p| p.path.is_none()).map(|p| p.id).collect();
        items = r.order.iter().filter(|i| !used.contains(i)).map(|i| Item { path: None, id: *i, m: Mat::ID, name: String::new() }).collect();
    }
    let title = r.title.clone();
    let slicer = slicer(&z);
    let mut b = Build { z: &z, models, root: root.clone(), slicer, k, mats: HashMap::new(), made: HashMap::new(), white: false, nodes: 0 };
    // Nobody measures in microns: scale them to millimetres.
    if b.k.s.unit == Some(1e-6) { b.k.s.unit = Some(0.001); for i in &mut items { i.m = Mat::scale([0.001; 3]).mul(&i.m) } }
    for i in &items { b.place(&root, i, None, 0, 0) }
    let (mut k, white) = (b.k, b.white);
    if items.len() == 1 && !title.is_empty() { if let Some(n) = k.s.nodes.first_mut().filter(|n| n.name.starts_with("Object ")) { n.name = title } }
    k.s.colors = white;
    if white { for m in &mut k.s.meshes { let n = m.tri.pos.len(); m.tri.col.get_or_insert_with(|| vec![[1.; 3]; n]); } }
    k.done()
}
