// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-FileCopyrightText: 2023-2026 Sebastian Schrand
// SPDX-FileCopyrightText: 2017-2022 Jens M. Plonka
// SPDX-FileCopyrightText: 2005-2018 Philippe Lagadec
// SPDX-FileCopyrightText: 2026 BlenderMax contributors
// SPDX-FileCopyrightText: 2026 FengLvv/io_scene_max contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Minimal, tolerant reader for OLE Compound Files (the `.max` container).
use std::collections::HashSet;

pub const MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const END: u32 = 0xFFFF_FFFA; // every value from here up is a special marker

pub struct Entry {
    pub name: String,
    pub kind: u8,
    start: u32,
    size: u64,
}

pub struct Ole<'a> {
    data: &'a [u8],
    sector: usize,
    mini_sector: usize,
    cutoff: u64,
    fat: Vec<u32>,
    minifat: Vec<u32>,
    ministream: Vec<u8>,
    pub entries: Vec<Entry>,
}

pub fn u16le(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(o..o.checked_add(2)?)?.try_into().ok()?))
}
pub fn u32le(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o.checked_add(4)?)?.try_into().ok()?))
}
pub fn i32le(d: &[u8], o: usize) -> Option<i32> {
    u32le(d, o).map(|v| v as i32)
}
pub fn f32le(d: &[u8], o: usize) -> Option<f32> {
    u32le(d, o).map(f32::from_bits)
}
pub fn u64le(d: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(o..o.checked_add(8)?)?.try_into().ok()?))
}

impl<'a> Ole<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self, String> {
        if data.len() < 512 || data[..8] != MAGIC {
            return Err("not-ole".into());
        }
        let major = u16le(data, 26).unwrap();
        let shift = u16le(data, 30).unwrap() as u32;
        let mini_shift = u16le(data, 32).unwrap() as u32;
        if !(7..=20).contains(&shift) || !(4..=12).contains(&mini_shift) {
            return Err("bad-header".into());
        }
        let sector = 1usize << shift;
        let mut ole = Ole {
            data,
            sector,
            mini_sector: 1 << mini_shift,
            cutoff: u32le(data, 56).unwrap() as u64,
            fat: vec![],
            minifat: vec![],
            ministream: vec![],
            entries: vec![],
        };
        // The FAT's own sectors: 109 in the header, the rest in the DIFAT chain.
        let mut fat_sectors: Vec<u32> = (0..109).filter_map(|i| u32le(data, 76 + i * 4)).collect();
        let mut dif = u32le(data, 68).unwrap();
        let mut seen = HashSet::new();
        while dif < END && seen.insert(dif) {
            let Some(s) = ole.sector_data(dif) else { break };
            let n = sector / 4 - 1;
            fat_sectors.extend((0..n).filter_map(|i| u32le(s, i * 4)));
            dif = u32le(s, n * 4).unwrap_or(u32::MAX);
        }
        for s in fat_sectors {
            if s >= END {
                continue;
            }
            match ole.sector_data(s) {
                Some(d) => {
                    let v: Vec<u32> = d.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
                    ole.fat.extend(v)
                }
                None => ole.fat.extend(std::iter::repeat(u32::MAX).take(sector / 4)),
            }
        }
        let dir = ole.chain(u32le(data, 48).unwrap(), None);
        for e in dir.chunks_exact(128) {
            let len = (u16le(e, 64).unwrap() as usize).min(64);
            let name = utf16(&e[..len.saturating_sub(2)]);
            let mut size = u64le(e, 120).unwrap();
            if major < 4 {
                size &= 0xFFFF_FFFF;
            }
            ole.entries.push(Entry { name, kind: e[66], start: u32le(e, 116).unwrap(), size });
        }
        let mf = ole.chain(u32le(data, 60).unwrap(), None);
        ole.minifat = mf.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        if let Some(root) = ole.entries.iter().find(|e| e.kind == 5) {
            ole.ministream = ole.chain(root.start, Some(root.size));
        }
        Ok(ole)
    }

    fn sector_data(&self, n: u32) -> Option<&'a [u8]> {
        // Sector 0 follows the header, which fills a whole sector in 4096-byte files.
        let start = (n as usize).checked_add(1)?.checked_mul(self.sector)?;
        if start >= self.data.len() {
            return None;
        }
        Some(&self.data[start..(start + self.sector).min(self.data.len())])
    }

    fn chain(&self, mut s: u32, size: Option<u64>) -> Vec<u8> {
        let limit = size.unwrap_or(u64::MAX).min(self.data.len() as u64) as usize;
        let mut out = Vec::with_capacity(if size.is_some() { limit } else { 0 });
        let mut steps = 0;
        while s < END && out.len() < limit && steps <= self.fat.len() {
            let Some(d) = self.sector_data(s) else { break };
            out.extend_from_slice(d);
            s = self.fat.get(s as usize).copied().unwrap_or(u32::MAX);
            steps += 1;
        }
        out.truncate(limit);
        out
    }

    pub fn stream(&self, name: &str) -> Option<Vec<u8>> {
        let e = self.entries.iter().find(|e| e.kind == 2 && e.name.eq_ignore_ascii_case(name))?;
        if e.size >= self.cutoff {
            return Some(self.chain(e.start, Some(e.size)));
        }
        let mut out = Vec::with_capacity(e.size as usize);
        let mut s = e.start;
        let mut steps = 0;
        while s < END && (out.len() as u64) < e.size && steps <= self.minifat.len() {
            let a = s as usize * self.mini_sector;
            let Some(d) = self.ministream.get(a..(a + self.mini_sector).min(self.ministream.len())) else { break };
            out.extend_from_slice(d);
            s = self.minifat.get(s as usize).copied().unwrap_or(u32::MAX);
            steps += 1;
        }
        out.truncate(e.size as usize);
        Some(out)
    }
}

pub fn utf16(b: &[u8]) -> String {
    let v: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&v).trim_end_matches('\0').to_string()
}
