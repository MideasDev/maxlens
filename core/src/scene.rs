// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-FileCopyrightText: 2023-2026 Sebastian Schrand
// SPDX-FileCopyrightText: 2017-2022 Jens M. Plonka
// SPDX-FileCopyrightText: 2005-2018 Philippe Lagadec
// SPDX-FileCopyrightText: 2026 BlenderMax contributors
// SPDX-FileCopyrightText: 2026 FengLvv/io_scene_max contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Object graph: class directory, references and the `Scene` stream.
use crate::chunk::*;
use crate::ole::*;
use std::collections::HashMap;

#[derive(Clone, Default, Debug)]
pub struct Class {
    pub name: String,
    pub id: u64,
    pub sup: u32,
    pub dll: u32,
}

pub struct Raw {
    pub scene: Vec<u8>,
    pub classes: Vec<Class>,
    pub dlls: Vec<(String, String)>,
    pub assets: HashMap<[u8; 16], String>,
    pub streams: Vec<String>,
    pub config: Vec<u8>,
    pub summary: Vec<String>,
}

impl Raw {
    pub fn read(data: &[u8]) -> Result<Raw, String> {
        let ole = Ole::open(data)?;
        let get = |n: &str| ole.stream(n).map(inflate);
        let scene = get("Scene").ok_or("no-scene")?;
        let dir = ["ClassDirectory3", "ClassDirectory2", "ClassDirectory"].iter().find_map(|n| get(n)).ok_or("no-classes")?;
        let classes = chunks(&dir)
            .map(|c| {
                let mut k = Class::default();
                if let Some(n) = c.first(0x2042) {
                    k.name = n.text();
                }
                if let Some(h) = c.first(0x2060) {
                    k.dll = u32le(h.data, 0).unwrap_or(u32::MAX);
                    k.id = u64le(h.data, 4).unwrap_or(0);
                    k.sup = u32le(h.data, 12).unwrap_or(0);
                }
                k
            })
            .collect();
        let dlls = get("DllDirectory").unwrap_or_default();
        let dlls = chunks(&dlls)
            .filter(|c| c.id == 0x2038)
            .map(|c| {
                let t = |id| c.first(id).map(|x| x.text()).unwrap_or_default();
                (t(0x2037), t(0x2039))
            })
            .collect();
        let mut assets = HashMap::new();
        for v in [3usize, 2] {
            if let Some(d) = get(&format!("FileAssetMetaData{v}")) {
                read_assets(&d, v, &mut assets);
                break;
            }
        }
        let summary = ["\u{5}SummaryInformation", "\u{5}DocumentSummaryInformation"]
            .iter()
            .filter_map(|n| ole.stream(n))
            .flat_map(|d| property_strings(&d))
            .collect();
        Ok(Raw {
            scene,
            classes,
            dlls,
            assets,
            summary,
            config: get("Config").unwrap_or_default(),
            streams: ole.entries.iter().filter(|e| e.kind == 2).map(|e| e.name.clone()).collect(),
        })
    }
}

fn read_assets(d: &[u8], fields: usize, out: &mut HashMap<[u8; 16], String>) {
    let mut o = 0;
    while let Some(id) = d.get(o..o + 16) {
        o += 16;
        let mut v = vec![];
        for _ in 0..fields {
            let Some(n) = u32le(d, o) else { return };
            o += 4;
            let Some(s) = (n as usize).checked_mul(2).and_then(|l| d.get(o..o.checked_add(l)?)) else { return };
            v.push(utf16(s));
            o += s.len() + 2;
        }
        let p = if v[1].is_empty() { v.pop().unwrap() } else { v.swap_remove(1) };
        out.insert(id.try_into().unwrap(), p);
    }
}

/// Strings of an OLE property set, enough to find "3ds Max Version: …".
fn property_strings(d: &[u8]) -> Vec<String> {
    let mut out = vec![];
    let sections = u32le(d, 24).unwrap_or(0).min(4) as usize;
    for s in 0..sections {
        let Some(base) = u32le(d, 28 + s * 20 + 16).map(|v| v as usize) else { continue };
        let count = u32le(d, base + 4).unwrap_or(0).min(256) as usize;
        for i in 0..count {
            let Some(off) = u32le(d, base + 8 + i * 8 + 4) else { break };
            let mut o = base + off as usize;
            let Some(kind) = u32le(d, o) else { continue };
            o += 4;
            // 0x1E ANSI, 0x1F UTF-16, 0x101E/0x101F vectors, 0x100C heading pairs (variants)
            let mut one = |k: u32, o: &mut usize| -> Option<()> {
                let n = u32le(d, *o)? as usize;
                *o += 4;
                let len = if k & 0xFF == 0x1F { n.checked_mul(2)? } else { n };
                let b = d.get(*o..o.checked_add(len)?)?;
                let t = if k & 0xFF == 0x1F { utf16(b) } else { ansi(b) };
                *o += if k == 0x1F { (len + 3) & !3 } else { len };
                if !t.trim().is_empty() {
                    out.push(t.trim().to_string());
                }
                Some(())
            };
            match kind {
                0x1E | 0x1F => {
                    one(kind, &mut o);
                }
                0x101E | 0x101F => {
                    let n = u32le(d, o).unwrap_or(0).min(10_000);
                    o += 4;
                    for _ in 0..n {
                        if one(kind, &mut o).is_none() {
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    out
}

pub fn ansi(b: &[u8]) -> String {
    let b = b.split(|c| *c == 0).next().unwrap_or(&[]);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|c| *c as char).collect(),
    }
}

/// The parsed scene: a flat list of objects that point at each other by index.
pub struct Graph<'a> {
    pub raw: &'a Raw,
    pub objs: Vec<Chunk<'a>>,
}

impl<'a> Graph<'a> {
    pub fn new(raw: &'a Raw) -> Self {
        let objs = chunks(&raw.scene).next().map(|root| root.kids().collect()).unwrap_or_default();
        Graph { raw, objs }
    }
    pub fn class(&self, i: usize) -> Option<&'a Class> {
        self.raw.classes.get(self.objs.get(i)?.id as usize)
    }
    pub fn id(&self, i: usize) -> u64 {
        self.class(i).map(|c| c.id).unwrap_or_else(|| self.objs.get(i).map(|c| c.id as u64).unwrap_or(0))
    }
    pub fn sup(&self, i: usize) -> u32 {
        self.class(i).map(|c| c.sup).unwrap_or(0)
    }
    pub fn class_name(&self, i: usize) -> String {
        self.class(i).map(|c| c.name.clone()).unwrap_or_else(|| format!("{:04X}", self.objs[i].id))
    }
    /// References in slot order; empty slots stay `None`. Handles both encodings.
    pub fn refs(&self, i: usize) -> Vec<Option<usize>> {
        let Some(c) = self.objs.get(i) else { return vec![] };
        let ok = |v: u32| if (v as usize) < self.objs.len() { Some(v as usize) } else { None };
        for k in c.kids() {
            if k.id == 0x2034 {
                return k.u32s().into_iter().map(ok).collect();
            }
            if k.id == 0x2035 {
                let v = k.u32s();
                let mut out = vec![];
                for p in v.get(1..).unwrap_or(&[]).chunks_exact(2) {
                    let key = p[0] as usize;
                    if key > 1_000_000 {
                        continue;
                    }
                    if out.len() <= key {
                        out.resize(key + 1, None);
                    }
                    out[key] = ok(p[1]);
                }
                return out;
            }
        }
        vec![]
    }
    pub fn rf(&self, i: usize, slot: usize) -> Option<usize> {
        self.refs(i).get(slot).copied().flatten()
    }
}
