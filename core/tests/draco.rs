// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `DRACO` names a file of cases written by the reference decoder: a compressed mesh, its triangles and its values.
use maxcore::import::draco::decode;
#[test]
fn same_values_as_the_reference() {
    let Ok(f) = std::env::var("DRACO") else { return };
    let d = std::fs::read(f).unwrap();
    let (mut o, mut n, mut bad) = (0, 0, 0);
    let int = |o: &mut usize| { let v = u32::from_le_bytes(d[*o..*o + 4].try_into().unwrap()); *o += 4; v };
    while o < d.len() {
        let size = int(&mut o) as usize;
        let src = &d[o..o + size];
        o += size;
        let (faces, points, attrs) = (int(&mut o) as usize, int(&mut o) as usize, int(&mut o));
        let want: Vec<u32> = (0..faces * 3).map(|_| int(&mut o)).collect();
        let m = decode(src);
        let mut why = vec![];
        match &m { None => why.push("not decoded".to_string()), Some(m) => {
            if m.points != points { why.push(format!("points {} for {points}", m.points)) }
            if m.faces != want { why.push(format!("triangles differ from {:?}", m.faces.iter().zip(&want).position(|(a, b)| a != b))) }
        } }
        for _ in 0..attrs {
            let (id, c) = (int(&mut o), int(&mut o) as usize);
            let want: Vec<u32> = (0..points * c).map(|_| int(&mut o)).collect();
            let Some(m) = &m else { continue };
            match m.attrs.iter().find(|a| a.0 == id) {
                Some(a) if a.1 == c && a.2.len() == want.len() => { let k = a.2.iter().zip(&want).filter(|(a, b)| **a != f32::from_bits(**b)).count(); if k > 0 { why.push(format!("attribute {id}x{c}: {k} of {} differ", want.len())) } }
                _ => why.push(format!("attribute {id}x{c} missing")),
            }
        }
        if !why.is_empty() { bad += 1; if bad < 20 { println!("case {n}, method {}, {faces} triangles: {why:?}", src[8]) } }
        n += 1;
    }
    println!("{} of {n} identical", n - bad);
    assert_eq!(bad, 0);
}
