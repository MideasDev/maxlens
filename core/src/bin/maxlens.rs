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
    if a.get(1).map(|s| s.as_str()) == Some("measure") { return measure() }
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

fn open(p: &std::path::Path) -> Result<maxcore::build::Scene, String> {
    use maxcore::{import, locate};
    let d = std::fs::read(p).map_err(|e| e.to_string())?;
    let s = import::load(&d, &Default::default())?;
    if s.needs.is_empty() { return Ok(s) }
    import::load(&d, &import::Open { side: locate::sides(p, &s.needs).into_iter().collect(), y_up: None, last: true })
}

/// Reads paths from standard input and prints what each file contains, one JSON object per line. Used to compare formats.
fn measure() {
    use maxcore::{export::json_str, locate, math::*};
    let files: Vec<String> = std::io::stdin().lines().map_while(Result::ok).filter(|l| !l.is_empty()).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| for _ in 0..6 { sc.spawn(|| while let Some(f) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
        let t = std::time::Instant::now();
        let p = std::path::Path::new(f);
        let r = std::panic::catch_unwind(|| open(p)).unwrap_or(Err("panic".into()));
        let mut s = match r { Ok(s) => s, Err(e) => { println!("{{\"file\":{},\"error\":{}}}", json_str(f), json_str(&e)); continue } };
        let ms = t.elapsed().as_millis();
        let found = locate::attach(&mut s, p, &[]);
        let u = s.unit.unwrap_or(if s.format == "3ds" { 0.0254 } else { 1. });
        let (mut lo, mut hi, mut area, mut tris, mut out, mut objs) = ([f64::MAX; 3], [f64::MIN; 3], 0., 0, 0, 0);
        for n in s.nodes.iter().filter(|n| !n.hidden) { if let Some(m) = n.mesh { objs += 1; let m = &s.meshes[m].tri; let nm = n.world.normals(); let w = Mat::scale([u; 3]).mul(&n.world); for t in m.groups.iter().flat_map(|g| g.idx.chunks_exact(3)) {
            let q = [t[0], t[1], t[2]].map(|i| w.pt(m.pos[i as usize].map(|c| c as f64)));
            for p in q { for c in 0..3 { lo[c] = lo[c].min(p[c]); hi[c] = hi[c].max(p[c]) } }
            let x = mul(cross(sub(q[1], q[0]), sub(q[2], q[0])), if w.det() < 0. { -0.5 } else { 0.5 });
            area += len(x);
            // How much of the surface has normals pointing away from its winding.
            let v = t.iter().fold([0.; 3], |a, i| add(a, nm.dir(m.nrm[*i as usize].map(|c| c as f64))));
            let side = len(sub(q[1], q[0])).max(len(sub(q[2], q[0])));
            // Slivers have no reliable direction.
            if len(x) > 1e-5 * side * side && dot(v, x) < -0.05 * len(v) * len(x) { out += 1 }
            tris += 1;
        } } }
        let f3 = |v: V3| format!("[{:.5},{:.5},{:.5}]", v[0], v[1], v[2]);
        println!("{{\"file\":{},\"format\":\"{}\",\"objects\":{objs},\"tris\":{tris},\"lo\":{},\"hi\":{},\"area\":{area:.6},\"inverted\":{out},\"materials\":{},\"textures\":{},\"found\":{found},\"uv\":{},\"ms\":{ms},\"issues\":[{}]}}", json_str(f), s.format, f3(lo), f3(hi), s.materials.len(), s.textures.len(), s.meshes.iter().any(|m| m.tri.uv.is_some()), s.issues.iter().chain(s.nodes.iter().flat_map(|n| &n.issues)).map(|i| json_str(&format!("{}:{}", i.code, i.what))).collect::<Vec<_>>().join(","));
    }); });
}

/// maxlens convert <in> <out dir> <formats,comma> [metres per unit] [metres per unit of OBJ and PLY]
fn convert(a: &[String]) {
    use maxcore::{export::*, locate};
    let t = std::time::Instant::now();
    let p = std::path::Path::new(&a[0]);
    let mut s = match open(p) { Ok(s) => s, Err(e) => { eprintln!("error: {e}"); std::process::exit(1) } };
    let t1 = t.elapsed();
    let n = locate::attach(&mut s, p, &[]);
    let o = Options { unit: a.get(3).and_then(|v| v.parse().ok()).or(s.unit).unwrap_or(if matches!(s.format, "max" | "3ds") { 0.0254 } else { 1. }), flat: a.get(4).and_then(|v| v.parse().ok()), ..Default::default() };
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
