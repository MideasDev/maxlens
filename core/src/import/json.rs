// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Just enough JSON to read glTF.
#[derive(Debug, Clone)]
pub enum J { Null, Bool(bool), Num(f64), Str(String), Arr(Vec<J>), Obj(Vec<(String, J)>) }

static NULL: J = J::Null;
impl J {
    pub fn get(&self, k: &str) -> &J { match self { J::Obj(o) => o.iter().find(|x| x.0 == k).map_or(&NULL, |x| &x.1), _ => &NULL } }
    pub fn at(&self, i: usize) -> &J { self.list().get(i).unwrap_or(&NULL) }
    pub fn list(&self) -> &[J] { match self { J::Arr(a) => a, _ => &[] } }
    pub fn pairs(&self) -> &[(String, J)] { match self { J::Obj(o) => o, _ => &[] } }
    pub fn num(&self) -> Option<f64> { match self { J::Num(n) => Some(*n), _ => None } }
    pub fn idx(&self) -> Option<usize> { self.num().filter(|n| *n >= 0. && *n < 4e9).map(|n| n as usize) }
    pub fn str(&self) -> Option<&str> { match self { J::Str(s) => Some(s), _ => None } }
    pub fn on(&self) -> bool { matches!(self, J::Bool(true)) }
    pub fn some(&self) -> bool { !matches!(self, J::Null) }
    pub fn nums<const N: usize>(&self, d: [f64; N]) -> [f64; N] { let l = self.list(); if l.len() < N { d } else { std::array::from_fn(|i| l[i].num().unwrap_or(d[i])) } }
}

struct P<'a> { d: &'a [u8], o: usize }
impl P<'_> {
    fn ws(&mut self) { while self.d.get(self.o).is_some_and(|c| c.is_ascii_whitespace()) { self.o += 1 } }
    fn eat(&mut self, c: u8) -> Option<()> { self.ws(); if self.d.get(self.o) == Some(&c) { self.o += 1; Some(()) } else { None } }
    fn string(&mut self) -> Option<String> {
        self.eat(b'"')?;
        let mut b = vec![];
        loop {
            let c = *self.d.get(self.o)?;
            self.o += 1;
            match c {
                b'"' => return Some(String::from_utf8_lossy(&b).into_owned()),
                b'\\' => {
                    let e = *self.d.get(self.o)?;
                    self.o += 1;
                    match e {
                        b'n' => b.push(b'\n'), b't' => b.push(b'\t'), b'r' => b.push(b'\r'), b'b' => b.push(8), b'f' => b.push(12),
                        b'u' => {
                            let mut hex = || { let h = u32::from_str_radix(std::str::from_utf8(self.d.get(self.o..self.o + 4)?).ok()?, 16).ok()?; self.o += 4; Some(h) };
                            let mut u = hex()?;
                            if (0xD800..0xDC00).contains(&u) && self.d.get(self.o..self.o + 2) == Some(b"\\u") { self.o += 2; let mut hex = || { let h = u32::from_str_radix(std::str::from_utf8(self.d.get(self.o..self.o + 4)?).ok()?, 16).ok()?; self.o += 4; Some(h) }; let l = hex()?; u = 0x10000 + ((u - 0xD800) << 10) + (l.wrapping_sub(0xDC00) & 0x3FF) }
                            b.extend(char::from_u32(u).unwrap_or('\u{FFFD}').to_string().bytes())
                        }
                        e => b.push(e),
                    }
                }
                c => b.push(c),
            }
        }
    }
    fn value(&mut self, depth: usize) -> Option<J> {
        if depth > 100 { return None }
        self.ws();
        match *self.d.get(self.o)? {
            b'{' => {
                self.o += 1;
                let mut v = vec![];
                if self.eat(b'}').is_some() { return Some(J::Obj(v)) }
                loop { self.ws(); let k = self.string()?; self.eat(b':')?; v.push((k, self.value(depth + 1)?)); if self.eat(b',').is_none() { self.eat(b'}')?; return Some(J::Obj(v)) } }
            }
            b'[' => {
                self.o += 1;
                let mut v = vec![];
                if self.eat(b']').is_some() { return Some(J::Arr(v)) }
                loop { v.push(self.value(depth + 1)?); if self.eat(b',').is_none() { self.eat(b']')?; return Some(J::Arr(v)) } }
            }
            b'"' => self.string().map(J::Str),
            _ => {
                let s = self.o;
                while self.d.get(self.o).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.')) { self.o += 1 }
                match &self.d[s..self.o] { b"true" => Some(J::Bool(true)), b"false" => Some(J::Bool(false)), b"null" => Some(J::Null), n => super::number(n).map(J::Num) }
            }
        }
    }
}
pub fn parse(d: &[u8]) -> Option<J> { P { d, o: 0 }.value(0) }
