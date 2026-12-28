// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Texture preparation: format conversion, alpha merge, bump to normal map, ORM packing.
use crate::build::Scene;
use crate::materials::*;
use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

pub struct Img { pub data: Vec<u8>, pub png: bool, pub alpha: bool }

#[derive(Default, Clone)]
pub struct Prepared { pub base: Option<Arc<Img>>, pub normal: Option<Arc<Img>>, pub orm: Option<Arc<Img>>, pub glow: Option<Arc<Img>>, pub has_alpha: bool }

#[derive(Default)]
pub struct Cache { map: HashMap<String, Option<Arc<Img>>> }

pub fn decode(d: &[u8], name: &str) -> Option<DynamicImage> {
    if d.starts_with(b"8BPS") { return psd(d) }
    let r = image::load_from_memory(d);
    r.or_else(|e| if name.to_ascii_lowercase().ends_with("tga") { image::load_from_memory_with_format(d, ImageFormat::Tga) } else { Err(e) }).ok()
}

/// Merged composite of an 8-bit RGB Photoshop file.
fn psd(d: &[u8]) -> Option<DynamicImage> {
    let b16 = |o: usize| Some(u16::from_be_bytes(d.get(o..o + 2)?.try_into().ok()?) as usize);
    let b32 = |o: usize| Some(u32::from_be_bytes(d.get(o..o + 4)?.try_into().ok()?) as usize);
    let (ch, h, w, depth, mode) = (b16(12)?, b32(14)?, b32(18)?, b16(22)?, b16(24)?);
    if depth != 8 || !(mode == 3 || mode == 1) || w * h == 0 || w * h > 1 << 28 { return None }
    let mut o = 26;
    for _ in 0..3 { o += 4 + b32(o)? }
    let comp = b16(o)?;
    o += 2;
    let mut pl = vec![0u8; ch.min(4) * w * h];
    if comp == 0 { let n = pl.len(); pl.copy_from_slice(d.get(o..o + n)?) } else if comp == 1 {
        let mut p = o + ch * h * 2;
        for r in 0..ch.min(4) * h {
            let n = b16(o + r * 2)?;
            let src = d.get(p..p + n)?;
            p += n;
            let row = &mut pl[r * w..(r + 1) * w];
            let (mut i, mut x) = (0, 0);
            while i < n && x < w {
                let c = src[i] as i8 as i32;
                i += 1;
                if c >= 0 { let k = (c as usize + 1).min(w - x).min(n - i); row[x..x + k].copy_from_slice(&src[i..i + k]); x += k; i += c as usize + 1 }
                else if c != -128 { let k = ((1 - c) as usize).min(w - x); let v = *src.get(i)?; row[x..x + k].fill(v); x += k; i += 1 }
            }
        }
    } else { return None }
    let at = |c: usize, i: usize| pl[if mode == 1 { 0 } else { c } * w * h + i];
    Some(DynamicImage::ImageRgb8(RgbImage::from_fn(w as u32, h as u32, |x, y| { let i = y as usize * w + x as usize; image::Rgb([at(0, i), at(1, i), at(2, i)]) })))
}

fn png(i: &DynamicImage) -> Option<Vec<u8>> {
    let mut o = Cursor::new(vec![]);
    i.write_to(&mut o, ImageFormat::Png).ok()?;
    Some(o.into_inner())
}

/// One channel of an image: see `TexRef::pick`.
fn grey(i: &DynamicImage, pick: u8) -> image::GrayImage {
    if pick == 0 { return i.to_luma8() }
    let c = i.to_rgba8();
    image::GrayImage::from_fn(c.width(), c.height(), |x, y| image::Luma([c.get_pixel(x, y)[pick as usize - 1]]))
}

fn native(d: &[u8]) -> Option<bool> { if d.starts_with(&[0x89, b'P', b'N', b'G']) { Some(true) } else if d.starts_with(&[0xFF, 0xD8]) { Some(false) } else { None } }

impl Scene {
    fn bytes(&self, t: &TexRef) -> Option<&[u8]> { self.images.get(t.tex)?.as_deref() }
    pub fn has_image(&self, t: &Option<TexRef>) -> bool { t.as_ref().is_some_and(|t| self.bytes(t).is_some()) }

    /// Colour factor to use, given which images are really available.
    pub fn factor(&self, m: &Material) -> [f64; 3] {
        let c = if m.base.is_some() && !self.has_image(&m.base) { m.plain } else { m.color };
        match &m.base { Some(t) if self.has_image(&m.base) => { let k = t.tint.unwrap_or([1.; 3]); [0, 1, 2].map(|i| (c[i] * k[i]).clamp(0., 1.)) } _ => c.map(|v| v.clamp(0., 1.)) }
    }

    pub fn prepare(&self, m: &Material, cache: &mut Cache) -> Prepared {
        let mut p = Prepared::default();
        let img = |t: &TexRef| self.bytes(t).and_then(|b| decode(b, &self.textures[t.tex]));
        if let Some(b) = m.base.as_ref().filter(|t| self.bytes(t).is_some()) {
            let al = m.alpha.as_ref().filter(|t| self.bytes(t).is_some_and(|b| t.pick != 4 || decode(b, &self.textures[t.tex]).is_some_and(|i| i.color().has_alpha())));
            let same = al.is_some_and(|a| a.tex == b.tex);
            let k = format!("b{}:{:?}", b.tex, al.map(|a| a.tex));
            p.base = cache.map.entry(k).or_insert_with(|| {
                let raw = self.bytes(b)?;
                match (al, native(raw)) {
                    (None, Some(png)) => Some(Img { data: raw.to_vec(), png, alpha: false }),
                    _ => {
                        let i = img(b)?;
                        let mut o: RgbaImage = i.to_rgba8();
                        if let Some(a) = al {
                            let mut a = img(a)?;
                            if same && a.color().has_alpha() { return Some(Arc::new(Img { data: png(&a)?, png: true, alpha: true })) }
                            if (a.width(), a.height()) != o.dimensions() { a = a.resize_exact(o.width(), o.height(), image::imageops::FilterType::Triangle) }
                            let a = grey(&a, al.unwrap().pick);
                            for (d, s) in o.pixels_mut().zip(a.pixels()) { d[3] = s[0] }
                            return Some(Arc::new(Img { data: png(&DynamicImage::ImageRgba8(o))?, png: true, alpha: true }));
                        }
                        Some(Img { data: png(&DynamicImage::ImageRgb8(i.to_rgb8()))?, png: true, alpha: false })
                    }
                }
            }.map(Arc::new)).clone();
            p.has_alpha = p.base.as_ref().is_some_and(|i| i.alpha);
        } else if let Some(a) = m.alpha.as_ref().filter(|t| self.bytes(t).is_some() && t.pick != 4) {
            // Only an opacity map: white image carrying the alpha.
            p.base = cache.map.entry(format!("a{}", a.tex)).or_insert_with(|| {
                let i = img(a)?.to_luma8();
                let o = RgbaImage::from_fn(i.width(), i.height(), |x, y| image::Rgba([255, 255, 255, i.get_pixel(x, y)[0]]));
                Some(Arc::new(Img { data: png(&DynamicImage::ImageRgba8(o))?, png: true, alpha: true }))
            }).clone();
            p.has_alpha = p.base.is_some();
        }
        let plain = |t: &Option<TexRef>, cache: &mut Cache| -> Option<Arc<Img>> {
            let t = t.as_ref()?;
            let b = self.bytes(t)?;
            cache.map.entry(format!("p{}", t.tex)).or_insert_with(|| match native(b) { Some(png) => Some(Arc::new(Img { data: b.to_vec(), png, alpha: false })), None => Some(Arc::new(Img { data: png(&DynamicImage::ImageRgb8(img(t)?.to_rgb8()))?, png: true, alpha: false })) }).clone()
        };
        p.normal = plain(&m.normal, cache);
        if p.normal.is_none() { if let Some(b) = m.bump.as_ref().filter(|t| self.bytes(t).is_some()) {
            p.normal = cache.map.entry(format!("n{}:{:.2}", b.tex, b.amount)).or_insert_with(|| {
                let i = img(b)?;
                let i = if i.width().max(i.height()) > 2048 { i.resize(2048, 2048, image::imageops::FilterType::Triangle) } else { i }.to_luma8();
                let (w, h) = i.dimensions();
                let k = b.amount as f32 * 2.;
                let g = |x: i32, y: i32| i.get_pixel(x.rem_euclid(w as i32) as u32, y.rem_euclid(h as i32) as u32)[0] as f32 / 255.;
                let o = RgbImage::from_fn(w, h, |x, y| {
                    let (x, y) = (x as i32, y as i32);
                    let n = [(g(x - 1, y) - g(x + 1, y)) * k, (g(x, y + 1) - g(x, y - 1)) * k, 1.];
                    let l = (n[0] * n[0] + n[1] * n[1] + 1.).sqrt();
                    image::Rgb(n.map(|c| ((c / l * 0.5 + 0.5) * 255.).round() as u8))
                });
                Some(Arc::new(Img { data: png(&DynamicImage::ImageRgb8(o))?, png: true, alpha: false }))
            }).clone();
        } }
        p.glow = plain(&m.glow, cache);
        if self.has_image(&m.rough) || self.has_image(&m.metal) {
            let id = |t: &Option<TexRef>, v: f64| t.as_ref().map(|t| (t.tex, t.pick, if t.pick > 0 { (v * 1000.) as i32 } else { 0 }));
            let k = format!("o{:?}{:?}", id(&m.rough, m.roughness), id(&m.metal, m.metallic));
            p.orm = cache.map.entry(k).or_insert_with(|| {
                let part = |t: &Option<TexRef>, v: f64| {
                    let t = t.as_ref()?;
                    let mut i = grey(&img(t)?, t.pick);
                    if t.pick > 0 && v < 0.999 { for p in i.pixels_mut() { p[0] = (p[0] as f64 * v.max(0.)).round() as u8 } }
                    Some(i)
                };
                let r = part(&m.rough, m.roughness);
                let mut t = part(&m.metal, m.metallic);
                let (w, h) = r.as_ref().or(t.as_ref())?.dimensions();
                if let Some(x) = &t { if x.dimensions() != (w, h) { t = Some(image::imageops::resize(x, w, h, image::imageops::FilterType::Triangle)) } }
                let o = RgbImage::from_fn(w, h, |x, y| image::Rgb([255, r.as_ref().map_or(255, |i| i.get_pixel(x, y)[0]), t.as_ref().map_or(255, |i| i.get_pixel(x, y)[0])]));
                Some(Arc::new(Img { data: png(&DynamicImage::ImageRgb8(o))?, png: true, alpha: false }))
            }).clone();
        }
        p
    }
}
