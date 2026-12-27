// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-FileCopyrightText: 2023-2026 Sebastian Schrand
// SPDX-FileCopyrightText: 2017-2022 Jens M. Plonka
// SPDX-FileCopyrightText: 2005-2018 Philippe Lagadec
// SPDX-FileCopyrightText: 2026 BlenderMax contributors
// SPDX-FileCopyrightText: 2026 FengLvv/io_scene_max contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Zero-copy view over the nested chunk stream used inside `.max` files.
use crate::ole::*;

#[derive(Clone, Copy)]
pub struct Chunk<'a> {
    pub id: u16,
    pub container: bool,
    pub data: &'a [u8],
}

pub struct Chunks<'a> {
    data: &'a [u8],
}

impl<'a> Iterator for Chunks<'a> {
    type Item = Chunk<'a>;
    fn next(&mut self) -> Option<Chunk<'a>> {
        let id = u16le(self.data, 0)?;
        let raw = i32le(self.data, 2)?;
        let (header, size, container) = if raw == 0 {
            let big = u64le(self.data, 6)?;
            (14, (big & (i64::MAX as u64)) as usize, big >> 63 == 1)
        } else {
            (6, (raw & i32::MAX) as usize, raw < 0)
        };
        if size < header {
            self.data = &[];
            return None;
        }
        let end = size.min(self.data.len());
        let c = Chunk { id, container, data: &self.data[header.min(end)..end] };
        self.data = &self.data[end..];
        Some(c)
    }
}

pub fn chunks(data: &[u8]) -> Chunks<'_> {
    Chunks { data }
}

impl<'a> Chunk<'a> {
    pub fn kids(&self) -> Chunks<'a> {
        Chunks { data: if self.container { self.data } else { &[] } }
    }
    pub fn first(&self, id: u16) -> Option<Chunk<'a>> {
        self.kids().find(|c| c.id == id)
    }
    pub fn path(&self, ids: &[u16]) -> Option<Chunk<'a>> {
        ids.iter().try_fold(*self, |c, id| c.first(*id))
    }
    pub fn u32(&self) -> Option<u32> {
        u32le(self.data, 0)
    }
    pub fn u32s(&self) -> Vec<u32> {
        self.data.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
    }
    pub fn f32s(&self) -> Vec<f32> {
        self.data.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect()
    }
    pub fn text(&self) -> String {
        utf16(self.data)
    }
}

/// Streams saved with "Compress on Save" are gzip/zlib wrapped.
pub fn inflate(data: Vec<u8>) -> Vec<u8> {
    use std::io::Read;
    if data.len() > 18 && data[0] == 0x1F && data[1] == 0x8B {
        let mut out = Vec::new();
        let _ = flate2::read::MultiGzDecoder::new(&data[..]).read_to_end(&mut out);
        if !out.is_empty() {
            return out;
        }
    }
    data
}
