// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Decoder for `EXT_meshopt_compression`, written from the public specification of the extension.

pub fn decode(d: &[u8], count: usize, stride: usize, mode: &str, filter: &str) -> Option<Vec<u8>> {
    let mut o = match mode {
        "ATTRIBUTES" => attributes(d, count, stride)?,
        "TRIANGLES" => pack(triangles(d, count)?, stride)?,
        "INDICES" => pack(sequence(d, count)?, stride)?,
        _ => return None,
    };
    match (filter, stride) {
        ("NONE", _) => {}
        ("OCTAHEDRAL", 4) => for c in o.chunks_exact_mut(4) { let v = octahedral([c[0] as i8 as f32, c[1] as i8 as f32, c[2] as i8 as f32], 127.); for k in 0..3 { c[k] = v[k] as i8 as u8 } },
        ("OCTAHEDRAL", 8) => for c in o.chunks_exact_mut(8) { let g = |k: usize| i16::from_le_bytes([c[k * 2], c[k * 2 + 1]]) as f32; let v = octahedral([g(0), g(1), g(2)], 32767.); for k in 0..3 { c[k * 2..k * 2 + 2].copy_from_slice(&(v[k] as i16).to_le_bytes()) } },
        ("QUATERNION", 8) => for c in o.chunks_exact_mut(8) {
            let g = |k: usize| i16::from_le_bytes([c[k * 2], c[k * 2 + 1]]);
            let s = std::f32::consts::FRAC_1_SQRT_2 / (g(3) | 3) as f32;
            let (x, y, z) = (g(0) as f32 * s, g(1) as f32 * s, g(2) as f32 * s);
            let w = (1. - x * x - y * y - z * z).max(0.).sqrt();
            let q = (g(3) & 3) as usize;
            for (k, v) in [(q + 1, x), (q + 2, y), (q + 3, z), (q, w)] { let k = k % 4 * 2; c[k..k + 2].copy_from_slice(&((v * 32767.).round() as i16).to_le_bytes()) }
        },
        ("EXPONENTIAL", s) if s % 4 == 0 => for c in o.chunks_exact_mut(4) { let v = i32::from_le_bytes([c[0], c[1], c[2], c[3]]); let f = ((v << 8) >> 8) as f64 * 2f64.powi(v >> 24); c.copy_from_slice(&(f as f32).to_le_bytes()) },
        _ => return None,
    }
    Some(o)
}

fn octahedral(v: [f32; 3], max: f32) -> [f32; 3] {
    let [x, y, one] = v;
    let z = one - x.abs() - y.abs();
    let t = z.min(0.);
    let (x, y) = (x + if x >= 0. { t } else { -t }, y + if y >= 0. { t } else { -t });
    let l = (x * x + y * y + z * z).sqrt();
    let s = if l > 0. { max / l } else { 0. };
    [x, y, z].map(|c| (c * s).round())
}

fn pack(v: Vec<u32>, stride: usize) -> Option<Vec<u8>> { match stride { 2 => Some(v.iter().flat_map(|i| (*i as u16).to_le_bytes()).collect()), 4 => Some(v.iter().flat_map(|i| i.to_le_bytes()).collect()), _ => None } }

fn attributes(d: &[u8], count: usize, stride: usize) -> Option<Vec<u8>> {
    if *d.first()? != 0xA0 || stride == 0 || stride > 256 || stride % 4 != 0 { return None }
    let tail = stride.max(32);
    let end = d.len().checked_sub(tail)?;
    let mut last = d[d.len() - stride..].to_vec();
    let mut out = vec![0u8; count.checked_mul(stride)?];
    let block = ((8192 / stride) & !15).min(256);
    let (mut at, mut first) = (1, 0);
    while first < count {
        let n = block.min(count - first);
        let groups = n.div_ceil(16);
        for b in 0..stride {
            let head = d.get(at..at + groups.div_ceil(4)).filter(|_| at + groups.div_ceil(4) <= end)?;
            at += head.len();
            let mut v = last[b];
            for g in 0..groups {
                let mut raw = [0u8; 16];
                let bits = match head[g / 4] >> (g % 4 * 2) & 3 { 0 => 0, 1 => 2, 2 => 4, _ => 8 };
                if bits == 8 { raw.copy_from_slice(d.get(at..at + 16)?); at += 16 } else if bits > 0 {
                    let small = d.get(at..at + bits * 2)?;
                    at += bits * 2;
                    let (per, top) = (8 / bits, (1u8 << bits) - 1);
                    for (i, r) in raw.iter_mut().enumerate() {
                        let x = small[i / per] >> (8 - bits - i % per * bits) & top;
                        // The largest value means that the real one follows as a full byte.
                        *r = if x == top { at += 1; *d.get(at - 1)? } else { x };
                    }
                }
                for (i, r) in raw.iter().enumerate() {
                    let k = first + g * 16 + i;
                    if k >= first + n { break }
                    v = v.wrapping_add(if r & 1 != 0 { !(r >> 1) } else { r >> 1 });
                    out[k * stride + b] = v;
                }
            }
            last[b] = v;
        }
        if at > end { return None }
        first += n;
    }
    Some(out)
}

fn varint(d: &[u8], at: &mut usize) -> Option<u32> {
    let (mut v, mut s) = (0u32, 0);
    loop {
        let b = *d.get(*at)?;
        *at += 1;
        v |= ((b & 127) as u32).checked_shl(s).unwrap_or(0);
        s += 7;
        if b < 128 { return Some(v) }
        if s > 28 { return Some(v) }
    }
}
fn zigzag(v: u32) -> u32 { (v >> 1) ^ (v & 1).wrapping_neg() }

fn triangles(d: &[u8], count: usize) -> Option<Vec<u32>> {
    let version = match *d.first()? { 0xE0 => 0, 0xE1 => 1, _ => return None };
    if count % 3 != 0 { return None }
    let n = count / 3;
    let end = d.len().checked_sub(16)?;
    let (codes, aux) = (d.get(1..n.checked_add(1)?)?, &d[end..]);
    if n + 1 > end { return None }
    let mut at = n + 1;
    let (mut edges, mut verts) = ([[u32::MAX; 2]; 16], [u32::MAX; 16]);
    let (mut eo, mut vo) = (0usize, 0usize);
    let (mut next, mut last) = (0u32, 0u32);
    let near = if version >= 1 { 13 } else { 15 };
    let mut out = Vec::with_capacity(count);
    let d = &d[..end];
    for code in codes {
        let (hi, lo) = ((code >> 4) as usize, (code & 15) as usize);
        if hi < 15 {
            let [a, b] = edges[eo.wrapping_sub(1 + hi) & 15];
            let c;
            if lo < near {
                c = if lo == 0 { next } else { verts[vo.wrapping_sub(1 + lo) & 15] };
                if lo == 0 { next = next.wrapping_add(1); verts[vo & 15] = c; vo += 1 }
            } else {
                last = match lo { 13 => last.wrapping_sub(1), 14 => last.wrapping_add(1), _ => last.wrapping_add(zigzag(varint(d, &mut at)?)) };
                c = last;
                verts[vo & 15] = c;
                vo += 1;
            }
            out.extend([a, b, c]);
            edges[eo & 15] = [c, b];
            edges[(eo + 1) & 15] = [a, c];
            eo += 2;
            continue;
        }
        let x = if *code < 0xFE { aux[lo] } else { at += 1; *d.get(at - 1)? };
        let (fa, fb, fc) = (if *code == 0xFF { 15 } else { 0 }, (x >> 4) as usize, (x & 15) as usize);
        if *code >= 0xFE && x == 0 { next = 0 }
        let mut fresh = |f: usize| if f == 0 { next = next.wrapping_add(1); next.wrapping_sub(1) } else { 0 };
        let mut a = fresh(fa);
        let look = { let v = verts; let o = vo; move |f: usize| v[o.wrapping_sub(f) & 15] };
        let mut b = if fb == 0 { fresh(0) } else { look(fb) };
        let mut c = if fc == 0 { fresh(0) } else { look(fc) };
        if *code >= 0xFE {
            for (f, v) in [(fa, &mut a), (fb, &mut b), (fc, &mut c)] { if f == 15 { last = last.wrapping_add(zigzag(varint(d, &mut at)?)); *v = last } }
        }
        out.extend([a, b, c]);
        let full = *code >= 0xFE;
        let mut push = |v: u32, really: bool| if really { verts[vo & 15] = v; vo += 1 };
        push(a, true);
        push(b, fb == 0 || (full && fb == 15));
        push(c, fc == 0 || (full && fc == 15));
        for e in [[b, a], [c, b], [a, c]] { edges[eo & 15] = e; eo += 1 }
    }
    Some(out)
}

fn sequence(d: &[u8], count: usize) -> Option<Vec<u32>> {
    if d.first()? & 0xF0 != 0xD0 { return None }
    let end = d.len().checked_sub(4)?;
    let (mut at, mut last, d) = (1, [0u32; 2], &d[..end]);
    let mut out = vec![];
    for _ in 0..count {
        let v = varint(d, &mut at)?;
        let k = (v & 1) as usize;
        last[k] = last[k].wrapping_add(zigzag(v >> 1));
        out.push(last[k]);
    }
    Some(out)
}
