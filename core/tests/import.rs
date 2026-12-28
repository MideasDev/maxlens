// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Reading the other formats, with small files written here.
use maxcore::{build::{Kind, Mesh, Node, Scene}, export::*, import::{load, sniff, Open}, materials::*, math::*, mesh::*, prims};

/// Bounds in metres, area and triangles of everything visible.
fn measure(s: &Scene) -> ([f64; 6], f64, usize) {
    let (mut b, mut area, mut n) = ([1e9, 1e9, 1e9, -1e9, -1e9, -1e9], 0., 0);
    let u = Mat::scale([s.unit.unwrap_or(1.); 3]);
    for d in s.nodes.iter().filter(|n| !n.hidden) { if let Some(m) = d.mesh { let (m, w) = (&s.meshes[m].tri, u.mul(&d.world)); for t in m.groups.iter().flat_map(|g| g.idx.chunks_exact(3)) {
        let p = [t[0], t[1], t[2]].map(|i| w.pt(m.pos[i as usize].map(|c| c as f64)));
        for p in p { for c in 0..3 { b[c] = f64::min(b[c], p[c]); b[c + 3] = f64::max(b[c + 3], p[c]) } }
        let x = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        area += len(x) / 2.;
        n += 1;
        let out = t.iter().fold([0.; 3], |a, i| add(a, w.normals().dir(m.nrm[*i as usize].map(|c| c as f64))));
        assert!(dot(out, x) * w.det().signum() > 0., "a normal points against its face");
    } } }
    (b, area, n)
}
fn near(a: &[f64], b: &[f64], e: f64) { assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < e), "{a:?} is not {b:?}") }
fn open(d: &[u8]) -> Result<Scene, String> { load(d, &Open::default()) }

fn sample() -> Scene {
    let tri = TriMesh::from_poly(&prims::box_mesh(1., 2., 3., 1, 1, 1));
    let mats = vec![0; tri.groups.len()];
    let node = |name: &str, parent, local: Mat, world: Mat| Node { name: name.into(), parent, local, world, kind: Kind::Mesh, class: "Box".into(), modifiers: vec![], layer: String::new(), hidden: false, wire: [0; 3], mesh: Some(0), lines: vec![], camera: None, light: None, issues: vec![] };
    let a = Mat::translate([10., 0., 0.]).mul(&Mat::rot(2, 0.5));
    let b = Mat::translate([0., 0., 5.]).mul(&Mat::scale([1., -2., 1.]));
    let red = Material { name: "Red".into(), color: [0.8, 0.1, 0.05], plain: [0.8, 0.1, 0.05], roughness: 0.3, opacity: 0.5, ..Default::default() };
    Scene { nodes: vec![node("Parent", None, a, a), node("Child", Some(0), b, a.mul(&b))], meshes: vec![Mesh { name: "Box".into(), tri, mats, polys: 6, lo: [-0.5, -1., 0.], hi: [0.5, 1., 3.] }], materials: vec![red], unit: Some(0.01), ..Default::default() }
}

#[test]
fn what_is_written_reads_back_the_same() {
    let s = sample();
    let (b, area, n) = measure(&s);
    for f in ["glb", "fbx", "obj", "stl", "ply", "3mf"] { for up in [None, Some(true), Some(false)] {
        let files = export(&s, f, "t", &Options { unit: 0.01, y_up: up, ..Default::default() }).unwrap();
        let side = files[1..].iter().cloned().collect();
        let r = load(&files[0].1, &Open { side, y_up: up, last: true }).unwrap_or_else(|e| panic!("{f}: {e}"));
        // glTF is always Y up and 3MF always Z up: asking for another axis turns the model on purpose.
        if (f == "glb" && up == Some(false)) || (f == "3mf" && up == Some(true)) { continue }
        assert_eq!(r.format, f);
        let (rb, ra, rn) = measure(&r);
        near(&rb, &b, 2e-6);
        assert!((ra / area - 1.).abs() < 1e-4 && rn == n, "{f} {up:?}: {ra} {rn}");
        if f != "stl" && f != "ply" {
            let m = &r.materials[0];
            assert_eq!((r.materials.len(), m.name.as_str()), (1, "Red"), "{f}");
            // 3MF colours have eight bits.
            let e = if f == "3mf" { 5e-3 } else { 1e-5 };
            near(&m.color, &[0.8, 0.1, 0.05], e);
            assert!((m.opacity - 0.5).abs() < e && (m.roughness - 0.3).abs() < 0.02, "{f}: {} {}", m.opacity, m.roughness);
        }
        if f == "fbx" || f == "glb" { let p = r.nodes.iter().position(|n| n.name == "Parent").unwrap(); assert_eq!(r.nodes.iter().find(|n| n.name == "Child").unwrap().parent, Some(p), "{f}") }
    } }
}

#[test]
fn obj_and_mtl() {
    let obj = b"# test\nmtllib my look.mtl\no One\nv 0 0 0\nv 1 0 0\nv 1 1 \\\n0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl a b\nf -4/-4 -3/-3 -2/-2 -1/-1\no Two\nv 0 0 5\nv 1 0 5\nv 1 1 5\nf 5 6 7\n";
    let first = open(obj).unwrap();
    assert_eq!(first.needs, ["my look.mtl"]);
    assert!(first.nodes.is_empty(), "nothing is read until its companion files had a chance");
    let mtl = b"newmtl a b\nKd 0 0 0\nTr 0.25\nmap_Kd -s 2 2 1 -o 0.5 0 pic one.jpg\nmap_Bump -bm 0.4 wall_normal.png\n";
    let s = load(obj, &Open { side: [("my look.mtl".to_string(), mtl.to_vec())].into(), y_up: None, last: true }).unwrap();
    assert_eq!(s.nodes.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
    let (b, area, _) = measure(&s);
    near(&b, &[0., -5., 0., 1., 0., 1.], 1e-9);
    assert!((area - 1.5).abs() < 1e-9);
    let m = s.materials.iter().find(|m| m.name == "a b").unwrap();
    assert_eq!((m.opacity, m.color), (0.75, [1.; 3]));
    assert_eq!(s.textures, ["pic one.jpg", "wall_normal.png"]);
    assert!(m.normal.is_some() && m.bump.is_none());
    let uv = s.meshes[0].tri.uv.as_ref().unwrap();
    assert!(uv.iter().any(|u| (u[0] - 2.5).abs() < 1e-6 && (u[1] - 2.).abs() < 1e-6), "{uv:?}");
    // Without the library it still opens.
    assert_eq!(load(obj, &Open { last: true, ..Default::default() }).unwrap().meshes.len(), 2);
}

#[test]
fn stl_and_ply_variants() {
    let s = open(b"solid first part\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1e1 0 0\nvertex 0 10 0\nendloop\nendfacet\nendsolid\nsolid second\nfacet normal 0 0 1\n outer loop\n  vertex 0 0 1\n  vertex 1 0 1\n  vertex 0 1 1\n endloop\nendfacet\nendsolid second\n").unwrap();
    assert_eq!(s.nodes.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["first part", "second"]);
    // A binary file whose header starts like a text one.
    let mut b = b"solid but binary".to_vec();
    b.resize(80, 0);
    b.extend(1u32.to_le_bytes());
    for v in [0f32, 0., 1., 0., 0., 0., 1., 0., 0., 0., 1., 0.] { b.extend(v.to_le_bytes()) }
    b.extend([0, 0]);
    assert_eq!(measure(&open(&b).unwrap()).2, 1);

    let text = b"ply\r\nformat ascii 1.0\r\nelement vertex 4\r\nproperty float x\r\nproperty float y\r\nproperty float z\r\nproperty uchar red\r\nproperty uchar green\r\nproperty uchar blue\r\nelement face 1\r\nproperty list uchar int vertex_indices\r\nend_header\r\n0 0 0 255 0 0\r\n1 0 0 255 0 0\r\n1 1 0 255 0 0\r\n0 1 0 255 0 0\r\n4 0 1 2 3\r\n";
    let s = open(text).unwrap();
    assert!(s.colors && s.meshes[0].polys == 1);
    assert_eq!(s.meshes[0].tri.col.as_ref().unwrap()[0], [1., 0., 0.]);
    // The colour survives a conversion.
    let back = open(&export(&s, "ply", "t", &Options::default()).unwrap()[0].1).unwrap();
    assert_eq!(back.meshes[0].tri.col.as_ref().unwrap()[0], [1., 0., 0.]);
    let mut big = b"ply\nformat binary_big_endian 1.0\nelement vertex 3\nproperty double x\nproperty double y\nproperty double z\nelement face 1\nproperty list uchar ushort vertex_index\nend_header\n".to_vec();
    for v in [0f64, 0., 0., 2., 0., 0., 0., 2., 0.] { big.extend(v.to_be_bytes()) }
    big.push(3);
    for v in [0u16, 1, 2] { big.extend(v.to_be_bytes()) }
    assert!((measure(&open(&big).unwrap()).1 - 2.).abs() < 1e-9);
    assert_eq!(open(b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n1 2 3\n").err().unwrap(), "points");
}

fn chunk(id: u16, c: &[u8]) -> Vec<u8> { let mut b = id.to_le_bytes().to_vec(); b.extend((c.len() as u32 + 6).to_le_bytes()); b.extend(c); b }
fn floats(v: &[f32]) -> Vec<u8> { v.iter().flat_map(|f| f.to_le_bytes()).collect() }

#[test]
fn a_3ds_with_hierarchy_and_instances() {
    let name = |s: &str| [s.as_bytes(), &[0]].concat();
    let track = |v: &[f32]| [&[0u8; 10][..], &1u32.to_le_bytes(), &[0; 6], &floats(v)].concat();
    let part = |n: &str, z: f32| {
        // The mesh has its own axes at (5, 0, z); vertices are stored in scene coordinates.
        let v = [5., 0., z, 6., 0., z, 5., 1., z];
        let faces = [&1u16.to_le_bytes()[..], &[0, 0, 1, 0, 2, 0, 7, 0], &chunk(0x4130, &[name("Mat"), vec![1, 0, 0, 0]].concat())].concat();
        chunk(0x4000, &[name(n), chunk(0x4100, &[chunk(0x4110, &[vec![3, 0], floats(&v)].concat()), chunk(0x4160, &floats(&[1., 0., 0., 0., 1., 0., 0., 0., 1., 5., 0., z])), chunk(0x4120, &faces)].concat())].concat())
    };
    let node = |id: u16, n: &str, inst: &str, up: i16, t: [f32; 3], turn: f32| chunk(0xB002, &[chunk(0xB030, &id.to_le_bytes()), chunk(0xB010, &[name(n), vec![0; 4], up.to_le_bytes().to_vec()].concat()), if inst.is_empty() { vec![] } else { chunk(0xB011, &name(inst)) }, chunk(0xB013, &floats(&[0.; 3])), chunk(0xB020, &track(&t)), chunk(0xB021, &track(&[turn, 0., 0., 1.])), chunk(0xB022, &track(&[1.; 3]))].concat());
    let mat = chunk(0xAFFF, &[chunk(0xA000, &name("Mat")), chunk(0xA020, &chunk(0x0011, &[255, 0, 0])), chunk(0xA200, &chunk(0xA300, &name("WOOD.JPG")))].concat());
    let editor = chunk(0x3D3D, &[mat, part("A", 0.), part("B", 2.)].concat());
    let keys = chunk(0xB000, &[node(0, "A", "", -1, [5., 0., 0.], 0.), node(1, "B", "", 0, [0., 0., 2.], 0.), node(2, "A", "A again", -1, [0., 20., 0.], 0.)].concat());
    let s = open(&chunk(0x4D4D, &[chunk(2, &3u32.to_le_bytes()), editor, keys].concat())).unwrap();
    assert_eq!(s.nodes.iter().map(|n| (n.name.as_str(), n.parent)).collect::<Vec<_>>(), [("A", None), ("B", Some(0)), ("A again", None)]);
    let at = |i: usize| s.nodes[i].world.pt(s.meshes[s.nodes[i].mesh.unwrap()].tri.pos[0].map(|c| c as f64));
    near(&at(0), &[5., 0., 0.], 1e-6);
    near(&at(1), &[5., 0., 2.], 1e-6);
    near(&at(2), &[0., 20., 0.], 1e-6);
    assert_eq!(s.textures, ["WOOD.JPG"]);
    assert_eq!(s.materials.len(), 1);
}

#[test]
fn fbx_as_text() {
    let seven = br#"; FBX 7.3.0 project file
FBXHeaderExtension:  { FBXVersion: 7300 }
GlobalSettings:  { Properties70:  { P: "UpAxis", "int", "Integer", "",2
 P: "FrontAxis", "int", "Integer", "",1
 P: "FrontAxisSign", "int", "Integer", "",-1
 P: "UnitScaleFactor", "double", "Number", "",100 } }
Objects:  {
 Geometry: 10, "Geometry::", "Mesh" {
  Vertices: *12 { a: 0,0,0,1,0,0,
1,1,0,0,1,0 }
  PolygonVertexIndex: *4 { a: 0,1,2,-4 }
 }
 Model: 20, "Model::Piece &quot;A&quot;", "Mesh" { Properties70:  { P: "Lcl Translation", "Lcl Translation", "", "A",0,0,3
 P: "Lcl Rotation", "Lcl Rotation", "", "A",90,0,0 } }
 Material: 30, "Material::Blue", "" { Properties70:  { P: "DiffuseColor", "Color", "", "A",0,0,1 } }
}
Connections:  { C: "OO",10,20
 C: "OO",30,20
 C: "OO",20,0 }
"#;
    let s = open(seven).unwrap();
    assert_eq!((s.unit, s.version.as_str(), s.materials[0].name.as_str()), (Some(1.), "7.3", "Blue"));
    let (b, area, _) = measure(&s);
    near(&b, &[0., 0., 3., 1., 0., 4.], 1e-9);
    assert!((area - 1.).abs() < 1e-9);
    let six = br#"; FBX 6.1.0 project file
FBXHeaderExtension:  { FBXVersion: 6100 }
Objects:  {
 Model: "Model::Tri", "Mesh" { Properties60:  { Property: "Lcl Translation", "Lcl Translation", "A+",0,1,0
  Property: "Lcl Scaling", "Lcl Scaling", "A+",2,2,2 }
  Vertices: 0,0,0,1,0,0,0,
0,1
  PolygonVertexIndex: 0,1,-3 }
 Material: "Material::M", "" { Properties60:  { Property: "DiffuseColor", "ColorRGB", "",1,0,0 } }
}
Connections:  { Connect: "OO", "Model::Tri", "Model::Scene"
 Connect: "OO", "Material::M", "Model::Tri" }
"#;
    let s = open(six).unwrap();
    assert_eq!((s.nodes[0].name.as_str(), s.materials[0].name.as_str(), s.unit), ("Tri", "M", Some(0.01)));
    near(&measure(&s).0, &[0., -0.02, 0.01, 0.02, 0., 0.01], 1e-9);
}

#[test]
fn gltf_with_its_own_files_and_a_skin() {
    // A triangle moved by one bone: the node's own transform must not count.
    let mut bin = floats(&[0., 0., 0., 1., 0., 0., 0., 1., 0.]);
    for _ in 0..3 { bin.extend([0u8, 0, 0, 0]) }
    for _ in 0..3 { bin.extend(floats(&[1., 0., 0., 0.])) }
    let j = format!(r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0,1]}}],"nodes":[{{"name":"Skinned","mesh":0,"skin":0,"translation":[50,0,0]}},{{"name":"Bone \u00e9","translation":[0,2,0]}}],"skins":[{{"joints":[1]}}],
      "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}}}]}}],"buffers":[{{"uri":"my%20data.bin","byteLength":{}}}],
      "bufferViews":[{{"buffer":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":12}},{{"buffer":0,"byteOffset":48,"byteLength":48}}],
      "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},{{"bufferView":1,"componentType":5121,"count":3,"type":"VEC4"}},{{"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"}}]}}"#, bin.len());
    assert_eq!(open(j.as_bytes()).unwrap().needs, ["my data.bin"]);
    assert_eq!(load(j.as_bytes(), &Open { last: true, ..Default::default() }).err().unwrap(), "needs");
    let s = load(j.as_bytes(), &Open { side: [("my data.bin".to_string(), bin)].into(), y_up: None, last: true }).unwrap();
    near(&measure(&s).0, &[0., 0., 2., 1., 0., 3.], 1e-6);
    assert!(s.nodes.iter().any(|n| n.name == "Bone é"));
}

#[test]
fn gltf_compressed_with_draco() {
    // An open cylinder of radius 1 and height 2, cut along its side for the texture.
    let mesh = "RFJBQ08CAgEBAAAAQkACQAAAGO+6ruu6ruu6ruu6ruu6ruu6ruu6ruu6bv8BEf8CnkT/Ap5EA/8AAAAAAAEAAAEACQMAAAIBAQkDAAEDAQMJAgACAgEBAQEF8QxJK00BVCdNAQdNAS9NAU0BH50BTQEHTQFNAR9NAU0BL00BTQEHpKQHpKT//////wtU/////////////////////////3tUOjgUtNGm2V1sriT/ElG8dZGObc4rsyZEH54Y0yPPkqQxjQHbwg7Aqm3FC2jDGqSebYH+qqya1N1i818AAAAA/wcAAAAAgL8AAIC/AACAvwAAAEALBgMBAQXgHwkgf/j4A9EFF/EBC/j4+Pg/8QH///////////////////////////////////////////////////////////////////////////////8D8QH/2/g/+Pj4+AvxARfRBQP4+DNSUJsIMz/RApmVSWLWlr2ENSeZT/bivthcOuNAJdWE19RYn6yXe/VpGT18IkSSFVJB+4D/DwAA/wcAAP8C3UQMBQEBAQWQEYUQfHz///83tQkD0QUHfP///////////////591AXz////////////////////3+P/j+AN8C/gD4QMDRQcDZQMLVQUTVQU5PPGDvKTy5gbbLBtkpyeP9FJE+taalZCCqwgjisIDirP254Qi5hWOAHQEGdrpd+YZUhWEnLMjxRiQQAAAAAECbEQAAAAA/z8AAAAAAAAAAAAAAACAPw4=";
    let j = format!(r#"{{"asset":{{"version":"2.0"}},"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
      "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},"indices":3,"extensions":{{"KHR_draco_mesh_compression":{{"bufferView":0,"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}}}}}}}}]}}],
      "buffers":[{{"uri":"data:application/octet-stream;base64,{mesh}","byteLength":581}}],"bufferViews":[{{"buffer":0,"byteLength":581}}],
      "accessors":[{{"componentType":5126,"count":66,"type":"VEC3"}},{{"componentType":5126,"count":66,"type":"VEC3"}},{{"componentType":5126,"count":66,"type":"VEC2"}},{{"componentType":5123,"count":192,"type":"SCALAR"}}]}}"#);
    let s = open(j.as_bytes()).unwrap();
    assert!(s.issues.is_empty());
    let t = &s.meshes[0].tri;
    assert_eq!((t.tri_count(), t.pos.len(), t.uv.as_ref().map(|u| u.len())), (64, 66, Some(66)));
    near(&measure(&s).0, &[-1., -1., -1., 1., 1., 1.], 1e-3);
}

const MODEL: &str = r##"<?xml version="1.0"?><!-- a > b --><model unit="inch" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06">
 <metadata name="Title">Test</metadata><resources>
 <basematerials id="1"><base name="Red &amp; shiny" displaycolor="#FF0000"/><base name="Blue" displaycolor="#0000FF80"/></basematerials>
 <m:colorgroup id="2"><m:color color="#FFFFFF"/><m:color color="#000000"/></m:colorgroup>
 <object id="3" name="Tet" pid="1" pindex="0"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/><vertex x="0" y="0" z="1"/></vertices>
  <triangles><triangle v1="0" v2="2" v3="1"/><triangle v1="0" v2="1" v3="3" p1="1"/><triangle v1="1" v2="2" v3="3" pid="2" p1="0" p2="1" p3="1"/><triangle v1="2" v2="0" v3="3"/></triangles></mesh></object>
 <object id="4" name="Pair"><components><component objectid="3"/><component objectid="3" transform="0 1 0 -1 0 0 0 0 1 10 0 0"/><component p:path="/3D/other%20part.model" objectid="1" transform="1 0 0 0 1 0 0 0 1 0 0 5"/></components></object></resources>
 <build><item objectid="4" transform="2 0 0 0 2 0 0 0 2 0 0 1"/></build></model>"##;
const TET: &str = r#"<vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/><vertex x="0" y="0" z="1"/></vertices>"#;

fn pack(files: &[(&str, &str)]) -> Vec<u8> { zip(&files.iter().map(|(n, d)| (n.to_string(), d.as_bytes().to_vec())).collect::<Vec<_>>(), 1) }

#[test]
fn a_3mf_with_components_colours_and_another_part() {
    let other = format!(r#"<model unit="inch"><resources><object id="1" name="Far"><mesh>{TET}<triangles><triangle v1="0" v2="2" v3="1"/></triangles></mesh></object></resources><build/></model>"#);
    let d = pack(&[("_rels/.rels", r#"<Relationships><Relationship Target="/3D/main.model" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#), ("3D/main.model", MODEL), ("3D/Other Part.model", &other)]);
    assert_eq!(sniff(&d), Some("3mf"));
    let s = open(&d).unwrap();
    assert_eq!((s.format, s.unit, s.meshes.len(), s.colors), ("3mf", Some(0.0254), 2, true));
    assert_eq!(s.nodes.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["Pair", "Tet", "Tet", "Far"]);
    // Row vectors: the second one is turned a quarter to the left, moved ten along X, and then doubled.
    near(&measure(&s).0, &[0., 0., 1., 20., 2., 11.].map(|v| v * 0.0254), 1e-6);
    let m = |n: &str| s.materials.iter().find(|m| m.name == n).unwrap();
    assert!((m("Red & shiny").color[0] - 1.).abs() < 1e-9 && (m("Blue").opacity - 128. / 255.).abs() < 1e-9);
    let c = s.meshes[0].tri.col.as_ref().unwrap();
    assert!(c.contains(&[0.; 3]) && c.contains(&[1.; 3]));
}

#[test]
fn a_3mf_with_a_tinted_picture_and_shared_copies() {
    let mut s = sample();
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbImage::from_pixel(2, 2, image::Rgb([200, 100, 50])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    s.textures.push("wood & co.png".into());
    s.images.push(Some(png.into_inner()));
    s.materials.push(Material { name: "Wood".into(), color: [0.5, 1., 1.], base: Some(TexRef { wrap: [false, true], mirror: [false, true], ..TexRef::new(0) }), ..Default::default() });
    let n = s.meshes[0].tri.groups.len();
    s.meshes[0].tri.uv = Some(s.meshes[0].tri.pos.iter().map(|p| [p[0], p[1]]).collect());
    s.meshes[0].mats = (0..n).map(|i| (i == 0) as usize).collect();
    // A third box, only moved, and a fourth one that is hidden.
    let w = Mat::translate([0., 0., 40.]).mul(&s.nodes[0].world);
    for (name, hidden) in [("Copy", false), ("Hidden", true)] { let l = s.nodes[0].class.clone(); s.nodes.push(Node { name: name.into(), parent: None, local: w, world: w, kind: Kind::Mesh, class: l, modifiers: vec![], layer: String::new(), hidden, wire: [0; 3], mesh: Some(0), lines: vec![], camera: None, light: None, issues: vec![] }) }
    let d = export(&s, "3mf", "a < b", &Options { unit: 0.01, ..Default::default() }).unwrap().remove(0).1;
    let r = open(&d).unwrap();
    let (a, b) = (measure(&s), measure(&r));
    near(&a.0, &b.0, 2e-6);
    assert_eq!((a.2, r.meshes.len(), r.nodes.len(), r.nodes[0].name.as_str()), (b.2, 2, 4, "a < b"));
    // The wood is only there when some group of the box uses it.
    let m = r.materials.iter().find(|m| m.base.is_some()).unwrap();
    near(&m.color, &[0.5, 1., 1.], 5e-3);
    let t = m.base.as_ref().unwrap();
    assert_eq!((t.wrap, t.mirror, r.images[t.tex].is_some()), ([false, true], [false, true], true));
    // Coming from a 3MF, separate objects stay separate.
    let again = open(&export(&r, "3mf", "t", &Options { unit: r.unit.unwrap(), ..Default::default() }).unwrap()[0].1).unwrap();
    near(&measure(&again).0, &a.0, 4e-6);
    assert_eq!(again.nodes[0].name, "a < b");
    if let Ok(p) = std::env::var("KEEP_3MF") { std::fs::write(p, d).unwrap() }
}

#[test]
fn a_3mf_from_a_slicer() {
    // One object with two volumes in the same mesh: a painted one, and another that only changes settings.
    let model = format!(r#"<model unit="millimeter"><resources><object id="1"><mesh>{TET}<triangles><triangle v1="0" v2="2" v3="1" paint_color="08443"/><triangle v1="0" v2="1" v3="3"/><triangle v1="1" v2="2" v3="3" paint_color="0C"/><triangle v1="2" v2="0" v3="3"/><triangle v1="0" v2="2" v3="1"/></triangles></mesh></object></resources><build><item objectid="1"/></build></model>"#);
    let volumes = r#"<config><object id="1"><metadata type="object" key="name" value="Thing"/><metadata type="object" key="extruder" value="2"/><volume firstid="0" lastid="3"><metadata type="volume" key="name" value="Body"/></volume><volume firstid="4" lastid="4"><metadata type="volume" key="volume_type" value="ParameterModifier"/></volume></object></config>"#;
    let s = open(&pack(&[("3D/3dmodel.model", &model), ("Metadata/Slic3r_PE_model.config", volumes), ("Metadata/Slic3r_PE.config", "; extruder_colour = \"\";#00FF00;#0000FF\n; filament_colour = #FF0000;#111111;#222222\n")])).unwrap();
    assert_eq!(s.nodes.iter().map(|n| (n.name.as_str(), n.hidden)).collect::<Vec<_>>(), [("Thing", false), ("Body", false), ("Thing", true)]);
    let m = &s.meshes[0];
    let area = |name: &str| -> f64 {
        m.tri.groups.iter().zip(&m.mats).filter(|(_, i)| s.materials[**i].name == name).flat_map(|(g, _)| g.idx.chunks_exact(3)).map(|t| { let p = [t[0], t[1], t[2]].map(|i| m.tri.pos[i as usize].map(|c| c as f64)); len(cross(sub(p[1], p[0]), sub(p[2], p[0]))) / 2. }).sum()
    };
    // The first triangle is split in four, painted 0, 2, 1 and 1; 0 is the filament of the volume. The third one belongs whole to filament 3.
    near(&[area("Filament 1"), area("Filament 2"), area("Filament 3")], &[0.25, 0.25 + 1., 0.75f64.sqrt()], 1e-6);
    let green = s.materials.iter().find(|m| m.name == "Filament 2").unwrap();
    assert!(green.color[1] > 0.99 && green.color[0] < 0.01);
    // Neighbours are split at the same points: every edge is shared by exactly two triangles.
    let mut edges = std::collections::HashMap::new();
    for t in m.tri.groups.iter().flat_map(|g| g.idx.chunks_exact(3)) { for i in 0..3 { let k = |i: u32| m.tri.pos[i as usize].map(|c| (c + 0.).to_bits()); let (a, b) = (k(t[i]), k(t[(i + 1) % 3])); *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1 } }
    assert!(edges.values().all(|n| *n == 2));
}

#[test]
fn numbers_survive_between_formats_without_a_unit() {
    // A box of 1 x 2 x 3 millimetres: as an STL, as an OBJ made from it and back.
    let mut s = sample();
    s.nodes.truncate(1);
    s.nodes[0].world = Mat::ID;
    s.nodes[0].local = Mat::ID;
    let mm = Options { unit: 0.001, ..Default::default() };
    let widest = |s: &Scene| s.meshes.iter().flat_map(|m| m.lo.iter().zip(&m.hi).map(|(a, b)| (b - a) as f64)).fold(0., f64::max);
    let stl = open(&export(&s, "stl", "t", &mm).unwrap()[0].1).unwrap();
    for f in ["obj", "ply"] {
        let get = |s: &Scene, o: &Options| load(&export(s, f, "t", o).unwrap()[0].1, &Open { last: true, ..Default::default() }).unwrap();
        near(&[widest(&get(&stl, &mm))], &[3.], 1e-5);
        near(&[widest(&get(&get(&stl, &mm), &mm))], &[3.], 1e-5);
        // Asked for a unit, that one; and from a scene that has its own, metres.
        near(&[widest(&get(&stl, &Options { flat: Some(0.01), ..mm.clone() }))], &[0.3], 1e-6);
        near(&[widest(&get(&s, &mm))], &[0.003], 1e-8);
    }
}

#[test]
fn contents_decide_the_format() {
    for (d, f) in [(&b"glTF\x02\0\0\0"[..], Some("glb")), (b"\n\n# hi\nv 1 2 3\n", Some("obj")), (b"solid x\nfacet normal 0 0 0", Some("stl")), (b"{\"asset\":{}}", Some("gltf")), (b"PK\x03\x04", None), (b"", None), (b"just text\nvery short", None)] { assert_eq!(sniff(d), f) }
    assert_eq!(open(b"hello").err().unwrap(), "unknown");
}
