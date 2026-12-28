// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Draco meshes (bitstream 2.2), as used by `KHR_draco_mesh_compression`.
//!
//! Triangles are stored as a walk over the surface (Edgebreaker) or as a plain list. Attributes are then
//! predicted from the neighbours already read, and only the difference is stored.

const NONE: u32 = u32::MAX;

pub struct Model {
    pub faces: Vec<u32>,
    pub points: usize,
    /// Id, components and values, one entry per point.
    pub attrs: Vec<(u32, usize, Vec<f32>)>,
}

// ------------------------------------------------------------- reading
struct In<'a> { d: &'a [u8], at: usize }
impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { let r = self.d.get(self.at..self.at.checked_add(n)?)?; self.at += n; Some(r) }
    fn u8(&mut self) -> Option<u8> { Some(self.take(1)?[0]) }
    fn i32(&mut self) -> Option<i32> { Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
    fn f32(&mut self) -> Option<f32> { Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
    fn var(&mut self) -> Option<usize> {
        let mut v = 0u64;
        for s in (0..64).step_by(7) { let b = self.u8()?; v |= ((b & 127) as u64) << s; if b < 128 { return usize::try_from(v).ok() } }
        None
    }
    fn block(&mut self) -> Option<&'a [u8]> { let n = self.var()?; self.take(n) }
}

/// Bits from the lowest to the highest of every byte.
struct Bits<'a> { d: &'a [u8], at: usize }
impl Bits<'_> {
    fn get(&mut self, n: u32) -> Option<u32> {
        let mut v = 0;
        for i in 0..n { v |= ((*self.d.get(self.at >> 3)? >> (self.at & 7) & 1) as u32) << i; self.at += 1 }
        Some(v)
    }
}

/// Starting state of an entropy coder, which is read backwards.
fn start(d: &[u8], base: u32) -> Option<(u32, usize)> {
    let n = (*d.last()? >> 6) as usize + 1;
    let at = d.len().checked_sub(n)?;
    let v = d[at..].iter().rev().fold(0u32, |a, b| a << 8 | *b as u32);
    let s = (v & (NONE >> (32 - (n * 8 - 2)))) + base;
    (s < base * 256).then_some((s, at))
}

/// Yes or no answers, one of them more likely than the other.
struct Coin<'a> { d: &'a [u8], at: usize, s: u32, p: u32 }
impl<'a> Coin<'a> {
    fn new(r: &mut In<'a>) -> Option<Self> { let p = 256 - r.u8()? as u32; let d = r.block()?; let (s, at) = start(d, 4096)?; Some(Coin { d, at, s, p }) }
    fn next(&mut self) -> bool {
        if self.s < 4096 && self.at > 0 { self.at -= 1; self.s = self.s << 8 | self.d[self.at] as u32 }
        let (q, m) = (self.s / 256, self.s % 256);
        let yes = m < self.p;
        self.s = if yes { q * self.p + m } else { self.s - q * self.p - self.p };
        yes
    }
}

/// Numbers, the frequent ones stored in fewer bits.
struct Ans<'a> { d: &'a [u8], at: usize, s: u32, bits: u32, lut: Vec<u32>, prob: Vec<(u32, u32)> }
impl<'a> Ans<'a> {
    fn new(r: &mut In<'a>, bits: u32) -> Option<Self> {
        let n = r.var()?;
        if n == 0 || n > 1 << 20 { return None }
        let mut p = Vec::with_capacity(n);
        while p.len() < n {
            let b = r.u8()? as u32;
            if b & 3 == 3 { p.resize(p.len() + (b >> 2) as usize + 1, 0); continue }
            let mut v = b >> 2;
            for j in 0..b & 3 { v |= (r.u8()? as u32) << (8 * (j + 1) - 2) }
            p.push(v);
        }
        if p.len() != n || p.iter().map(|v| *v as u64).sum::<u64>() != 1 << bits { return None }
        let (mut lut, mut prob, mut sum) = (Vec::with_capacity(1 << bits), Vec::with_capacity(n), 0);
        for (i, v) in p.iter().enumerate() { prob.push((*v, sum)); sum += v; lut.resize(sum as usize, i as u32) }
        let d = r.block()?;
        let (s, at) = start(d, 4 << bits)?;
        Some(Ans { d, at, s, bits, lut, prob })
    }
    fn next(&mut self) -> u32 {
        while self.s < 4 << self.bits && self.at > 0 { self.at -= 1; self.s = self.s << 8 | self.d[self.at] as u32 }
        let (q, m) = (self.s >> self.bits, self.s & ((1 << self.bits) - 1));
        let v = self.lut[m as usize];
        let (p, c) = self.prob[v as usize];
        self.s = q * p + m - c;
        v
    }
}

fn symbols(r: &mut In, n: usize, c: usize) -> Option<Vec<u32>> {
    if n == 0 { return Some(vec![]) }
    match r.u8()? {
        0 => {
            // Every group says first how many bits its values have.
            let mut a = Ans::new(r, 12)?;
            let mut b = Bits { d: &r.d[r.at..], at: 0 };
            let mut out = Vec::with_capacity(n);
            while out.len() < n { let k = a.next(); if k > 32 { return None } for _ in 0..c { out.push(b.get(k)?) } }
            r.at += b.at.div_ceil(8);
            Some(out)
        }
        1 => {
            let k = r.u8()? as u32;
            if !(1..=18).contains(&k) { return None }
            let mut a = Ans::new(r, (3 * k / 2).clamp(12, 20))?;
            Some((0..n).map(|_| a.next()).collect())
        }
        _ => None,
    }
}

// ------------------------------------------------------------- connectivity
fn next(c: u32) -> u32 { if c == NONE { c } else if c % 3 == 2 { c - 2 } else { c + 1 } }
fn prev(c: u32) -> u32 { if c == NONE { c } else if c % 3 == 0 { c + 2 } else { c - 1 } }

/// Triangle corners: the one across the opposite edge, their vertex, and the first corner of every vertex.
#[derive(Default)]
struct Net { opp: Vec<u32>, vert: Vec<u32>, first: Vec<u32> }
impl Net {
    fn opp(&self, c: u32) -> u32 { if c == NONE { c } else { self.opp[c as usize] } }
    fn v(&self, c: u32) -> usize { self.vert[c as usize] as usize }
    fn left(&self, c: u32) -> u32 { next(self.opp(next(c))) }
    fn right(&self, c: u32) -> u32 { prev(self.opp(prev(c))) }
    fn join(&mut self, a: u32, b: u32) -> Option<()> {
        if a == b || a == NONE || b == NONE || self.opp(a) != NONE || self.opp(b) != NONE { return None }
        self.opp[a as usize] = b;
        self.opp[b as usize] = a;
        Some(())
    }
    fn edge(&self, v: usize) -> bool { let c = self.first[v]; c == NONE || self.left(c) == NONE }
    /// Corner at the other side of the gap around the vertex that follows `a`.
    fn across(&self, a: u32) -> Option<u32> { let c = self.first[self.vert[next(a) as usize] as usize]; (c != NONE).then(|| next(c)) }
}

const C: u32 = 0;
const S: u32 = 1;
const L: u32 = 3;
const R: u32 = 5;
const E: u32 = 7;

enum Walk<'a> { Plain(Bits<'a>), Valence { val: Vec<i32>, sym: Vec<Vec<u32>>, now: Option<usize> } }

struct Shape { net: Net, points: usize, corner: Vec<u32>, cuts: Vec<Net> }

fn edgebreaker(r: &mut In, limit: usize) -> Option<Shape> {
    let kind = r.u8()?;
    let (nv, nf, na, ns, split) = (r.var()?, r.var()?, r.u8()? as usize, r.var()?, r.var()?);
    if nf > limit || ns > nf || split > ns || nv > nf * 3 { return None }
    let top = nv + split;
    // Places where the walk comes back to a part it had left open.
    let n = r.var()?;
    if n > ns { return None }
    let (mut events, mut last) = (Vec::with_capacity(n), 0usize);
    for _ in 0..n { last = last.checked_add(r.var()?)?; events.push((last, last.checked_sub(r.var()?)?, false)) }
    let mut b = Bits { d: &r.d[r.at..], at: 0 };
    for e in &mut events { e.2 = b.get(1)? == 1 }
    r.at += n.div_ceil(8);

    let plain = match kind { 0 => Some(r.block()?), 2 => None, _ => return None };
    let mut faces = Coin::new(r)?;
    let mut seams = (0..na).map(|_| Coin::new(r)).collect::<Option<Vec<_>>>()?;
    let mut walk = match plain {
        Some(d) => Walk::Plain(Bits { d, at: 0 }),
        None => Walk::Valence { val: vec![0; top], sym: (0..6).map(|_| { let n = r.var()?; if n > nf { return None } symbols(r, n, 1) }).collect::<Option<_>>()?, now: None },
    };

    let mut t = Net { opp: vec![NONE; nf * 3], vert: vec![NONE; nf * 3], first: Vec::with_capacity(top) };
    let mut hole = vec![true; top];
    let mut open: Vec<u32> = vec![];
    let mut later = std::collections::HashMap::new();
    let mut gone = vec![];
    for i in 0..ns {
        let s = match &mut walk {
            Walk::Plain(b) => if b.get(1)? == 0 { C } else { 1 | b.get(2)? << 1 },
            Walk::Valence { sym, now, .. } => match now { None => E, Some(k) => *[C, S, L, R, E].get(sym[*k].pop()? as usize)? },
        };
        let c = 3 * i as u32;
        let new = |t: &mut Net, c: u32| { if t.first.len() == top { return None } t.vert[c as usize] = t.first.len() as u32; t.first.push(c); Some(()) };
        match s {
            C => {
                let a = *open.last()?;
                let b = t.across(a)?;
                let x = t.vert[next(a) as usize];
                t.join(a, c + 1)?;
                t.join(b, c + 2)?;
                let (p, n) = (t.vert[prev(a) as usize], t.vert[next(b) as usize]);
                if x == p || x == n { return None }
                t.vert[c as usize..c as usize + 3].copy_from_slice(&[x, n, p]);
                t.first[p as usize] = c + 2;
                hole[x as usize] = false;
                *open.last_mut()? = c;
            }
            S => {
                let b = open.pop()?;
                if let Some(x) = later.get(&i) { open.push(*x) }
                let a = *open.last()?;
                if a == b { return None }
                t.join(a, c + 2)?;
                t.join(b, c + 1)?;
                let (p, q) = (t.vert[prev(a) as usize], t.vert[prev(b) as usize]);
                let m = t.vert[next(a) as usize];
                t.vert[c as usize..c as usize + 3].copy_from_slice(&[p, m, q]);
                t.first[q as usize] = c + 2;
                let from = next(b);
                let n = t.v(from);
                if n == p as usize { return None }
                if let Walk::Valence { val, .. } = &mut walk { val[p as usize] = val[p as usize].wrapping_add(val[n]) }
                t.first[p as usize] = t.first[n];
                let mut k = from;
                while k != NONE { t.vert[k as usize] = p; k = t.left(k); if k == from { return None } }
                t.first[n] = NONE;
                gone.push(n);
                *open.last_mut()? = c;
            }
            R | L => {
                let a = *open.last()?;
                let (o, l, q) = if s == R { (c + 2, c + 1, c) } else { (c + 1, c, c + 2) };
                t.join(o, a)?;
                new(&mut t, o)?;
                let v = t.vert[prev(a) as usize];
                t.vert[q as usize] = v;
                t.first[v as usize] = q;
                t.vert[l as usize] = t.vert[next(a) as usize];
                *open.last_mut()? = c;
            }
            _ => { for k in 0..3 { new(&mut t, c + k)? } open.push(c) }
        }
        if let Walk::Valence { val, now, .. } = &mut walk {
            for (k, n) in (0..3).zip(match s { C | S => [0, 1, 1], R => [1, 1, 2], L => [1, 2, 1], _ => [2; 3] }) { val[t.v(c + k)] += n }
            *now = Some(val[t.v(c + 1)].clamp(2, 7) as usize - 2);
        }
        if s != C && s != S {
            let id = ns - i - 1;
            while let Some(e) = events.last().filter(|e| e.0 == id) {
                let a = *open.last()?;
                later.insert(ns.checked_sub(e.1 + 1)?, if e.2 { next(a) } else { prev(a) });
                events.pop();
            }
        }
    }
    // What is still open is either a hole or was closed by one last triangle.
    let mut f = ns;
    while let Some(a) = open.pop() {
        if !faces.next() { continue }
        if f == nf { return None }
        let b = t.across(a)?;
        let c = t.across(b)?;
        let k = 3 * f as u32;
        let v = [t.vert[next(b) as usize], t.vert[next(c) as usize], t.vert[next(a) as usize]];
        for (i, x) in [a, b, c].into_iter().enumerate() { t.join(k + i as u32, x)?; t.vert[k as usize + i] = v[i]; hole[v[i] as usize] = false }
        f += 1;
    }
    if f != nf { return None }

    if na == 0 {
        // Vertices are the points, so the ones lost in a merge leave their place to the last ones.
        let mut n = t.first.len();
        for g in gone {
            while n > 0 && t.first[n - 1] == NONE { n -= 1 }
            if n == 0 || n - 1 < g { continue }
            let from = t.first[n - 1];
            let (mut c, mut left) = (from, true);
            while c != NONE {
                t.vert[c as usize] = g as u32;
                if left { c = t.left(c); if c == from { break } if c == NONE { left = false; c = t.right(from) } } else { c = t.right(c) }
            }
            t.first[g] = from;
            t.first[n - 1] = NONE;
            hole[g] = hole[n - 1];
            n -= 1;
        }
        let corner = t.vert.clone();
        return Some(Shape { net: t, points: n, corner, cuts: vec![] });
    }

    // Edges where an attribute is split although the surface goes on.
    let mut cut: Vec<Net> = (0..na).map(|_| Net { opp: t.opp.clone(), vert: vec![NONE; nf * 3], first: vec![] }).collect();
    let mut seam = vec![vec![false; t.first.len()]; na];
    for c in 0..nf as u32 * 3 {
        let o = t.opp(c);
        if o != NONE && o / 3 < c / 3 { continue }
        for (a, s) in seams.iter_mut().enumerate() {
            if o != NONE && !s.next() { continue }
            for x in [c, o] { if x != NONE { cut[a].opp[x as usize] = NONE; seam[a][t.v(next(x))] = true; seam[a][t.v(prev(x))] = true } }
        }
    }
    for (n, seam) in cut.iter_mut().zip(&seam) {
        for v in 0..t.first.len() {
            let mut from = t.first[v];
            if from == NONE { continue }
            if seam[v] { let s = from; loop { let l = n.left(from); if l == NONE { break } from = l; if from == s { return None } } }
            n.first.push(from);
            n.vert[from as usize] = n.first.len() as u32 - 1;
            let mut c = t.right(from);
            while c != NONE && c != from { if n.opp(next(c)) == NONE { n.first.push(c) } n.vert[c as usize] = n.first.len() as u32 - 1; c = t.right(c) }
        }
        if n.vert.contains(&NONE) { return None }
    }
    // A point is a vertex with the same value in every attribute.
    let (mut corner, mut points) = (vec![NONE; nf * 3], 0u32);
    for v in 0..t.first.len() {
        let mut from = t.first[v];
        if from == NONE { continue }
        if !hole[v] {
            'seams: for (n, seam) in cut.iter().zip(&seam) {
                if !seam[v] { continue }
                let mut c = t.right(from);
                while c != from { if c == NONE { return None } if n.vert[c as usize] != n.vert[from as usize] { from = c; break 'seams } c = t.right(c) }
            }
        }
        corner[from as usize] = points;
        points += 1;
        let (mut p, mut c) = (from, t.right(from));
        while c != NONE && c != from {
            corner[c as usize] = if cut.iter().any(|n| n.vert[c as usize] != n.vert[p as usize]) { points += 1; points - 1 } else { corner[p as usize] };
            p = c;
            c = t.right(c);
        }
    }
    if corner.contains(&NONE) { return None }
    Some(Shape { net: t, points: points as usize, corner, cuts: cut })
}

fn sequential(r: &mut In, limit: usize) -> Option<(Vec<u32>, usize)> {
    let (nf, np, raw) = (r.var()?, r.var()?, r.u8()?);
    if nf > limit || np > nf * 3 { return None }
    let n = nf * 3;
    let f: Vec<u32> = match raw {
        0 => { let mut last = 0i32; symbols(r, n, 1)?.into_iter().map(|v| { let d = (v >> 1) as i32; last = last.wrapping_add(if v & 1 == 1 { -d } else { d }); last as u32 }).collect() }
        1 if np < 256 => r.take(n)?.iter().map(|b| *b as u32).collect(),
        1 if np < 1 << 16 => r.take(n * 2)?.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]]) as u32).collect(),
        1 if np < 1 << 21 => (0..n).map(|_| Some(r.var()? as u32)).collect::<Option<_>>()?,
        1 => r.take(n * 4)?.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(),
        _ => return None,
    };
    f.iter().all(|i| (*i as usize) < np).then_some((f, np))
}

// ------------------------------------------------------------- order of the values
/// Corners in the order their values were stored, and the place of every vertex in that order.
#[derive(Default)]
struct Order { corner: Vec<u32>, of: Vec<u32> }
impl Order { fn visit(&mut self, v: usize, c: u32) -> bool { if self.of[v] != NONE { return false } self.of[v] = self.corner.len() as u32; self.corner.push(c); true } }

fn order(t: &Net, by_degree: bool) -> Order {
    let nf = t.vert.len() / 3;
    let mut o = Order { corner: vec![], of: vec![NONE; t.first.len()] };
    let mut seen = vec![false; nf];
    let done = |seen: &[bool], c: u32| c == NONE || seen[c as usize / 3];
    let sides = |c: u32| (t.opp(next(c)), t.opp(prev(c)));
    if by_degree {
        let mut degree = vec![0u32; t.first.len()];
        for f in 0..nf as u32 {
            let c = f * 3;
            let (mut stacks, mut best) = ([vec![c], vec![], vec![]], 0);
            for c in [next(c), prev(c), c] { o.visit(t.v(c), c); }
            while let Some((k, mut c)) = (best..3).find_map(|k| Some((k, stacks[k].pop()?))) {
                best = k;
                if done(&seen, c) { continue }
                loop {
                    seen[c as usize / 3] = true;
                    o.visit(t.v(c), c);
                    let (r, l) = sides(c);
                    let mut rank = |c: u32, o: &Order| if o.of[t.v(c)] != NONE { 0 } else { degree[t.v(c)] += 1; if degree[t.v(c)] > 1 { 1 } else { 2 } };
                    let (go_r, go_l) = (!done(&seen, r), !done(&seen, l));
                    if go_l { let k = rank(l, &o); if !go_r && k <= best { c = l; continue } stacks[k].push(l); best = best.min(k) }
                    if go_r { let k = rank(r, &o); if k <= best { c = r; continue } stacks[k].push(r); best = best.min(k) }
                    break;
                }
            }
        }
        return o;
    }
    for f in 0..nf as u32 {
        if seen[f as usize] { continue }
        let mut stack = vec![f * 3];
        for c in [next(f * 3), prev(f * 3)] { o.visit(t.v(c), c); }
        while let Some(&top) = stack.last() {
            let mut c = top;
            if done(&seen, c) { stack.pop(); continue }
            loop {
                seen[c as usize / 3] = true;
                let v = t.v(c);
                let (r, l) = sides(c);
                if o.visit(v, c) && !t.edge(v) && r != NONE { c = r; continue }
                match (done(&seen, r), done(&seen, l)) {
                    (true, true) => { stack.pop(); break }
                    (true, false) => c = l,
                    (false, true) => c = r,
                    _ => { *stack.last_mut().unwrap() = l; stack.push(r); break }
                }
            }
        }
    }
    o
}

// ------------------------------------------------------------- values
/// Differences are kept inside the range of the data, wrapping around it.
struct Wrap { lo: i64, hi: i64 }
impl Wrap {
    fn new(r: &mut In) -> Option<Self> { let (lo, hi) = (r.i32()? as i64, r.i32()? as i64); (lo <= hi).then_some(Wrap { lo, hi }) }
    fn set(&self, guess: i64, v: &mut i32) {
        let (x, n) = (guess.clamp(self.lo, self.hi) + *v as i64, 1 + self.hi - self.lo);
        *v = (if x > self.hi { x - n } else if x < self.lo { x + n } else { x }) as i32;
    }
}

/// Directions as a point of an octahedron unfolded into a square.
struct Octa { max: i64, mid: i64 }
impl Octa {
    fn new(r: &mut In) -> Option<Self> { let q = r.i32()?; r.i32()?; Octa::bits(32 - q.checked_abs()?.leading_zeros()).filter(|_| q > 0) }
    fn bits(b: u32) -> Option<Self> { if !(2..=30).contains(&b) { return None } let max = (1i64 << b) - 1; Some(Octa { max, mid: (max - 1) / 2 }) }
    fn flip(&self, p: &mut [i64; 2]) {
        let sign = if p[0] >= 0 && p[1] >= 0 { [1, 1] } else if p[0] <= 0 && p[1] <= 0 { [-1, -1] } else { [if p[0] > 0 { 1 } else { -1 }, if p[1] > 0 { 1 } else { -1 }] };
        let k = sign.map(|s| s * self.mid);
        let (s, t) = (2 * p[0] - k[0], 2 * p[1] - k[1]);
        let (s, t) = if sign[0] * sign[1] >= 0 { (-t, -s) } else { (t, s) };
        *p = [(s + k[0]) / 2, (t + k[1]) / 2];
    }
    fn set(&self, guess: [i64; 2], v: &mut [i32]) {
        let turn = |p: [i64; 2], n: usize| match n { 1 => [p[1], -p[0]], 2 => [-p[0], -p[1]], 3 => [-p[1], p[0]], _ => p };
        let mut p = guess.map(|g| g - self.mid);
        let inside = p[0].abs() + p[1].abs() <= self.mid;
        if !inside { self.flip(&mut p) }
        let n = match (p[0].signum(), p[1].signum()) { (0, 0) => 0, (0, 1) => 3, (0, _) => 1, (1, -1) => 1, (1, _) => 2, (_, 1) => 3, _ => 0 };
        let q = turn(p, n);
        let fit = |x: i64| if x > self.mid { x - self.max } else if x < -self.mid { x + self.max } else { x };
        let mut o = turn([fit(q[0] + v[0] as i64), fit(q[1] + v[1] as i64)], (4 - n) % 4);
        if !inside { self.flip(&mut o) }
        for c in 0..2 { v[c] = (o[c] + self.mid) as i32 }
    }
    /// Square coordinates of a direction.
    fn fold(&self, n: [i64; 3], back: bool) -> [i64; 2] {
        let (m, top) = (self.mid, self.max - 1);
        let sum: i64 = n.iter().map(|v| v.abs()).sum();
        let mut n = if sum == 0 { [m, 0, 0] } else { let (a, b) = (n[0] * m / sum, n[1] * m / sum); let c = m - a.abs() - b.abs(); [a, b, if n[2] >= 0 { c } else { -c }] };
        if back { n = n.map(|v| -v) }
        let (s, t) = if n[0] >= 0 { (n[1] + m, n[2] + m) } else { (if n[1] < 0 { n[2].abs() } else { top - n[2].abs() }, if n[2] < 0 { n[1].abs() } else { top - n[1].abs() }) };
        if (s == 0 && t == 0) || (s == 0 && t == top) || (s == top && t == 0) { [top, top] }
        else if s == 0 && t > m { [s, 2 * m - t] }
        else if s == top && t < m { [s, 2 * m - t] }
        else if t == top && s < m { [2 * m - s, t] }
        else if t == 0 && s > m { [2 * m - s, t] }
        else { [s, t] }
    }
    fn vector(&self, s: i32, t: i32) -> [f32; 3] {
        let k = 2. / (self.max - 1) as f32;
        let (mut y, mut z) = (s as f32 * k - 1., t as f32 * k - 1.);
        let x = 1. - y.abs() - z.abs();
        let o = (-x).max(0.);
        y += if y < 0. { o } else { -o };
        z += if z < 0. { o } else { -o };
        let n = x * x + y * y + z * z;
        if n < 1e-6 { return [0.; 3] }
        let d = 1. / n.sqrt();
        [x * d, y * d, z * d]
    }
}

fn root(n: u64) -> u64 {
    if n == 0 { return 0 }
    let (mut a, mut r) = (n, 1u64);
    while a >= 2 { r *= 2; a /= 4 }
    loop { r = (r + n / r) / 2; if r.checked_mul(r).is_some_and(|q| q <= n) { return r } }
}

/// Where the values of an attribute live on the surface.
struct Place<'a> { net: Option<&'a Net>, order: &'a Order, face: &'a [u32], pos: Option<(&'a [i32], &'a [u32])> }
impl Place<'_> {
    fn at(&self, net: &Net, c: u32) -> usize { self.order.of[net.v(c)] as usize }
    fn pos(&self, i: usize) -> Option<[i64; 3]> {
        let (v, map) = self.pos?;
        let k = map[self.face[self.order.corner[i] as usize] as usize] as usize * 3;
        let p = v.get(k..k + 3)?;
        Some([p[0] as i64, p[1] as i64, p[2] as i64])
    }
}

/// Whole numbers of an attribute, before giving them back their scale.
fn whole(r: &mut In, n: usize, c: usize, p: &Place) -> Option<Vec<i32>> {
    let method = r.u8()? as i8;
    let fold = method != -2 && match r.u8()? { 1 => false, 3 if c == 2 => true, _ => return None };
    let total = n.checked_mul(c)?;
    let sym = if r.u8()? > 0 { symbols(r, total, c)? } else {
        let k = r.u8()? as usize;
        if !(1..=4).contains(&k) { return None }
        r.take(total.checked_mul(k)?)?.chunks_exact(k).map(|b| b.iter().rev().fold(0u32, |a, b| a << 8 | *b as u32)).collect()
    };
    let mut v: Vec<i32> = if fold { sym.into_iter().map(|s| s as i32).collect() } else { sym.into_iter().map(|s| (s >> 1) as i32 ^ -((s & 1) as i32)).collect() };
    if method == -2 { return Some(v) }
    // Without a surface to look at, only the previous value can help.
    let (method, net) = match p.net { Some(n) if method > 0 => (method, n), _ => (0, &Net::default()) };
    if fold {
        let o = Octa::new(r)?;
        match method {
            0 => for i in 0..n { let g = if i == 0 { [0; 2] } else { [v[i * 2 - 2] as i64, v[i * 2 - 1] as i64] }; o.set(g, &mut v[i * 2..i * 2 + 2]) },
            6 => {
                let mut flips = Coin::new(r)?;
                for i in 0..n {
                    let from = p.order.corner[i];
                    let mid = p.pos(i)?;
                    let mut sum = [0i64; 3];
                    let (mut k, mut left) = (from, true);
                    while k != NONE {
                        let (a, b) = (p.pos(p.at(net, next(k)))?, p.pos(p.at(net, prev(k)))?);
                        let (a, b): ([i64; 3], [i64; 3]) = (std::array::from_fn(|q| a[q] - mid[q]), std::array::from_fn(|q| b[q] - mid[q]));
                        for q in 0..3 { let (x, y) = ((q + 1) % 3, (q + 2) % 3); sum[q] = sum[q].wrapping_add(a[x].wrapping_mul(b[y]).wrapping_sub(a[y].wrapping_mul(b[x]))) }
                        if left { k = net.left(k); if k == from { break } if k == NONE { left = false; k = net.right(from) } } else { k = net.right(k) }
                    }
                    let big = sum.iter().fold(0u64, |a, s| a.saturating_add(s.unsigned_abs())).min(i64::MAX as u64) as i64 >> 29;
                    if big > 0 && sum.iter().map(|s| s.unsigned_abs() as u128).sum::<u128>() > 1 << 29 { sum = sum.map(|s| s / big) }
                    o.set(o.fold(sum, flips.next()), &mut v[i * 2..i * 2 + 2]);
                }
            }
            _ => return None,
        }
        return Some(v);
    }
    let previous = |v: &[i32], i: usize, q: usize| if i == 0 { 0 } else { v[(i - 1) * c + q] as i64 };
    // The three known corners of the triangle across the edge give a fourth one by symmetry.
    let mirror = |v: &[i32], i: usize, k: u32, out: &mut Vec<i64>| {
        let o = net.opp(k);
        if o == NONE { return false }
        let e = [o, next(o), prev(o)].map(|k| p.at(net, k));
        if e.iter().any(|e| *e >= i) { return false }
        out.extend((0..c).map(|q| v[e[1] * c + q] as i64 + v[e[2] * c + q] as i64 - v[e[0] * c + q] as i64));
        true
    };
    match method {
        0 | 1 => {
            let w = Wrap::new(r)?;
            let mut g = vec![];
            for i in 0..n {
                g.clear();
                let known = method == 1 && i > 0 && mirror(&v, i, p.order.corner[i], &mut g);
                for q in 0..c { let g = if known { g[q] } else { previous(&v, i, q) }; w.set(g, &mut v[i * c + q]) }
            }
        }
        4 => {
            let mut skip = vec![];
            for _ in 0..4 {
                let k = r.var()?;
                if k > p.face.len() { return None }
                skip.push(if k > 0 { let mut b = Coin::new(r)?; (0..k).map(|_| b.next()).collect::<Vec<_>>() } else { vec![] }.into_iter());
            }
            let w = Wrap::new(r)?;
            let mut g = vec![];
            for i in 0..n {
                g.clear();
                let from = p.order.corner[i];
                let (mut k, mut left, mut found) = (from, true, 0);
                while i > 0 && k != NONE {
                    if mirror(&v, i, k, &mut g) { found += 1; if found == 4 { break } }
                    k = if left { net.left(k) } else { net.right(k) };
                    if k == from { break }
                    if k == NONE && left { left = false; k = net.right(from) }
                }
                let (mut sum, mut used) = (vec![0i64; c], 0);
                for f in 0..found { if !skip[found - 1].next()? { used += 1; for q in 0..c { sum[q] += g[f * c + q] } } }
                for q in 0..c { let g = if used > 0 { sum[q] / used } else { previous(&v, i, q) }; w.set(g, &mut v[i * c + q]) }
            }
        }
        5 if c == 2 => {
            let k = r.i32()?;
            if k < 0 || k as usize > p.face.len() { return None }
            let mut b = Coin::new(r)?;
            let mut last = true;
            let mut sides: Vec<bool> = (0..k).map(|_| { if !b.next() { last = !last } last }).collect();
            let w = Wrap::new(r)?;
            for i in 0..n {
                let k = p.order.corner[i];
                let (a, b) = (p.at(net, next(k)), p.at(net, prev(k)));
                let uv = |e: usize| [v[e * 2] as i64, v[e * 2 + 1] as i64];
                let mut g = if a < i { uv(a) } else if i > 0 { uv(i - 1) } else { [0; 2] };
                if a < i && b < i && uv(a) != uv(b) {
                    let (n, q) = (uv(a), uv(b));
                    let (tip, pn, pp) = (p.pos(i)?, p.pos(a)?, p.pos(b)?);
                    let e: [i64; 3] = std::array::from_fn(|q| pp[q] - pn[q]);
                    let dot = |a: [i64; 3], b: [i64; 3]| (0..3).fold(0i64, |s, q| s.wrapping_add(a[q].wrapping_mul(b[q])));
                    let len = dot(e, e);
                    if len > 0 {
                        let d = dot(std::array::from_fn(|q| tip[q] - pn[q]), e);
                        let t = [q[0] - n[0], q[1] - n[1]];
                        let x: [i64; 3] = std::array::from_fn(|q| tip[q].wrapping_sub(pn[q].wrapping_add(e[q].wrapping_mul(d) / len)));
                        let h = root((dot(x, x) as u64).wrapping_mul(len as u64)) as i64;
                        let s = if sides.pop()? { 1 } else { -1 };
                        let side = [t[1], -t[0]];
                        g = std::array::from_fn(|q| n[q].wrapping_mul(len).wrapping_add(t[q].wrapping_mul(d)).wrapping_add(side[q].wrapping_mul(h).wrapping_mul(s)) / len);
                    }
                }
                for q in 0..2 { w.set(g[q], &mut v[i * 2 + q]) }
            }
        }
        _ => return None,
    }
    Some(v)
}

fn metadata(r: &mut In, deep: usize) -> Option<()> {
    if deep > 16 { return None }
    for _ in 0..r.var()? { for _ in 0..2 { let n = r.u8()? as usize; r.take(n)?; } }
    for _ in 0..r.var()? { let n = r.u8()? as usize; r.take(n)?; metadata(r, deep + 1)? }
    Some(())
}

pub fn decode(d: &[u8]) -> Option<Model> {
    let mut r = In { d, at: 0 };
    let h = r.take(11)?;
    if !h.starts_with(b"DRACO") || h[5..8] != [2, 2, 1] { return None }
    if h[10] & 128 != 0 { for _ in 0..r.var()? { r.var()?; metadata(&mut r, 0)? } metadata(&mut r, 0)? }
    let limit = d.len().saturating_mul(64).max(1 << 16).min(1 << 28);
    let (net, points, face, cuts) = match h[8] {
        0 => { let (f, n) = sequential(&mut r, limit)?; (None, n, f, vec![]) }
        1 => { let s = edgebreaker(&mut r, limit)?; (Some(s.net), s.points, s.corner, s.cuts) }
        _ => return None,
    };
    let groups = r.u8()? as usize;
    let mut plan = vec![];
    for _ in 0..groups { plan.push(if net.is_some() { (r.u8()? as i8, r.u8()?, r.u8()?) } else { (-1, 0, 0) }) }
    let mut lists = vec![];
    for _ in 0..groups {
        let n = r.var()?;
        if n > 256 { return None }
        let mut l = vec![];
        for _ in 0..n { let h = r.take(4)?; l.push((h[0], h[1], h[2] as usize, r.var()? as u32, 0u8)) }
        for a in &mut l { a.4 = r.u8()? }
        lists.push(l);
    }
    let mut attrs = vec![];
    let mut room = d.len().saturating_mul(1024).max(1 << 24);
    let mut pos: Option<(Vec<i32>, Vec<u32>)> = None;
    for ((data, corner, by), list) in plan.into_iter().zip(lists) {
        // An attribute without cuts of its own follows the surface.
        let own = match &net { Some(_) if corner == 1 => Some(cuts.get(usize::try_from(data).ok()?)?), Some(n) => Some(n), None => None };
        let (seq, map) = match own {
            Some(t) => { let o = order(t, by == 1); let mut m = vec![0; points]; for (c, p) in face.iter().enumerate() { m[*p as usize] = o.of[t.vert[c] as usize] } (o, m) }
            None => (Order::default(), (0..points as u32).collect()),
        };
        let n = if own.is_some() { seq.corner.len() } else { points };
        if map.iter().any(|m| *m as usize >= n) { return None }
        let mut ints = vec![];
        for (kind, ty, c, _, way) in &list {
            if *c == 0 { return None }
            room = room.checked_sub(n.max(points).checked_mul(*c)?)?;
            if *way == 0 {
                let size = match ty { 1 | 2 | 11 => 1, 3 | 4 => 2, 5 | 6 | 9 => 4, _ => return None };
                let raw = r.take(n.checked_mul(c * size)?)?;
                ints.push((vec![], raw.chunks_exact(size).map(|b| match ty { 1 => b[0] as i8 as f32, 3 => i16::from_le_bytes([b[0], b[1]]) as f32, 4 => u16::from_le_bytes([b[0], b[1]]) as f32, 5 => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32, 6 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32, 9 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]), _ => b[0] as f32 }).collect()));
                continue;
            }
            if *way == 3 && *c != 3 { return None }
            let v = whole(&mut r, n, if *way == 3 { 2 } else { *c }, &Place { net: own, order: &seq, face: &face, pos: pos.as_ref().map(|(v, m)| (&v[..], &m[..])) })?;
            if *kind == 0 && *c == 3 && pos.is_none() { pos = Some((v.clone(), map.clone())) }
            ints.push((v, vec![]));
        }
        for ((_, ty, c, id, way), (v, raw)) in list.into_iter().zip(ints) {
            let out: Vec<f32> = match way {
                0 => raw,
                1 => v.into_iter().map(|v| match ty { 6 => v as u32 as f32, _ => v as f32 }).collect(),
                2 => {
                    let lo = (0..c).map(|_| r.f32()).collect::<Option<Vec<_>>>()?;
                    let (range, bits) = (r.f32()?, r.u8()?);
                    if !(1..=30).contains(&bits) { return None }
                    let step = range / ((1u32 << bits) - 1) as f32;
                    v.iter().enumerate().map(|(i, v)| *v as f32 * step + lo[i % c]).collect()
                }
                3 => { let o = Octa::bits(r.u8()? as u32)?; v.chunks_exact(2).flat_map(|v| o.vector(v[0], v[1])).collect() }
                _ => return None,
            };
            attrs.push((id, c, map.iter().flat_map(|m| out[*m as usize * c..(*m as usize + 1) * c].iter().copied()).collect()));
        }
    }
    Some(Model { faces: face, points, attrs })
}
