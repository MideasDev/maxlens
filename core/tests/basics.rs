// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Checks that need no `.max` file.
use maxcore::{build, build::*, chunk::*, csg, export::*, materials::Material, math::*, mesh::*, modifiers, prims, splines};

fn volume(m: &PMesh) -> f64 {
    let mut t = vec![];
    (0..m.nf()).map(|f| {
        m.tris(f, &mut t);
        let l = m.face(f);
        t.iter().map(|c| { let p = c.map(|i| m.v[l[i as usize] as usize]); dot(p[0], cross(p[1], p[2])) / 6. }).sum::<f64>()
    }).sum()
}

#[test]
fn boxes_face_outwards() {
    assert!((volume(&prims::box_mesh(2., 3., 4., 2, 1, 3)) - 24.).abs() < 1e-9);
    assert!((volume(&prims::box_mesh(2., 3., -4., 1, 1, 1)) - 24.).abs() < 1e-9, "a negative height must not turn the box inside out");
}

#[test]
fn boolean_operations_keep_the_right_volume() {
    let a = prims::box_mesh(10., 10., 10., 1, 1, 1);
    let mut b = prims::box_mesh(4., 4., 30., 1, 1, 1);
    b.transform(&Mat::translate([0., 0., -10.]));
    for (op, v) in [(csg::Op::Subtract, 840.), (csg::Op::Intersect, 160.), (csg::Op::Union, 1320.)] {
        let r = volume(&csg::boolean(&a, &b, op));
        assert!((r - v).abs() < 1e-6, "{op:?}: {r}");
    }
}

#[test]
fn nested_outlines_leave_holes() {
    let sq = |r: f64| vec![[-r, -r, 0.], [r, -r, 0.], [r, r, 0.], [-r, r, 0.]];
    let area = |g: &[u32]| {
        let rings = vec![sq(2.), sq(1.)];
        let p: Vec<V3> = rings.concat();
        splines::fill(&rings, g).iter().map(|t| cross(sub(p[t[1]], p[t[0]]), sub(p[t[2]], p[t[0]]))[2] / 2.).sum::<f64>()
    };
    assert!((area(&[0, 0]) - 12.).abs() < 1e-9);
    assert!((area(&[0, 1]) - 20.).abs() < 1e-9, "outlines of different letters never cut each other");
}

#[test]
fn subdivision_splits_every_corner() {
    let mut m = prims::box_mesh(1., 1., 1., 1, 1, 1);
    modifiers::subdivide(&mut m, 2);
    assert_eq!(m.nf(), 96);
    assert!(volume(&m) > 0. && volume(&m) < 1.);
}

#[test]
fn chunks_nest_and_survive_bad_sizes() {
    let inner = [1u8, 0, 10, 0, 0, 0, 7, 0, 0, 0];
    let mut d = vec![0x34, 0x12];
    d.extend(((6 + inner.len() as u32) | 0x8000_0000).to_le_bytes()); // the top bit marks a container
    d.extend(inner);
    let c = chunks(&d).next().unwrap();
    assert!(c.container && c.first(1).unwrap().u32() == Some(7));
    assert_eq!(chunks(&[1, 0, 2, 0, 0, 0, 9, 9]).count(), 0, "a size smaller than its header must stop the walk");
}

#[test]
fn other_files_are_rejected() {
    assert_eq!(build::load(&[7; 4096]).err().as_deref(), Some("not-ole"));
    assert!(build::load(&[]).is_err());
}

fn scene() -> Scene {
    let tri = TriMesh::from_poly(&prims::box_mesh(1., 1., 1., 1, 1, 1));
    let mats = vec![0; tri.groups.len()];
    let node = Node { name: "Caja «1»".into(), parent: None, local: Mat::ID, world: Mat::ID, kind: Kind::Mesh, class: "Box".into(), modifiers: vec![], layer: String::new(), hidden: false, wire: [0; 3], mesh: Some(0), lines: vec![], camera: None, light: None, issues: vec![] };
    Scene { nodes: vec![node], meshes: vec![Mesh { name: "Box".into(), tri, mats, polys: 6, lo: [-0.5, -0.5, 0.], hi: [0.5, 0.5, 1.] }], materials: vec![Material::default()], ..Default::default() }
}

#[test]
fn every_format_is_written() {
    let (s, o) = (scene(), Options::default());
    let get = |f: &str| export(&s, f, "t", &o).unwrap();
    let glb = &get("glb")[0].1;
    assert_eq!((&glb[..4], u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize), (&b"glTF"[..], glb.len()));
    assert_eq!(get("stl")[0].1.len(), 84 + 12 * 50);
    let obj = String::from_utf8(get("obj")[0].1.clone()).unwrap();
    assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).map(|l| l.split(' ').count()).collect::<Vec<_>>(), vec![5; 6], "quads stay quads");
    assert!(get("fbx")[0].1.starts_with(b"Kaydara FBX Binary"));
    assert!(get("usdz")[0].1.starts_with(b"PK"));
    assert!(get("ply")[0].1.starts_with(b"ply"));
    let hidden = Options { only: Some(Default::default()), ..Default::default() };
    assert_eq!(export(&s, "glb", "t", &hidden).err().as_deref(), Some("nothing"));
}
