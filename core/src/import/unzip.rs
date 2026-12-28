// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Reads the files inside a ZIP package.
use std::collections::HashMap;
use std::io::Read;

struct Entry { method: u16, at: usize, packed: usize, size: usize }
pub struct Zip<'a> { d: &'a [u8], files: HashMap<String, Entry> }

/// Names inside a package do not depend on case, on a leading slash or on `%20` escapes.
pub fn key(name: &str) -> String {
    let b = name.as_bytes();
    let (mut o, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).filter(|_| b[i] == b'%').and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        o.push(match hex { Some(v) => { i += 2; v } None if b[i] == b'\\' => b'/', None => b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&o).trim_start_matches('/').to_lowercase()
}

impl<'a> Zip<'a> {
    pub fn open(d: &'a [u8]) -> Option<Zip<'a>> {
        let n16 = |o: usize| Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?) as usize);
        let n32 = |o: usize| Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?) as usize);
        let n64 = |o: usize| usize::try_from(u64::from_le_bytes(d.get(o..o.checked_add(8)?)?.try_into().ok()?)).ok();
        if !d.starts_with(b"PK") { return None }
        // The directory is at the end, before a comment of unknown length.
        let from = d.len().saturating_sub(65557);
        let end = from + d[from..].windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let (mut count, mut at) = (n16(end + 10)?, n32(end + 16)?);
        if at == 0xFFFFFFFF || count == 0xFFFF {
            if let Some(l) = end.checked_sub(20).filter(|l| d[*l..].starts_with(b"PK\x06\x07")) {
                let e = n64(l + 8)?;
                if d.get(e..e.checked_add(4)?)? != b"PK\x06\x06" { return None }
                count = n64(e + 32)?;
                at = n64(e + 48)?;
            }
        }
        let mut files = HashMap::new();
        for _ in 0..count {
            if d.get(at..at.checked_add(46)?)?.get(..4)? != b"PK\x01\x02" { break }
            let (nl, xl, cl) = (n16(at + 28)?, n16(at + 30)?, n16(at + 32)?);
            let name = d.get(at + 46..at + 46 + nl)?;
            let (mut packed, mut size, mut head) = (n32(at + 20)?, n32(at + 24)?, n32(at + 42)?);
            // Sizes over 4 GB go to an extra field, only those that do not fit.
            let (mut x, stop) = (at + 46 + nl, at + 46 + nl + xl);
            while x + 4 <= stop {
                let (id, len) = (n16(x)?, n16(x + 2)?);
                if id == 1 { let mut o = x + 4; for v in [&mut size, &mut packed, &mut head] { if *v == 0xFFFFFFFF { *v = n64(o)?; o += 8 } } }
                x += 4 + len;
            }
            if let (Some(a), Some(b)) = (n16(head.saturating_add(26)), n16(head.saturating_add(28))) { files.insert(key(&String::from_utf8_lossy(name)), Entry { method: n16(at + 10)? as u16, at: head + 30 + a + b, packed, size }); }
            at = stop + cl;
        }
        Some(Zip { d, files })
    }
    pub fn names(&self) -> impl Iterator<Item = &str> { self.files.keys().map(|k| k.as_str()) }
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let e = self.files.get(&key(name))?;
        let src = self.d.get(e.at..e.at.checked_add(e.packed)?.min(self.d.len()))?;
        match e.method {
            0 => Some(src.to_vec()),
            8 => {
                let top = (e.packed as u64).saturating_mul(1100).min(3 << 30);
                let mut o = Vec::with_capacity(e.size.min(e.packed.saturating_mul(32)).min(1 << 28));
                let r = flate2::read::DeflateDecoder::new(src).take(top).read_to_end(&mut o);
                (r.is_ok() || !o.is_empty()).then_some(o)
            }
            _ => None,
        }
    }
}
