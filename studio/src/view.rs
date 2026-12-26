//! Drawings in a compact form for the screens, and what is under a point on them.
use descant_engine::{
    engrave::{glyphs, Anchor, Face, Layout, Op, Page, Tag},
    model::*,
};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Symbol names in the order drawings number them.
pub fn symbols() -> &'static [(&'static str, &'static str)] {
    static S: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();
    S.get_or_init(|| {
        let mut v: Vec<(&str, &str)> = glyphs().iter().map(|(a, b)| (&**a, &**b)).collect();
        v.sort_unstable();
        v
    })
}
struct Out(Vec<u8>);
impl Out {
    fn f(&mut self, v: &[f64]) {
        for x in v {
            self.0.extend((*x as f32).to_le_bytes());
        }
    }
    fn n16(&mut self, v: usize) {
        self.0.extend((v as u16).to_le_bytes());
    }
    fn n32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }
    fn t(&mut self, v: T) {
        self.0.extend(v.to_le_bytes());
    }
}
/// Every page as little-endian bytes; `Picture.kt` reads them.
pub fn encode(l: &Layout, s: &Score) -> Vec<u8> {
    static NO: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
    let no = NO.get_or_init(|| {
        symbols()
            .iter()
            .enumerate()
            .map(|(i, x)| (x.0, i))
            .collect()
    });
    let mut o = Out(vec![]);
    o.f(&[l.space_mm]);
    o.n32(l.pages.len() as u32);
    for p in &l.pages {
        o.f(&[p.w, p.h]);
        let ops: Vec<&Op> = p
            .ops
            .iter()
            .filter(|x| !matches!(x, Op::Tag(Tag::Head { .. })))
            .collect();
        o.n32(ops.len() as u32);
        for x in ops {
            match x {
                Op::Glyph(g, x, y, k) => {
                    o.0.push(0);
                    o.n16(no.get(g).copied().unwrap_or(0xFFFF));
                    o.f(&[*x, *y, *k]);
                }
                Op::Line(a, b, c, d, w) => {
                    o.0.push(1);
                    o.f(&[*a, *b, *c, *d, *w]);
                }
                Op::Poly(v) => {
                    o.0.push(2);
                    o.n16(v.len());
                    v.iter().for_each(|p| o.f(&[p.0, p.1]));
                }
                Op::Arc(a, b, c, d, h) => {
                    o.0.push(3);
                    o.f(&[*a, *b, *c, *d, *h]);
                }
                Op::Text {
                    x,
                    y,
                    size,
                    anchor,
                    face,
                    s,
                } => {
                    o.0.push(4);
                    o.f(&[*x, *y, *size]);
                    o.0.push(match anchor {
                        Anchor::Start => 0,
                        Anchor::Middle => 1,
                        Anchor::End => 2,
                    });
                    o.0.push(match face {
                        Face::Roman => 0,
                        Face::Bold => 1,
                        Face::Italic => 2,
                        Face::Chord => 3,
                    });
                    let mut n = s.len().min(60_000);
                    while !s.is_char_boundary(n) {
                        n -= 1;
                    }
                    o.n16(n);
                    o.0.extend(&s.as_bytes()[..n]);
                }
                Op::Tag(Tag::Event { part, lane, t }) => {
                    let dur = s
                        .part(*part)
                        .and_then(|p| p.voices.get(lane))
                        .and_then(|v| v.events.get(t))
                        .map_or(0, |e| e.dur);
                    o.0.push(5);
                    o.n32(*part);
                    o.0.extend([lane.0, lane.1]);
                    o.t(*t);
                    o.t(dur);
                }
                Op::Tag(Tag::End) => o.0.push(6),
                Op::Tag(Tag::Staff {
                    part,
                    staff,
                    x0,
                    x1,
                    y,
                }) => {
                    o.0.push(7);
                    o.n32(*part);
                    o.0.push(*staff);
                    o.f(&[*x0, *x1, *y]);
                }
                Op::Tag(Tag::Time { t, x }) => {
                    o.0.push(8);
                    o.t(*t);
                    o.f(&[*x]);
                }
                Op::Tag(Tag::System { y0, y1 }) => {
                    o.0.push(9);
                    o.f(&[*y0, *y1]);
                }
                Op::Tag(Tag::Head { .. }) => {}
            }
        }
    }
    o.0
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Note {
        part: u32,
        lane: Lane,
        t: T,
        note: usize,
    },
    /// On or near a staff: `space` is how many half spaces below the top line.
    Staff {
        part: u32,
        staff: u8,
        /// Between which columns, and how far along.
        t: T,
        /// The nearest column, when the point is close to one.
        near: Option<T>,
        half: i32,
    },
}
/// The moments of the line of music nearest to `y`, left to right.
pub fn times(p: &Page, y: f64) -> Vec<(T, f64)> {
    let mut best = (f64::INFINITY, vec![]);
    let mut here: Option<(f64, Vec<(T, f64)>)> = None;
    let mut close = |h: Option<(f64, Vec<(T, f64)>)>| {
        if let Some((d, v)) = h {
            if d < best.0 && !v.is_empty() {
                best = (d, v);
            }
        }
    };
    for o in &p.ops {
        match o {
            Op::Tag(Tag::System { y0, y1 }) => {
                close(here.take());
                here = Some(((y0 - y).max(y - y1).max(0.0), vec![]));
            }
            Op::Tag(Tag::Time { t, x }) => {
                if let Some(h) = &mut here {
                    h.1.push((*t, *x));
                }
            }
            _ => {}
        }
    }
    close(here);
    best.1.sort_by(|a, b| a.1.total_cmp(&b.1));
    best.1
}
fn time_at(v: &[(T, f64)], x: f64) -> (T, Option<T>) {
    let Some(first) = v.first() else {
        return (0, None);
    };
    let near = v
        .iter()
        .min_by(|a, b| (a.1 - x - 0.5).abs().total_cmp(&(b.1 - x - 0.5).abs()))
        .filter(|c| (c.1 + 0.5 - x).abs() < 1.4)
        .map(|c| c.0);
    if x <= first.1 {
        return (first.0, Some(first.0));
    }
    for w in v.windows(2) {
        if x < w[1].1 {
            let f = (x - w[0].1) / (w[1].1 - w[0].1).max(0.01);
            return (w[0].0 + ((w[1].0 - w[0].0) as f64 * f) as T, near);
        }
    }
    (v[v.len() - 1].0, near)
}
pub fn hit(p: &Page, x: f64, y: f64) -> Option<Hit> {
    let mut best: Option<(f64, Hit)> = None;
    let mut ev = None;
    let mut staff: Option<(f64, u32, u8, f64)> = None;
    for o in &p.ops {
        match o {
            Op::Tag(Tag::Event { part, lane, t }) => ev = Some((*part, *lane, *t)),
            Op::Tag(Tag::Head {
                note,
                x: a,
                y: b,
                w,
            }) => {
                let d = ((x - a - w / 2.0) / 1.1).hypot((y - b) / 0.75);
                if let Some((part, lane, t)) = ev.filter(|_| d < 1.0) {
                    if best.is_none_or(|b| d < b.0) {
                        best = Some((
                            d,
                            Hit::Note {
                                part,
                                lane,
                                t,
                                note: *note,
                            },
                        ));
                    }
                }
            }
            Op::Tag(Tag::Staff {
                part,
                staff: no,
                x0,
                x1,
                y: top,
            }) => {
                let d = (top - y).max(y - top - 4.0).max(0.0);
                if x >= x0 - 2.0 && x <= x1 + 2.0 && d < 6.0 && staff.is_none_or(|s| d < s.0) {
                    staff = Some((d, *part, *no, *top));
                }
            }
            _ => {}
        }
    }
    if let Some(b) = best {
        return Some(b.1);
    }
    let (_, part, no, top) = staff?;
    let (t, near) = time_at(&times(p, top + 2.0), x);
    Some(Hit::Staff {
        part,
        staff: no,
        t,
        near,
        half: ((y - top) * 2.0).round() as i32,
    })
}
/// The passage between two points on one line of music, from column to column.
pub fn sweep(p: &Page, y: f64, x0: f64, x1: f64) -> Option<(T, T)> {
    let v = times(p, y);
    let (x0, x1) = (x0.min(x1), x0.max(x1));
    let from = v.iter().rfind(|c| c.1 <= x0 + 0.6).or(v.first())?.0;
    let to = v
        .iter()
        .find(|c| c.1 >= x1 - 0.4 && c.0 > from)
        .or(v.last())?
        .0;
    (to > from).then_some((from, to))
}
/// Staves touched between two heights.
pub fn staves(p: &Page, y0: f64, y1: f64) -> Vec<(u32, u8)> {
    let (y0, y1) = (y0.min(y1), y0.max(y1));
    let mut v = vec![];
    for o in &p.ops {
        if let Op::Tag(Tag::Staff { part, staff, y, .. }) = o {
            if *y <= y1 + 1.5 && y + 4.0 >= y0 - 1.5 && !v.contains(&(*part, *staff)) {
                v.push((*part, *staff));
            }
        }
    }
    v
}
