// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `MESHOPT` names a file of cases written by the reference decoder: see the format below.
use maxcore::import::meshopt::decode;
#[test]
fn same_bytes_as_the_reference() {
    let Ok(f) = std::env::var("MESHOPT") else { return };
    let d = std::fs::read(f).unwrap();
    let (mut o, mut n) = (0, 0);
    let int = |o: &mut usize| { let v = u32::from_le_bytes(d[*o..*o + 4].try_into().unwrap()) as usize; *o += 4; v };
    while o < d.len() {
        let (count, stride, mode, filter, a, b) = (int(&mut o), int(&mut o), int(&mut o), int(&mut o), int(&mut o), int(&mut o));
        let (src, want) = (&d[o..o + a], &d[o + a..o + a + b]);
        o += a + b;
        let r = decode(src, count, stride, ["ATTRIBUTES", "TRIANGLES", "INDICES"][mode], ["NONE", "OCTAHEDRAL", "QUATERNION", "EXPONENTIAL"][filter]);
        assert!(r.as_deref() == Some(want), "case {n}: {count}x{stride} mode {mode} filter {filter}: {:?}", r.map(|r| r.iter().zip(want).position(|(a, b)| a != b)));
        n += 1;
    }
    println!("{n} identical");
}
