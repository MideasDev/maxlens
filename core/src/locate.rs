// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Find texture files on disk from the paths stored in a scene.
use crate::build::Scene;
use crate::export::base_name;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn index(dir: &Path, depth: usize, out: &mut HashMap<String, PathBuf>, budget: &mut usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut sub = vec![];
    for e in rd.flatten() {
        if *budget == 0 { return }
        *budget -= 1;
        let p = e.path();
        let n = e.file_name().to_string_lossy().to_lowercase();
        if n.starts_with('.') { continue }
        match e.file_type() { Ok(t) if t.is_dir() => sub.push(p), Ok(_) => { out.entry(n).or_insert(p); } _ => {} }
    }
    if depth > 0 { for s in sub { index(&s, depth - 1, out, budget) } }
}

/// Look next to the scene, in its subfolders, and in typical map folders one or two levels up.
pub fn textures(scene: &Path, extra: &[PathBuf], names: &[String]) -> Vec<Option<PathBuf>> {
    if names.is_empty() { return vec![] }
    let mut idx = HashMap::new();
    let mut budget = 40_000;
    let dir = scene.parent().unwrap_or(Path::new("."));
    for e in extra { index(e, 5, &mut idx, &mut budget) }
    index(dir, 4, &mut idx, &mut budget);
    for up in dir.ancestors().skip(1).take(2) {
        for m in ["maps", "Maps", "map", "textures", "Textures", "texturas", "Texturas", "mapas", "Mapas", "materials", "sceneassets/images", "images", "tex"] {
            let p = up.join(m);
            if p.is_dir() { index(&p, 3, &mut idx, &mut budget) }
        }
    }
    let nfc = |s: &str| s.to_lowercase();
    names.iter().map(|n| {
        let rel = n.replace('\\', "/");
        let direct = Path::new(&rel);
        if direct.is_absolute() && direct.is_file() { return Some(direct.to_path_buf()) }
        let parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty() && !p.ends_with(':') && *p != "." && *p != "..").collect();
        for k in 0..parts.len() {
            let tail: PathBuf = parts[k..].iter().collect();
            let p = dir.join(&tail);
            if p.is_file() { return Some(p) }
        }
        let b = nfc(base_name(n));
        if let Some(p) = idx.get(&b) { return Some(p.clone()) }
        // The same map saved in another format is better than none.
        let st = b.rsplit_once('.').map_or(b.as_str(), |x| x.0);
        ["jpg", "png", "jpeg", "tga", "tif", "bmp", "psd"].iter().find_map(|e| idx.get(&format!("{st}.{e}")).cloned())
    }).collect()
}

pub fn attach(s: &mut Scene, scene: &Path, extra: &[PathBuf]) -> usize {
    let found = textures(scene, extra, &s.textures);
    let mut n = 0;
    for (i, f) in found.into_iter().enumerate() { if s.images[i].is_some() { n += 1; continue } if let Some(b) = f.and_then(|f| std::fs::read(f).ok()) { s.images[i] = Some(b); n += 1 } }
    n
}

/// Contents of the files a scene refers to (`.mtl`, `.bin`), looked up next to it.
pub fn sides(scene: &Path, names: &[String]) -> Vec<(String, Vec<u8>)> {
    let dir = scene.parent().unwrap_or(Path::new("."));
    names.iter().filter_map(|n| {
        let rel = n.replace('\\', "/");
        let same = scene.with_extension(Path::new(&rel).extension().unwrap_or_default());
        let direct = [dir.join(&rel), dir.join(base_name(n)), same].into_iter().find(|p| p.is_file())?;
        Some((n.clone(), std::fs::read(direct).ok()?))
    }).collect()
}
