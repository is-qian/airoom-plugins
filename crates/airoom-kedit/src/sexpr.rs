

use super::fl;
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq)]
pub enum Sx<'a> { Atom(Cow<'a, str>), Str(Cow<'a, str>), List(Vec<Sx<'a>>), End }
static END: Sx<'static> = Sx::End;

pub const DEEPEST: usize = 4096;

pub fn forms(b: &[u8]) -> Option<Vec<&[u8]>> {
    let (mut d, mut s, mut e, mut start) = (0u32, false, false, 0usize);
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if s {
            if e { e = false } else if c == b'\\' { e = true } else if c == b'"' { s = false }
        } else {
            match c {
                b'"' => s = true,
                b'(' => { if d == 1 { start = i } d = d.wrapping_add(1) }
                b')' => { if d == 2 { out.push(&b[start..=i]) } d = d.wrapping_sub(1) }
                _ => {}
            }
        }
        i += 1;
    }
    if d != 0 || s { None } else { Some(out) }
}

pub fn decode(bs: &[u8]) -> String {
    let (mut o, mut cp, mut owe) = (String::with_capacity(bs.len()), 0u32, 0u32);
    for &x in bs {
        if owe > 0 {
            if x & 192 == 128 {
                cp = (cp << 6) | (x as u32 & 63); owe -= 1;
                if owe == 0 { o.push(char::from_u32(cp).unwrap_or('\u{fffd}')) }
                continue
            }
            o.push('\u{fffd}'); owe = 0;
        }
        if x < 128 { o.push(x as char) }
        else if x & 224 == 192 { cp = x as u32 & 31; owe = 1 }
        else if x & 240 == 224 { cp = x as u32 & 15; owe = 2 }
        else if x & 248 == 240 { cp = x as u32 & 7; owe = 3 }
        else { o.push('\u{fffd}') }
    }
    if owe > 0 { o.push('\u{fffd}') }
    o
}
fn text(bs: &[u8]) -> Cow<'_, str> { match std::str::from_utf8(bs) { Ok(s) => Cow::Borrowed(s), Err(_) => Cow::Owned(decode(bs)) } }

fn add<'a>(st: &mut Vec<Vec<Sx<'a>>>, x: Sx<'a>) { match st.last_mut() { Some(t) => t.push(x), None => st.push(vec![x]) } }

pub fn parse(bs: &[u8]) -> Sx<'_> {
    let mut st: Vec<Vec<Sx>> = vec![vec![]];
    let (mut i, n) = (0, bs.len());
    while i < n {
        let c = bs[i];
        if c <= 32 { i += 1 }
        else if c == b'(' { if st.len() > DEEPEST { return Sx::End } st.push(Vec::with_capacity(4)); i += 1 }
        else if c == b')' { if let Some(top) = st.pop() { add(&mut st, Sx::List(top)) } i += 1 }
        else if c == b'"' {
            let start = i + 1;
            let mut j = start;
            while j < n && bs[j] != b'"' && bs[j] != b'\\' { j += 1 }
            if j >= n { break } // cut in a string: Lx.fin keeps nothing of it
            if bs[j] == b'"' { add(&mut st, Sx::Str(text(&bs[start..j]))); i = j + 1; continue }
            let mut acc = bs[start..j].to_vec();
            let mut closed = false;
            while j < n {
                let b = bs[j];
                if b == b'\\' { j += 1; if j < n { acc.push(if bs[j] == b'n' { 10 } else { bs[j] }); j += 1 } }
                else if b == b'"' { j += 1; closed = true; break }
                else { acc.push(b); j += 1 }
            }
            if !closed { break }
            add(&mut st, Sx::Str(Cow::Owned(match String::from_utf8(acc) { Ok(s) => s, Err(e) => decode(e.as_bytes()) })));
            i = j;
        } else {
            let start = i;
            while i < n && bs[i] > 32 && !matches!(bs[i], b'(' | b')' | b'"') { i += 1 }
            add(&mut st, Sx::Atom(text(&bs[start..i])));
        }
    }
    if st.len() == 1 && st[0].len() == 1 { st.pop().unwrap().pop().unwrap() } else { Sx::End }
}

impl<'a> Sx<'a> {

    pub fn name(&self) -> &str { match self { Sx::List(v) => match v.first() { Some(Sx::Atom(s)) => &**s, _ => "" }, _ => "" } }

    pub fn args(&self) -> &[Sx<'a>] { match self { Sx::List(v) if !v.is_empty() => &v[1..], _ => &[] } }
    pub fn text(&self) -> &str { match self { Sx::Atom(s) | Sx::Str(s) => &**s, _ => "" } }

    pub fn get(&self, name: &str) -> &Sx<'a> { self.args().iter().find(|x| x.name() == name).unwrap_or(&END) }

    pub fn arg(&self, i: usize) -> &str { self.args().get(i).map(|x| x.text()).unwrap_or("") }

    pub fn f(&self, i: usize) -> f32 { fl::num(self.arg(i)) }

    pub fn attr(&self, name: &str) -> &str { self.get(name).arg(0) }
    pub fn all<'s>(&'s self, name: &'s str) -> impl Iterator<Item = &'s Sx<'a>> + 's { self.args().iter().filter(move |x| x.name() == name) }
}
