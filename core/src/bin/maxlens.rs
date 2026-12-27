// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use maxcore::{chunk::*, scene::*};
fn dump(c: &Chunk, depth: usize, max: usize) {
    for k in c.kids() {
        let hex: String = k.data.iter().take(24).map(|b| format!("{b:02x} ")).collect();
        println!("{}{:04X} {} len={} {}", "  ".repeat(depth), k.id, if k.container { "[]" } else { "" }, k.data.len(), if k.container { String::new() } else { hex });
        if depth < max { dump(&k, depth + 1, max) }
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).map(|s| s.as_str()) == Some("convert") { return convert(&a[2..]) }
    let data = std::fs::read(&a[2]).unwrap();
    let raw = Raw::read(&data).unwrap();
    let g = Graph::new(&raw);
    match a[1].as_str() {
        "info" => {
            println!("streams {:?}\nsummary {:?}\nobjs {}", raw.streams, raw.summary.iter().take(60).collect::<Vec<_>>(), g.objs.len());
            let mut h = std::collections::BTreeMap::new();
            for i in 0..g.objs.len() { *h.entry((g.sup(i), g.id(i), g.class_name(i))).or_insert(0) += 1; }
            for ((s, i, n), c) in h { println!("{s:8x} {i:016x} {c:5} {n}"); }
        }
        "config" => for c in chunks(&raw.config) { println!("{:04X} {}", c.id, c.data.len()); dump(&c, 1, 5) },
        "obj" => { let i: usize = a[3].parse().unwrap(); println!("{} {:x} sup {:x} refs {:?}", g.class_name(i), g.id(i), g.sup(i), g.refs(i)); dump(&g.objs[i], 1, a.get(4).map(|s| s.parse().unwrap()).unwrap_or(6)); }
        "nodes" => for i in 0..g.objs.len() { if g.sup(i) == 1 {
            let o = g.rf(i, 1); let mut stack = vec![]; let mut c = o; let mut n = 0;
            while let Some(x) = c { n += 1; stack.push(format!("{}#{x}", g.class_name(x))); if matches!(g.objs[x].id, 0x2032|0x2033) && n < 9 { let r = g.refs(x); for m in &r[..r.len().saturating_sub(1)] { stack.push(m.map(|m| format!("+{}#{m}", g.class_name(m))).unwrap_or("-".into())) } c = r.last().copied().flatten() } else { c = None } }
            println!("#{i} {:?} parent={:?} {:?} mat={:?}", g.objs[i].first(0x962).map(|c| c.text()), g.objs[i].first(0x960).and_then(|c| c.u32()), stack, g.rf(i,3).map(|m| format!("{}#{m}", g.class_name(m))));
        } },
        _ => {}
    }
}

/// maxlens convert <in.max> <out dir> <formats,comma> [metres per unit]
fn convert(a: &[String]) {
    use maxcore::{build, export::*, locate};
    let t = std::time::Instant::now();
    let p = std::path::Path::new(&a[0]);
    let mut s = match build::load(&std::fs::read(p).unwrap()) { Ok(s) => s, Err(e) => { eprintln!("error: {e}"); std::process::exit(1) } };
    let t1 = t.elapsed();
    let n = locate::attach(&mut s, p, &[]);
    let o = Options { unit: a.get(3).and_then(|v| v.parse().ok()).unwrap_or(0.0254), ..Default::default() };
    let stem = p.file_stem().unwrap().to_string_lossy();
    let tris: usize = s.nodes.iter().filter_map(|n| n.mesh).map(|m| s.meshes[m].tri.tri_count()).sum();
    println!("{} v{} nodes {} meshes {} tris {} materials {} textures {}/{} parsed in {:?}", stem, s.version, s.nodes.len(), s.meshes.len(), tris, s.materials.len(), n, s.textures.len(), t1);
    let mut h = std::collections::BTreeMap::new();
    for n in &s.nodes { for i in &n.issues { *h.entry((i.code, i.what.clone())).or_insert(0) += 1 } }
    for ((c, w), n) in h { println!("   ! {c} {w} x{n}") }
    for f in a[2].split(',') {
        let t = std::time::Instant::now();
        match export(&s, f, &stem, &o) { Ok(l) => for (n, d) in l { let q = std::path::Path::new(&a[1]).join(n); std::fs::create_dir_all(q.parent().unwrap()).unwrap(); std::fs::write(&q, &d).unwrap(); if !q.to_string_lossy().contains("textures/") { println!("   {} {} KB {:?}", q.file_name().unwrap().to_string_lossy(), d.len() / 1024, t.elapsed()) } }, Err(e) => println!("   {f}: {e}") }
    }
}
