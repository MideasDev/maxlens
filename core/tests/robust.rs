// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Damaged files must fail cleanly: no panics, hangs or runaway memory.
use maxcore::{export::*, import};
#[test]
fn damaged_files() {
    let Ok(dir) = std::env::var("MAXDIR") else { return };
    let limit: u64 = std::env::var("MAXN").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| ["max", "3ds", "fbx", "obj", "stl", "ply", "glb", "gltf", "3mf"].iter().any(|x| e.eq_ignore_ascii_case(x)))).collect();
    files.sort();
    std::panic::set_hook(Box::new(|_| {}));
    let bad = std::sync::Mutex::new(vec![]);
    std::thread::scope(|sc| for f in &files { let bad = &bad; sc.spawn(move || {
        let src = std::fs::read(f).unwrap();
        let mut r = 0x9E3779B97F4A7C15u64 ^ src.len() as u64;
        let mut rnd = move || { r ^= r << 13; r ^= r >> 7; r ^= r << 17; r };
        for k in 0..limit {
            let mut d = src.clone();
            if k % 4 == 0 { let n = rnd() as usize % d.len(); d.truncate(n) } else { for _ in 0..1 + rnd() % 200 { let i = rnd() as usize % d.len(); d[i] = rnd() as u8 } }
            let t = std::time::Instant::now();
            let o = std::panic::catch_unwind(|| { if let Ok(s) = import::load(&d, &import::Open { last: true, ..Default::default() }) { for x in ["glb", "fbx", "obj"] { let _ = export(&s, x, "t", &Options::default()); } } });
            if o.is_err() || t.elapsed().as_secs() > 5 { bad.lock().unwrap().push((f.clone(), k, o.err().and_then(|e| e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string()))), t.elapsed())) }
        }
    }); });
    let b = bad.into_inner().unwrap();
    for x in &b { println!("BAD {x:?}") }
    assert!(b.is_empty(), "{} failures", b.len());
}
