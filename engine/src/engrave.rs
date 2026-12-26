//! Lays a score out as printed pages, or as one endless ribbon for writing on.
//!
//! All measurements are in staff spaces (the gap between two staff lines); y grows downwards.
use crate::model::*;
use crate::musicxml::{grace_key, grace_pitches, pitches, written_key};
use crate::notate::{self, Item};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

#[derive(Clone, Debug)]
pub enum Op {
    Glyph(&'static str, f64, f64, f64),
    Line(f64, f64, f64, f64, f64),
    Poly(Vec<(f64, f64)>),
    /// A slur or tie: ends, bulge (negative is up), thickness.
    Arc(f64, f64, f64, f64, f64),
    Text {
        x: f64,
        y: f64,
        size: f64,
        anchor: Anchor,
        face: Face,
        s: String,
    },
    /// Draws nothing: says what the shapes around it are, so that a screen can be clicked on.
    Tag(Tag),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tag {
    /// The shapes up to `End` belong to this note or chord.
    Event {
        part: u32,
        lane: Lane,
        t: T,
    },
    End,
    /// One notehead of the event being drawn: which note of the chord, its left edge, middle and width.
    Head {
        note: usize,
        x: f64,
        y: f64,
        w: f64,
    },
    /// Five lines from `x0` to `x1`, the top one at `y`.
    Staff {
        part: u32,
        staff: u8,
        x0: f64,
        x1: f64,
        y: f64,
    },
    /// Where a moment stands on the line of music described by the last `System`.
    Time {
        t: T,
        x: f64,
    },
    /// Top and bottom staff lines of a line of music.
    System {
        y0: f64,
        y1: f64,
    },
}
impl Tag {
    fn moved(self, dx: f64, dy: f64) -> Tag {
        match self {
            Tag::Head { note, x, y, w } => Tag::Head {
                note,
                x: x + dx,
                y: y + dy,
                w,
            },
            Tag::Staff {
                part,
                staff,
                x0,
                x1,
                y,
            } => Tag::Staff {
                part,
                staff,
                x0: x0 + dx,
                x1: x1 + dx,
                y: y + dy,
            },
            Tag::Time { t, x } => Tag::Time { t, x: x + dx },
            Tag::System { y0, y1 } => Tag::System {
                y0: y0 + dy,
                y1: y1 + dy,
            },
            x => x,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face {
    Roman,
    Bold,
    Italic,
    Chord,
}

#[derive(Clone, Debug)]
pub struct Page {
    pub w: f64,
    pub h: f64,
    pub ops: Vec<Op>,
    pub systems: usize,
}
#[derive(Clone, Debug)]
pub struct Options {
    /// Paper in millimetres.
    pub paper: (f64, f64),
    /// Staff height in millimetres; 7 is normal for parts, 4 to 5 for full scores.
    pub staff_mm: f64,
    /// Only these parts, or all of them.
    pub parts: Option<Vec<u32>>,
    /// Show every instrument at sounding pitch.
    pub concert: bool,
    /// Leave out staves that rest for a whole line, after the first.
    pub hide_empty: bool,
    pub ribbon: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            paper: (215.9, 279.4),
            staff_mm: 7.0,
            parts: None,
            concert: false,
            hide_empty: true,
            ribbon: false,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Layout {
    pub pages: Vec<Page>,
    pub space_mm: f64,
}

/// Advance widths of the printable ASCII letters in Source Serif 4, in thousandths of the type size.
const ADV: [u16; 95] = [
    237, 289, 381, 525, 518, 932, 728, 182, 362, 362, 458, 534, 302, 320, 302, 341, 529, 529, 529,
    529, 529, 529, 529, 529, 529, 529, 302, 302, 534, 534, 534, 414, 834, 712, 653, 662, 739, 638,
    612, 723, 814, 376, 381, 710, 618, 935, 768, 738, 621, 738, 690, 544, 632, 758, 709, 1005, 672,
    667, 586, 335, 341, 335, 534, 514, 400, 541, 619, 520, 614, 533, 369, 557, 641, 329, 303, 594,
    329, 955, 643, 579, 622, 601, 456, 465, 359, 628, 579, 836, 569, 586, 490, 359, 290, 359, 534,
];
fn text_w(s: &str, size: f64) -> f64 {
    s.chars()
        .map(|c| match c as u32 {
            n @ 32..=126 => ADV[n as usize - 32] as f64,
            0x2018 | 0x2019 => 260.0,
            0x300..=0x36f => 0.0,
            0xc0..=0xde => 680.0,
            0xdf..=0x24f => 540.0,
            0x2014 => 900.0,
            n if n >= 0x1100 => 1000.0,
            _ => 560.0,
        })
        .sum::<f64>()
        * size
        / 1000.0
}
struct Staff<'a> {
    part: &'a Part,
    no: u8,
    clefs: BTreeMap<T, Clef>,
    written: Interval,
    lanes: Vec<(u8, &'a Voice, Vec<Vec<Item>>)>,
    rests: Vec<bool>,
    has_octaves: bool,
    /// The bars as this player reads them.
    bars: Vec<Bar>,
}
impl Staff<'_> {
    fn clef_at(&self, t: T) -> Clef {
        self.clefs
            .range(..=t)
            .next_back()
            .map_or(Clef::Treble, |c| *c.1)
    }
    fn changes_meter(&self, b: usize) -> bool {
        b > 0 && self.bars[b].meter != self.bars[b - 1].meter
    }
    /// Octaves that notes starting at `t` are printed below where they sound.
    fn octave(&self, t: T) -> i8 {
        let lines = self.part.marks.range(..=t).flat_map(|m| m.1);
        let mut by = 0;
        for m in lines {
            if let Mark::Octave { staff, shift, end } = m {
                if *staff == self.no && *end > t {
                    by = *shift;
                }
            }
        }
        by
    }
    /// Pitches as printed on this staff.
    fn shown(&self, v: &Voice, ev: T, it: &Item) -> Vec<(Pitch, bool)> {
        let mut p = pitches(v, ev, it, self.written);
        if self.has_octaves {
            let by = self.octave(ev);
            p.iter_mut().for_each(|x| x.0.oct -= by);
        }
        p
    }
    fn shown_grace(&self, ev: T, g: &Grace) -> Vec<(Pitch, bool)> {
        let mut p = grace_pitches(g, self.written);
        if self.has_octaves {
            let by = self.octave(ev);
            p.iter_mut().for_each(|x| x.0.oct -= by);
        }
        p
    }
}
/// Size of grace notes, cues and clef changes beside normal ones.
const SMALL: f64 = 0.66;
const CLEF_W: f64 = 2.3;
/// Room for the grace notes before one event.
fn grace_w(accs: &Accs, at: (usize, usize, usize, usize), e: &Event) -> f64 {
    if e.grace.is_empty() {
        return 0.0;
    }
    0.35 + e
        .grace
        .iter()
        .enumerate()
        .map(|(g, gr)| grace_step(accs, at, g, gr).1)
        .sum::<f64>()
}
/// Room for one grace note: its accidentals, and everything.
fn grace_step(accs: &Accs, at: (usize, usize, usize, usize), g: usize, gr: &Grace) -> (f64, f64) {
    let a = (0..gr.notes.len())
        .filter_map(|k| accs.get(&(at.0, at.1, at.2, at.3, grace_key(g, k))))
        .map(|a| acc_w(*a) * SMALL + 0.15)
        .fold(0.0, f64::max);
    let second = gr.notes.windows(2).any(|w| w[1].dia() - w[0].dia() == 1);
    let flag = if gr.value >= 8 { 0.35 } else { 0.1 };
    (a, a + HEAD * SMALL * if second { 2.0 } else { 1.0 } + flag)
}
/// How far heads reach left of the column: in a stem-down chord with a second, one head crosses over.
fn crossed(ps: &[(Pitch, bool)], it: &Item, mid: i32, two: bool, li: usize) -> f64 {
    if !ps.windows(2).any(|w| w[1].0.dia() - w[0].0.dia() <= 1) {
        return 0.0;
    }
    let up = if two {
        li.is_multiple_of(2)
    } else {
        // A beam can turn the stem either way, so keep room.
        it.beam.is_none() && ps[0].0.dia() + ps[ps.len() - 1].0.dia() < 2 * mid
    };
    if up {
        0.0
    } else {
        HEAD - 0.1
    }
}
/// Width of a stack of accidentals.
fn accs_w(v: &[(f64, i8)]) -> f64 {
    let n = acc_cols(v).iter().map(|x| x.2 + 1).max().unwrap_or(0);
    v.iter().map(|x| acc_w(x.1)).fold(0.0, f64::max) * n as f64 + if n > 0 { 0.25 } else { 0.0 }
}
/// Horizontal plan for a bar, or for a run of silent bars in a part.
struct Col {
    t: T,
    left: f64,
    right: f64,
    dur: T,
}
struct Cell {
    bars: (usize, usize),
    cols: Vec<Col>,
    min: Vec<f64>,
    ideal: Vec<f64>,
    head: f64,
    new_key: bool,
    new_meter: bool,
    tail: f64,
}
impl Cell {
    fn min_w(&self) -> f64 {
        self.head + self.min.iter().sum::<f64>() + self.tail
    }
    fn at(&self, f: f64) -> f64 {
        self.head
            + self
                .min
                .iter()
                .zip(&self.ideal)
                .map(|(m, i)| m.max(i * f))
                .sum::<f64>()
            + self.tail
    }
}
const HEAD: f64 = 1.18;
const LYR: f64 = 2.15;
fn ideal(d: T) -> f64 {
    3.3 * (d as f64 / Q as f64).max(0.06).powf(0.56)
}
fn key_w(k: i8) -> f64 {
    if k == 0 {
        0.0
    } else {
        k.unsigned_abs() as f64 * 1.02 + 0.7
    }
}

pub fn layout(s: &Score, o: &Options) -> Layout {
    let space_mm = o.staff_mm / 4.0;
    let (pw, ph) = (o.paper.0 / space_mm, o.paper.1 / space_mm);
    let margin = 15.0 / space_mm;
    let bars = s.bars();
    let sel: Vec<&Part> = s
        .parts
        .iter()
        .filter(|p| o.parts.as_ref().is_none_or(|x| x.contains(&p.id)))
        .collect();
    let mut staves: Vec<Staff> = vec![];
    for p in &sel {
        let own = p.bars(&bars);
        for no in 0..p.clefs.len() {
            let mut lanes: Vec<_> = p
                .voices
                .iter()
                .filter(|(l, _)| l.0 as usize == no)
                .map(|(l, v)| (l.1, v, notate::voice(&own, v, l.1 == 0)))
                .collect();
            lanes.sort_by_key(|l| l.0);
            let rests = (0..bars.len())
                .map(|b| {
                    lanes
                        .iter()
                        .all(|l| l.2[b].iter().all(|i| i.event.is_none()))
                })
                .collect();
            staves.push(Staff {
                part: p,
                no: no as u8,
                clefs: p.clef_line(no as u8),
                has_octaves: p
                    .marks
                    .values()
                    .flatten()
                    .any(|m| matches!(m, Mark::Octave { staff, .. } if *staff as usize == no)),
                written: if o.concert {
                    octaves_only(p.transpose).inverse()
                } else {
                    p.transpose.inverse()
                },
                lanes,
                rests,
                bars: own.clone(),
            });
        }
    }
    if staves.is_empty() {
        return Layout {
            pages: vec![Page {
                w: pw,
                h: ph,
                ops: vec![],
                systems: 0,
            }],
            space_mm,
        };
    }
    let single = sel.len() == 1 && !o.ribbon;
    let accs = all_accidentals(&staves, &bars, o.concert);
    let cells = plan(s, &staves, &bars, single, &accs, o);

    // Break into lines: the choice that keeps spacing most even over the whole piece.
    let long = staves
        .iter()
        .map(|x| text_w(&x.part.name, 2.0))
        .fold(0.0, f64::max);
    let short = staves
        .iter()
        .map(|x| text_w(&x.part.short, 2.0))
        .fold(0.0, f64::max);
    let solo = sel.len() == 1;
    let indent = |first: bool| {
        if solo {
            if first {
                4.0
            } else {
                0.0
            }
        } else {
            (if staves.iter().any(|x| x.no > 0) {
                3.2
            } else {
                2.2
            }) + if first { long } else { short }
        }
    };
    let prefix = |b: usize, first: bool| {
        let k = staves
            .iter()
            .map(|x| key_w(key_for(x, bars[b].key, o.concert)))
            .fold(0.0, f64::max);
        4.1 + k
            + if first || new_meter(&staves, b) {
                3.0
            } else {
                0.0
            }
    };
    let width = pw - 2.0 * margin;
    let n = cells.len();
    let mut lines: Vec<(usize, usize)> = vec![];
    if o.ribbon {
        lines.push((0, n));
    } else {
        let mut best = vec![(f64::INFINITY, 0usize); n + 1];
        best[0].0 = 0.0;
        for i in 0..n {
            if best[i].0.is_infinite() {
                continue;
            }
            let room = width - indent(i == 0) - prefix(cells[i].bars.0, i == 0);
            let (mut min, mut nat) = (0.0, 0.0);
            for j in i..n {
                // Signatures at the start of a line are in the prefix.
                let trim = if j == i { cells[j].head - 0.9 } else { 0.0 };
                min += cells[j].min_w() - trim;
                nat += cells[j].at(1.0) - trim;
                if min > room && j > i {
                    break;
                }
                let r = room / nat;
                let last = j + 1 == n;
                let bad = if last && r > 1.0 {
                    ((r - 1.0).min(3.0) * 0.15).powi(2)
                } else if r >= 1.0 {
                    (r - 1.0).powi(2)
                } else {
                    (2.2 * (1.0 / r - 1.0)).powi(2)
                } + if min > room { 50.0 } else { 0.0 };
                let c = best[i].0 + bad + 0.002;
                if c < best[j + 1].0 {
                    best[j + 1] = (c, i);
                }
            }
        }
        let mut j = n;
        while j > 0 {
            lines.push((best[j].1, j));
            j = best[j].1;
        }
        lines.reverse();
    }

    let mut systems: Vec<(Vec<Op>, f64, f64)> = vec![]; // ops, height above the first line, total height
    for (li, &(a, b)) in lines.iter().enumerate() {
        let first = li == 0;
        let pre = prefix(cells[a].bars.0, first);
        let ind = indent(first);
        let room = width - ind - pre;
        let trim = cells[a].head - 0.9;
        let w_at = |f: f64| cells[a..b].iter().map(|c| c.at(f)).sum::<f64>() - trim;
        let mut f = 1.0;
        if !o.ribbon {
            let (mut lo, mut hi) = (0.0, 12.0);
            for _ in 0..48 {
                f = (lo + hi) / 2.0;
                if w_at(f) > room {
                    hi = f
                } else {
                    lo = f
                }
            }
            // A short last line keeps its natural spacing instead of being pulled across the page.
            if li + 1 == lines.len() && f > 1.7 {
                f = 1.35;
            }
        }
        let make = |spread: f64| {
            system(
                s,
                o,
                &staves,
                &bars,
                &cells[a..b],
                &accs,
                f,
                pre,
                ind,
                first,
                li + 1 == lines.len(),
                &sel,
                spread,
            )
        };
        let mut sy = make(0.0);
        // A score that only fits one line to a page opens its staves out to use the whole height.
        if !o.ribbon && sel.len() > 4 {
            let room = ph - 2.0 * margin - 1.5 - if first { 9.5 } else { 0.0 };
            if sy.2 * 2.0 + 4.5 > room {
                let extra = (room - sy.2) / (sy.3.max(2) - 1) as f64;
                if extra > 0.0 {
                    sy = make(extra.min(6.5));
                }
            }
        }
        systems.push((sy.0, sy.1, sy.2));
    }

    // Fill pages from the top, then share out what is left.
    let mut pages = vec![];
    let head = |first: bool| {
        if first && !o.ribbon {
            let mut h = 0.0;
            if !s.title.is_empty() {
                h += 6.5;
            }
            if !s.composer.is_empty() || single {
                h += 3.0;
            }
            h
        } else {
            0.0
        }
    };
    if o.ribbon {
        let (ops, up, h) = systems.pop().unwrap();
        let w = extent(&ops).2 + 2.0;
        return Layout {
            pages: vec![Page {
                w,
                h: h + 4.0,
                ops: moved(ops, 1.5, up + 2.0),
                systems: 1,
            }],
            space_mm,
        };
    }
    let mut i = 0;
    while i < systems.len() {
        let top = margin + head(i == 0);
        let bottom = ph - margin - 1.5;
        let mut used = 0.0;
        let mut j = i;
        while j < systems.len() && (j == i || used + 4.5 + systems[j].2 <= bottom - top) {
            used += systems[j].2 + if j > i { 4.5 } else { 0.0 };
            j += 1;
        }
        // Avoid one lonely line on the last page.
        if j < systems.len() && j + 1 == systems.len() && j - i > 3 {
            j -= 1;
            used -= systems[j].2 + 4.5;
        }
        let left = bottom - top - used;
        let gap = 4.5
            + if j - i > 1 {
                (left / (j - i - 1) as f64)
                    .min(if j == systems.len() { 5.0 } else { 14.0 })
                    .max(0.0)
            } else {
                0.0
            };
        let mut ops = vec![];
        if i == 0 {
            if !s.title.is_empty() {
                ops.push(Op::Text {
                    x: pw / 2.0,
                    y: margin + 3.0,
                    size: 4.6,
                    anchor: Anchor::Middle,
                    face: Face::Bold,
                    s: s.title.clone(),
                });
            }
            let y = top - 2.2;
            if !s.composer.is_empty() {
                ops.push(Op::Text {
                    x: pw - margin,
                    y,
                    size: 2.3,
                    anchor: Anchor::End,
                    face: Face::Roman,
                    s: s.composer.clone(),
                });
            }
            if single && o.parts.is_some() {
                ops.push(Op::Text {
                    x: margin,
                    y,
                    size: 2.5,
                    anchor: Anchor::Start,
                    face: Face::Bold,
                    s: sel[0].name.clone(),
                });
            }
        } else {
            let label = if single {
                format!("{}, {}", s.title, sel[0].name)
            } else {
                s.title.clone()
            };
            ops.push(Op::Text {
                x: pw / 2.0,
                y: margin - 2.0,
                size: 1.8,
                anchor: Anchor::Middle,
                face: Face::Italic,
                s: label,
            });
        }
        ops.push(Op::Text {
            x: pw / 2.0,
            y: ph - margin + 2.6,
            size: 1.8,
            anchor: Anchor::Middle,
            face: Face::Roman,
            s: format!("{}", pages.len() + 1),
        });
        let mut y = top;
        for sy in &mut systems[i..j] {
            let sy = std::mem::take(sy);
            ops.extend(moved(sy.0, margin, y + sy.1));
            y += sy.2 + gap;
        }
        pages.push(Page {
            w: pw,
            h: ph,
            ops,
            systems: j - i,
        });
        i = j;
    }
    Layout { pages, space_mm }
}
/// In a concert-pitch score, piccolo and double bass still move by whole octaves.
fn new_meter(staves: &[Staff], b: usize) -> bool {
    staves.iter().any(|x| x.changes_meter(b))
}
fn octaves_only(i: Interval) -> Interval {
    if i.steps % 7 == 0 {
        i
    } else {
        Interval::default()
    }
}
fn key_for(st: &Staff, k: i8, concert: bool) -> i8 {
    if concert && !st.part.unpitched() {
        k
    } else {
        written_key(k, st.part)
    }
}

type Accs = HashMap<(usize, usize, usize, usize, usize), i8>; // staff, bar, lane, item, note
fn all_accidentals(staves: &[Staff], bars: &[Bar], concert: bool) -> Accs {
    let mut m = HashMap::new();
    for (si, st) in staves.iter().enumerate() {
        for (bi, b) in bars.iter().enumerate() {
            if st.rests[bi] {
                continue;
            }
            let (mut refs, mut list) = (vec![], vec![]);
            for (li, l) in st.lanes.iter().enumerate() {
                for (ii, it) in l.2[bi].iter().enumerate() {
                    if let Some(ev) = it.event {
                        if it.first {
                            for (g, gr) in l.1.events[&ev].grace.iter().enumerate() {
                                refs.push((li, ii, grace_key(g, 0)));
                                list.push((it, st.shown_grace(ev, gr)));
                            }
                        }
                        refs.push((li, ii, 0));
                        list.push((it, st.shown(l.1, ev, it)));
                    }
                }
            }
            for (r, a) in refs
                .iter()
                .zip(notate::accidentals(key_for(st, b.key, concert), &list))
            {
                for (k, a) in a.into_iter().enumerate() {
                    if let Some(a) = a {
                        m.insert((si, bi, r.0, r.1, r.2 + k), a);
                    }
                }
            }
        }
    }
    m
}
/// Stack accidentals into columns so none touch: top, bottom, next top …
fn acc_cols(ys: &[(f64, i8)]) -> Vec<(f64, i8, usize)> {
    let mut v: Vec<(f64, i8)> = ys.to_vec();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut order = vec![];
    let (mut a, mut b) = (0, v.len());
    while a < b {
        order.push(v[a]);
        a += 1;
        if a < b {
            b -= 1;
            order.push(v[b]);
        }
    }
    let mut cols: Vec<Vec<f64>> = vec![];
    order
        .into_iter()
        .map(|(y, k)| {
            let c = cols
                .iter()
                .position(|c| c.iter().all(|z| (z - y).abs() >= 2.9))
                .unwrap_or_else(|| {
                    cols.push(vec![]);
                    cols.len() - 1
                });
            cols[c].push(y);
            (y, k, c)
        })
        .collect()
}
fn acc_w(a: i8) -> f64 {
    match a {
        1 => 1.12,
        -1 => 1.02,
        0 => 0.86,
        2 => 1.2,
        _ => 1.75,
    }
}

/// Which bars can be drawn as one long rest in a single part.
fn silent_run(s: &Score, staves: &[Staff], bars: &[Bar], i: usize) -> usize {
    let quiet = |b: usize| {
        staves.iter().all(|x| x.rests[b])
            && !bars[b].pickup
            && staves[0]
                .part
                .marks
                .range(bars[b].start..bars[b].end)
                .next()
                .is_none()
            && s.chords.range(bars[b].start..bars[b].end).next().is_none()
            && staves.iter().all(|x| {
                x.clefs
                    .range(bars[b].start + 1..bars[b].end)
                    .next()
                    .is_none()
            })
    };
    if !quiet(i) {
        return 1;
    }
    let mut j = i + 1;
    while j < bars.len()
        && quiet(j)
        && bars[j].key == bars[i].key
        && bars[j].meter == bars[i].meter
        && !s.rehearsal.contains_key(&bars[j].start)
        && !s.tempos.contains_key(&bars[j].start)
        && !s.barlines.contains_key(&bars[j].start)
        && !s.signs.contains_key(&bars[j].start)
        && !new_meter(staves, j)
        && !s.endings.contains_key(&bars[j].start)
        && !s.endings.values().any(|e| e.end == bars[j].start)
        && !staves.iter().any(|x| x.clefs.contains_key(&bars[j].start))
    {
        j += 1;
    }
    j - i
}
fn plan(
    s: &Score,
    staves: &[Staff],
    bars: &[Bar],
    single: bool,
    accs: &Accs,
    o: &Options,
) -> Vec<Cell> {
    let mut cells = vec![];
    let mut bi = 0;
    while bi < bars.len() {
        let b = &bars[bi];
        let run = if single {
            silent_run(s, staves, bars, bi)
        } else {
            1
        };
        let new_key = bi > 0 && bars[bi - 1].key != b.key;
        let new_meter = new_meter(staves, bi);
        let mut head = 0.9;
        if new_key {
            head += staves
                .iter()
                .map(|x| {
                    key_w(key_for(x, b.key, o.concert)).max(key_w(key_for(
                        x,
                        bars[bi - 1].key,
                        o.concert,
                    )))
                })
                .fold(0.0, f64::max)
                + 0.4;
        }
        if new_meter {
            let wide = |x: &Staff| x.bars[bi].meter.num > 9 || x.bars[bi].meter.den > 9;
            head += if staves.iter().any(wide) { 4.2 } else { 2.6 };
        }
        if s.starts_repeat(b.start) {
            head += 1.4;
        }
        let close = bars[bi + run - 1].end;
        let turns = |t: T| t < s.end && staves.iter().any(|x| x.clefs.contains_key(&t));
        let tail =
            if s.ends_repeat(close) { 1.8 } else { 0.7 } + if turns(close) { CLEF_W } else { 0.0 };
        if run > 1 {
            cells.push(Cell {
                bars: (bi, bi + run),
                cols: vec![Col {
                    t: b.start,
                    left: 0.0,
                    right: 0.0,
                    dur: b.end - b.start,
                }],
                min: vec![9.0],
                ideal: vec![9.0 + (run as f64).sqrt()],
                head,
                new_key,
                new_meter,
                tail,
            });
            bi += run;
            continue;
        }
        let mut m: BTreeMap<T, (f64, f64)> = BTreeMap::new();
        m.insert(b.start, (0.0, HEAD));
        // Lyric half-widths, per staff and verse, in time order.
        type Widths = Vec<(T, f64, bool)>;
        let mut words: HashMap<(usize, usize, u8), Widths> = HashMap::new();
        for (si, st) in staves.iter().enumerate() {
            let two = st
                .lanes
                .iter()
                .filter(|l| l.2[bi].iter().any(|i| i.event.is_some()))
                .count()
                > 1;
            let mut at: BTreeMap<T, Vec<(f64, i8)>> = BTreeMap::new();
            let mut before: BTreeMap<T, f64> = BTreeMap::new();
            let mut cross: BTreeMap<T, f64> = BTreeMap::new();
            for (li, l) in st.lanes.iter().enumerate() {
                for (ii, it) in l.2[bi].iter().enumerate() {
                    if it.full_bar {
                        continue;
                    }
                    let e = m.entry(it.t).or_insert((0.0, HEAD));
                    let mut right = if it.base <= 1 { 1.7 } else { HEAD }
                        + it.dots as f64 * 0.65
                        + if it.dots > 0 { 0.35 } else { 0.0 }
                        + if two { 0.35 } else { 0.0 };
                    if it.event.is_some() && it.base >= 8 && it.beam.is_none() {
                        right = right.max(HEAD + 0.95);
                    }
                    e.1 = e.1.max(right);
                    if let Some(ev) = it.event {
                        let ev_ = &l.1.events[&ev];
                        if it.first {
                            let w = grace_w(accs, (si, bi, li, ii), ev_)
                                + if ev_.arts.contains(&Art::Arpeggio) {
                                    0.9
                                } else {
                                    0.0
                                };
                            let x = before.entry(it.t).or_insert(0.0f64);
                            *x = x.max(w);
                        }
                        let ps = st.shown(l.1, ev, it);
                        let mid = st.clef_at(it.t).bottom() + 4;
                        let x = cross.entry(it.t).or_insert(0.0f64);
                        *x = x.max(crossed(&ps, it, mid, two, li));
                        if ps.windows(2).any(|w| w[1].0.dia() - w[0].0.dia() == 1) {
                            e.1 = e.1.max(right + 1.1);
                        }
                        for (k, p) in ps.iter().enumerate() {
                            if let Some(a) = accs.get(&(si, bi, li, ii, k)) {
                                at.entry(it.t)
                                    .or_default()
                                    .push((-(p.0.dia() as f64) / 2.0, *a));
                            }
                        }
                        if it.first {
                            for ly in &ev_.lyrics {
                                words.entry((si, li, ly.verse)).or_default().push((
                                    it.t,
                                    text_w(&ly.text, LYR) / 2.0,
                                    ly.hyphen,
                                ));
                            }
                        }
                        if it.first {
                            if let Some(c) = (si == 0).then(|| s.chords.get(&it.t)).flatten() {
                                e.1 = e.1.max(text_w(c, 2.4) * 0.7);
                            }
                        }
                    }
                }
            }
            for (t, v) in at {
                *before.entry(t).or_insert(0.0) += accs_w(&v);
            }
            for (t, w) in cross {
                *before.entry(t).or_insert(0.0) += w;
            }
            for (t, w) in before {
                let e = m.get_mut(&t).unwrap();
                e.0 = e.0.max(w);
            }
        }
        for st in staves {
            for (&t, _) in st.clefs.range(b.start + 1..b.end) {
                m.entry(t).or_insert((0.0, HEAD));
            }
        }
        for (&t, e) in m.iter_mut() {
            if t > b.start && turns(t) {
                e.0 += CLEF_W;
            }
        }
        let ts: Vec<T> = m.keys().copied().collect();
        let cols: Vec<Col> = m
            .iter()
            .enumerate()
            .map(|(i, (&t, &(left, right)))| Col {
                t,
                left,
                right,
                dur: ts.get(i + 1).copied().unwrap_or(b.end) - t,
            })
            .collect();
        let mut min: Vec<f64> = (0..cols.len())
            .map(|i| cols[i].right + 0.35 + cols.get(i + 1).map_or(0.2, |c| c.left))
            .collect();
        let idl: Vec<f64> = cols
            .iter()
            .enumerate()
            .map(|(i, c)| ideal(c.dur) + cols.get(i + 1).map_or(0.0, |c| c.left * 0.6))
            .collect();
        for w in words.values() {
            for (i, a) in w.iter().enumerate() {
                let ca = ts.binary_search(&a.0).unwrap();
                let (cb, need) = match w.get(i + 1) {
                    Some(n) => (
                        ts.binary_search(&n.0).unwrap(),
                        a.1 + n.1 + if a.2 { 1.35 } else { 0.8 },
                    ),
                    None => (cols.len(), a.1 + 0.6),
                };
                let have: f64 = min[ca..cb].iter().sum();
                if have < need {
                    let add = (need - have) / (cb - ca).max(1) as f64;
                    for x in &mut min[ca..cb] {
                        *x += add;
                    }
                }
            }
        }
        let first_word = words
            .values()
            .filter_map(|w| w.first())
            .filter(|w| w.0 == b.start)
            .map(|w| w.1)
            .fold(0.0, f64::max);
        head += cols[0].left.max(first_word - 0.9).max(0.0);
        cells.push(Cell {
            bars: (bi, bi + 1),
            cols,
            min,
            ideal: idl,
            head,
            new_key,
            new_meter,
            tail,
        });
        bi += 1;
    }
    cells
}

fn moved(ops: Vec<Op>, dx: f64, dy: f64) -> Vec<Op> {
    ops.into_iter()
        .map(|o| match o {
            Op::Glyph(g, x, y, s) => Op::Glyph(g, x + dx, y + dy, s),
            Op::Line(a, b, c, d, w) => Op::Line(a + dx, b + dy, c + dx, d + dy, w),
            Op::Poly(v) => Op::Poly(v.into_iter().map(|p| (p.0 + dx, p.1 + dy)).collect()),
            Op::Arc(a, b, c, d, h) => Op::Arc(a + dx, b + dy, c + dx, d + dy, h),
            Op::Text {
                x,
                y,
                size,
                anchor,
                face,
                s,
            } => Op::Text {
                x: x + dx,
                y: y + dy,
                size,
                anchor,
                face,
                s,
            },
            Op::Tag(t) => Op::Tag(t.moved(dx, dy)),
        })
        .collect()
}
/// left, top, right, bottom
fn extent(ops: &[Op]) -> (f64, f64, f64, f64) {
    let mut r = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut add = |x: f64, y: f64| {
        r.0 = r.0.min(x);
        r.1 = r.1.min(y);
        r.2 = r.2.max(x);
        r.3 = r.3.max(y);
    };
    for o in ops {
        match o {
            Op::Glyph(g, x, y, s) => {
                let (u, d, w) = glyph_box(g);
                add(*x, y - u * s);
                add(x + w * s, y + d * s);
            }
            Op::Line(a, b, c, d, _) => {
                add(*a, *b);
                add(*c, *d);
            }
            Op::Poly(v) => v.iter().for_each(|p| add(p.0, p.1)),
            Op::Arc(a, b, c, d, h) => {
                add(*a, b.min(*d) + h.min(0.0) * 0.8);
                add(*c, b.max(*d) + h.max(0.0) * 0.8);
            }
            Op::Text {
                x,
                y,
                size,
                anchor,
                s,
                ..
            } => {
                let w = text_w(s, *size);
                let l = match anchor {
                    Anchor::Start => *x,
                    Anchor::Middle => x - w / 2.0,
                    Anchor::End => x - w,
                };
                add(l, y - size * 0.75);
                add(l + w, y + size * 0.22);
            }
            Op::Tag(_) => {}
        }
    }
    r
}
/// up, down, width
fn glyph_box(g: &str) -> (f64, f64, f64) {
    match g {
        "clefG" => (4.4, 2.7, 2.7),
        "clefG8" => (4.4, 3.6, 2.7),
        "clefG8a" => (5.3, 2.7, 2.7),
        "clefF8" => (1.1, 3.0, 2.8),
        "arp" => (1.2, 0.0, 0.5),
        "ped" => (2.2, 0.1, 4.1),
        "o8a" | "o8b" | "o15a" | "o15b" => (1.9, 0.1, 4.0),
        "mord" | "mordup" => (1.3, 0.3, 2.9),
        "caesura" => (2.1, 0.0, 1.6),
        "clefF" => (1.1, 2.6, 2.8),
        "clefC" => (2.0, 2.0, 2.8),
        x if x.starts_with("head") => (0.5, 0.5, 1.2),
        x if x.starts_with("dyn") => (1.1, 0.6, 1.3),
        x if x.starts_with("rest") => (1.5, 1.5, 1.1),
        x if x.starts_with("fu") => (0.0, 3.0, 1.1),
        x if x.starts_with("fd") => (3.0, 0.0, 1.1),
        "fermata" => (1.4, 0.1, 2.4),
        "trill" => (1.6, 0.1, 2.0),
        x if x.starts_with("acc") && x.len() < 6 => (1.4, 1.4, 1.0),
        _ => (0.8, 0.5, 1.0),
    }
}

/// Pairs of symbols printed on top of each other: heads, accidentals, rests, rolls and clefs.
/// A measure of layout quality; a few are unavoidable in dense music.
pub fn collisions(p: &Page) -> Vec<(&'static str, &'static str, f64, f64)> {
    // left, top, right, bottom, drawn a little tight so that touching does not count
    let mut v: Vec<(&'static str, [f64; 4])> = vec![];
    for o in &p.ops {
        let Op::Glyph(g, x, y, s) = o else { continue };
        let (l, u, r, d) = match *g {
            "head0" | "head1" => (0.15, 0.4, 1.5, 0.4),
            "head2" | "head4" => (0.15, 0.4, 1.05, 0.4),
            "acc1" | "acc0" => (0.15, 1.0, 0.8, 1.0),
            "accm1" | "accm2" => (0.15, 0.9, 0.8, 0.5),
            "acc2" => (0.15, 0.4, 0.9, 0.4),
            "rest4" | "rest8" | "rest16" => (0.15, 0.9, 0.9, 0.9),
            "arp" => (0.05, 1.0, 0.4, 0.0),
            "clefG" | "clefF" | "clefC" if *s < 0.9 => (0.3, 0.9, 2.4, 0.9),
            _ => continue,
        };
        v.push((g, [x + l * s, y - u * s, x + r * s, y + d * s]));
    }
    v.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    let mut out = vec![];
    for i in 0..v.len() {
        for j in i + 1..v.len() {
            let ((g, a), (h, b)) = (v[i], v[j]);
            if b[0] >= a[2] {
                break;
            }
            // Two voices may share one head.
            let shared = g.starts_with("head") && h.starts_with("head");
            if a[1] < b[3] && b[1] < a[3] && !shared && !(g == "arp" && h == "arp") {
                out.push((g, h, a[0], a[1]));
            }
        }
    }
    out
}

struct Placed {
    x: f64,
    top: f64,
    bot: f64,
    up: bool,
    li: usize,
    bi: usize,
    ii: usize,
    heads: Vec<(f64, f64, Pitch)>,
    w: f64,
    tip: f64,
    stem_x: f64,
}

#[allow(clippy::too_many_arguments)]
fn system(
    s: &Score,
    o: &Options,
    staves: &[Staff],
    bars: &[Bar],
    cells: &[Cell],
    accs: &Accs,
    f: f64,
    pre: f64,
    ind: f64,
    first: bool,
    last: bool,
    sel: &[&Part],
    spread: f64,
) -> (Vec<Op>, f64, f64, usize) {
    // Positions.
    let mut x = ind + pre;
    let mut pos: Vec<HashMap<T, f64>> = vec![];
    let mut edges = vec![(ind, x)]; // bar start, end
    edges.clear();
    for (ci, c) in cells.iter().enumerate() {
        let x0 = x;
        x += if ci == 0 {
            c.head - (c.head - 0.9) + (c.cols[0].left).max(0.0) * 0.0
        } else {
            c.head
        };
        if ci == 0 && c.head > 0.9 {
            let sig = if c.new_key || c.new_meter {
                0.0
            } else {
                c.head - 0.9
            };
            x += sig;
        }
        let mut m = HashMap::new();
        for (i, col) in c.cols.iter().enumerate() {
            m.insert(col.t, x);
            x += c.min[i].max(c.ideal[i] * f);
        }
        x += c.tail;
        pos.push(m);
        edges.push((x0, x));
    }
    let end_x = x;
    let (b0, b1) = (cells[0].bars.0, cells[cells.len() - 1].bars.1);
    let show: Vec<usize> = {
        let quiet = |p: u32| {
            staves
                .iter()
                .filter(|x| x.part.id == p)
                .all(|x| (b0..b1).all(|b| x.rests[b]))
        };
        let v: Vec<usize> = (0..staves.len())
            .filter(|&i| {
                first || !o.hide_empty || o.ribbon || sel.len() == 1 || !quiet(staves[i].part.id)
            })
            .collect();
        if v.is_empty() {
            vec![0]
        } else {
            v
        }
    };
    let mut drawn: Vec<(usize, Vec<Op>, f64, f64)> = vec![];
    for (n, &si) in show.iter().enumerate() {
        let ops = staff(
            s,
            o,
            &staves[si],
            si,
            bars,
            cells,
            accs,
            &pos,
            &edges,
            ind,
            end_x,
            first,
            n == 0,
        );
        let e = extent(&ops);
        drawn.push((si, ops, e.1.min(0.0), e.3.max(4.0)));
    }
    let mut ops = vec![];
    let mut ys = vec![];
    let mut y = 0.0;
    for i in 0..drawn.len() {
        if i > 0 {
            let same = staves[drawn[i].0].part.id == staves[drawn[i - 1].0].part.id;
            y += (drawn[i - 1].3 - drawn[i].2 + if same { 0.6 } else { 0.9 }).max(if same {
                9.0
            } else {
                9.5
            }) + if same { spread * 0.4 } else { spread };
        }
        ys.push(y);
    }
    let up = -drawn[0].2;
    let bottom = ys[ys.len() - 1] + drawn[drawn.len() - 1].3;
    // Barlines run through each family; braces join a player's staves; brackets join a family.
    let mut groups: Vec<(usize, usize, u8)> = vec![];
    let mut i = 0;
    while i < drawn.len() {
        let p = staves[drawn[i].0].part;
        let mut j = i;
        while j + 1 < drawn.len() && staves[drawn[j + 1].0].part.id == p.id {
            j += 1;
        }
        if j > i {
            groups.push((i, j, 0));
            i = j + 1;
            continue;
        }
        while j + 1 < drawn.len() {
            let q = staves[drawn[j + 1].0].part;
            if q.family == p.family && q.clefs.len() == 1 && q.family != "Other" {
                j += 1
            } else {
                break;
            }
        }
        groups.push((i, j, if j > i { 1 } else { 2 }));
        i = j + 1;
    }
    let line_end = ys[ys.len() - 1] + 4.0;
    ops.push(Op::Tag(Tag::System {
        y0: 0.0,
        y1: line_end,
    }));
    for (ci, c) in cells.iter().enumerate() {
        ops.extend(c.cols.iter().map(|k| {
            Op::Tag(Tag::Time {
                t: k.t,
                x: pos[ci][&k.t],
            })
        }));
        // The end of a line and the start of the next are the same moment in two places.
        if ci + 1 == cells.len() {
            ops.push(Op::Tag(Tag::Time {
                t: bars[c.bars.1 - 1].end,
                x: edges[ci].1,
            }));
        }
    }
    if drawn.len() > 1 {
        ops.push(Op::Line(ind, 0.0, ind, line_end, 0.16));
    }
    for &(a, b, k) in &groups {
        let (t, d) = (ys[a], ys[b] + 4.0);
        if k == 0 {
            ops.push(Op::Glyph(
                "brace",
                ind - 0.55 - 0.82 * (1.0 + ((d - t) / 4.0f64).ln().max(0.0) * 0.75),
                d,
                (d - t) / 4.0,
            ));
        }
        if k == 1 {
            ops.push(Op::Line(ind - 0.8, t - 0.3, ind - 0.8, d + 0.3, 0.45));
            for (y, s) in [(t - 0.3, -1.0), (d + 0.3, 1.0)] {
                ops.push(Op::Poly(vec![
                    (ind - 1.02, y),
                    (ind - 0.2, y + s * 0.25),
                    (ind + 0.35, y + s * 0.8),
                    (ind - 0.35, y + s * 0.42),
                    (ind - 1.02, y + s * 0.3),
                ]));
            }
        }
        let joined = k == 0 || (k == 1 && staves[drawn[a].0].part.family != "Voice");
        let spans: Vec<(f64, f64)> = if joined {
            vec![(t, d)]
        } else {
            (a..=b).map(|i| (ys[i], ys[i] + 4.0)).collect()
        };
        for (ci, c) in cells.iter().enumerate() {
            let xe = edges[ci].1;
            let kind = s.barlines.get(&bars[c.bars.1 - 1].end);
            let closes = kind.is_some_and(|k| k.ends());
            for &(t, d) in &spans {
                let ends = last && ci + 1 == cells.len();
                if ends || closes {
                    ops.push(Op::Line(xe - 0.85, t, xe - 0.85, d, 0.16));
                    ops.push(Op::Line(xe - 0.25, t, xe - 0.25, d, 0.5));
                } else if kind == Some(&Barline::Double) {
                    ops.push(Op::Line(xe - 0.5, t, xe - 0.5, d, 0.16));
                    ops.push(Op::Line(xe, t, xe, d, 0.16));
                } else {
                    ops.push(Op::Line(xe, t, xe, d, 0.16));
                }
                if s.starts_repeat(bars[c.bars.0].start) {
                    let xs = edges[ci].0 + if ci == 0 { 0.0 } else { 0.25 };
                    ops.push(Op::Line(xs, t, xs, d, 0.5));
                    ops.push(Op::Line(xs + 0.6, t, xs + 0.6, d, 0.16));
                }
            }
            for y in &ys[a..=b] {
                for dy in [1.5, 2.5] {
                    if closes {
                        ops.push(Op::Glyph("dot", xe - 1.65, y + dy, 1.0));
                    }
                    if s.starts_repeat(bars[c.bars.0].start) {
                        ops.push(Op::Glyph(
                            "dot",
                            edges[ci].0 + if ci == 0 { 0.9 } else { 1.15 },
                            y + dy,
                            1.0,
                        ));
                    }
                }
            }
        }
    }
    if sel.len() > 1 {
        let mut i = 0;
        while i < drawn.len() {
            let p = staves[drawn[i].0].part;
            let mut j = i;
            while j + 1 < drawn.len() && staves[drawn[j + 1].0].part.id == p.id {
                j += 1;
            }
            let nm = if first { &p.name } else { &p.short };
            ops.push(Op::Text {
                x: ind - if j > i { 2.9 } else { 1.9 },
                y: (ys[i] + ys[j]) / 2.0 + 2.65,
                size: 2.0,
                anchor: Anchor::End,
                face: Face::Roman,
                s: nm.clone(),
            });
            i = j + 1;
        }
    }
    if !first && b0 > 0 {
        ops.push(Op::Text {
            x: ind,
            y: drawn[0].2.clamp(-3.2, -1.2),
            size: 1.6,
            anchor: Anchor::Start,
            face: Face::Italic,
            s: bars[b0].number.to_string(),
        });
    }
    for ((_, o2, _, _), y) in drawn.into_iter().zip(&ys) {
        ops.extend(moved(o2, 0.0, *y));
    }
    let up = up.max(-extent(&ops).1);
    (ops, up, up + bottom, ys.len())
}

#[allow(clippy::too_many_arguments)]
fn staff(
    s: &Score,
    o: &Options,
    st: &Staff,
    si: usize,
    bars: &[Bar],
    cells: &[Cell],
    accs: &Accs,
    pos: &[HashMap<T, f64>],
    edges: &[(f64, f64)],
    ind: f64,
    end_x: f64,
    first: bool,
    top_staff: bool,
) -> Vec<Op> {
    let mut ops: Vec<Op> = (0..5)
        .map(|i| Op::Line(ind, i as f64, end_x, i as f64, 0.12))
        .collect();
    ops.push(Op::Tag(Tag::Staff {
        part: st.part.id,
        staff: st.no,
        x0: ind,
        x1: end_x,
        y: 0.0,
    }));
    let yof = |p: Pitch, t: T| 4.0 - (p.dia() - st.clef_at(t).bottom()) as f64 / 2.0;
    // Clef, key, meter.
    let b0 = &bars[cells[0].bars.0];
    let (cg, cy) = clef(st.clef_at(b0.start));
    ops.push(Op::Glyph(cg, ind + 0.55, cy, 1.0));
    let k0 = key_for(st, b0.key, o.concert);
    key(&mut ops, st.clef_at(b0.start), k0, 0, ind + 3.7);
    if first || st.changes_meter(cells[0].bars.0) {
        meter(
            &mut ops,
            &st.bars[cells[0].bars.0].meter,
            ind + 3.7 + key_max(st, b0.key, o) + 0.2,
        );
    }
    let mut placed: Vec<Placed> = vec![];
    // Middle, lowest and highest head of each grace note, by voice and main note.
    type Heads = Vec<(f64, f64, f64)>;
    let mut small_at: HashMap<(usize, T), Heads> = HashMap::new();
    for (ci, c) in cells.iter().enumerate() {
        let b = &bars[c.bars.0];
        if ci > 0 {
            let mut x = edges[ci].0 + 0.9 + if s.starts_repeat(b.start) { 1.4 } else { 0.0 };
            if c.new_key {
                let old = key_for(st, bars[c.bars.0 - 1].key, o.concert);
                let k = key_for(st, b.key, o.concert);
                key(&mut ops, st.clef_at(b.start), k, old, x);
                x += key_w(k).max(key_w(old)) + 0.3;
            }
            if st.changes_meter(c.bars.0) {
                meter(&mut ops, &st.bars[c.bars.0].meter, x);
            }
        }
        // A new clef goes before the barline, or before the note it is for; either way, small.
        let close = bars[c.bars.1 - 1].end;
        for (&t, &k) in st.clefs.range(b.start + 1..=close).filter(|x| *x.0 < s.end) {
            let (g, y) = clef(k);
            let x = if t == close {
                edges[ci].1 - c.tail + 0.1
            } else {
                let left = c.cols.iter().find(|x| x.t == t).map_or(0.0, |x| x.left);
                pos[ci][&t] - left
            };
            ops.push(Op::Glyph(g, x, y, 0.75));
        }
        if c.bars.1 - c.bars.0 > 1 {
            let (a, z) = (pos[ci][&b.start], edges[ci].1 - c.tail - 0.4);
            ops.push(Op::Line(a, 2.0, z, 2.0, 0.9));
            ops.push(Op::Line(a, 1.0, a, 3.0, 0.18));
            ops.push(Op::Line(z, 1.0, z, 3.0, 0.18));
            number(&mut ops, (c.bars.1 - c.bars.0) as u32, (a + z) / 2.0, -1.6);
            continue;
        }
        let bi = c.bars.0;
        let active = st
            .lanes
            .iter()
            .filter(|l| l.2[bi].iter().any(|i| i.event.is_some()))
            .count();
        let mut acc_here: BTreeMap<T, Vec<(f64, i8)>> = BTreeMap::new();
        let mut heads_at: HashMap<T, Vec<(i32, u16)>> = HashMap::new();
        let mut cross: HashMap<T, f64> = HashMap::new();
        // Where a rest must go to stay clear of what the other voices are playing meanwhile.
        let clear = |li: usize, it: &Item| -> f64 {
            let others = st.lanes.iter().enumerate().filter(|l| l.0 != li);
            let ys = others.flat_map(|(_, l)| {
                l.2[bi]
                    .iter()
                    .filter(|x| x.event.is_some() && x.t < it.t + it.dur && x.t + x.dur > it.t)
                    .filter(|x| x.t >= it.t || pos[ci][&it.t] - pos[ci][&x.t] < 2.0)
                    .flat_map(|x| st.shown(l.1, x.event.unwrap(), x))
                    .map(|p| yof(p.0, it.t))
            });
            // Whole spaces only, so that rests keep their place against the lines.
            if li.is_multiple_of(2) {
                ys.fold(-2.0f64, |a, y| a.min((y - 4.0).floor()))
            } else {
                ys.fold(2.0f64, |a, y| a.max(y.ceil()))
            }
        };
        if st.lanes.is_empty() {
            ops.push(Op::Glyph(
                "rest1",
                (edges[ci].0 + edges[ci].1) / 2.0 - 0.6,
                1.0,
                1.0,
            ));
        }
        for (li, l) in st.lanes.iter().enumerate() {
            let its = &l.2[bi];
            for (ii, it) in its.iter().enumerate() {
                if it.full_bar {
                    if active == 0 && li == 0 {
                        let c0 = pos[ci][&b.start];
                        ops.push(Op::Glyph("rest1", (c0 + edges[ci].1) / 2.0 - 0.9, 1.0, 1.0));
                    }
                    continue;
                }
                let x = pos[ci][&it.t];
                let Some(ev) = it.event else {
                    if li > 0 && it.tuplet.is_none() {
                        continue;
                    }
                    let dy = if active > 1 { clear(li, it) } else { 0.0 };
                    let g = rest(it.base);
                    ops.push(Op::Glyph(
                        g,
                        x,
                        if it.base == 1 { 1.0 } else { 2.0 } + dy,
                        1.0,
                    ));
                    for d in 0..it.dots {
                        ops.push(Op::Glyph("dot", x + 1.35 + d as f64 * 0.6, 1.5 + dy, 1.0));
                    }
                    placed.push(Placed {
                        x,
                        top: 1.0 + dy,
                        bot: 3.0 + dy,
                        up: li == 0,
                        li,
                        bi,
                        ii,
                        heads: vec![],
                        w: 1.1,
                        tip: 2.0 + dy,
                        stem_x: x + 0.55,
                    });
                    continue;
                };
                let ps = st.shown(l.1, ev, it);
                let mid = st.clef_at(it.t).bottom() + 4;
                let c = cross.entry(it.t).or_insert(0.0);
                *c = c.max(crossed(&ps, it, mid, active > 1, li));
                let mut hs: Vec<(f64, f64, Pitch)> =
                    ps.iter().map(|p| (x, yof(p.0, it.t), p.0)).collect();
                let w = if it.base <= 1 { 1.69 } else { HEAD };
                // Two voices that would touch: the lower one moves aside.
                if li > 0 {
                    if let Some(o2) = heads_at.get(&it.t) {
                        let clash = hs.iter().any(|h| {
                            o2.iter().any(|(d, bs)| {
                                let g = d - h.2.dia();
                                g == 1
                                    || g < 0 && g > -8
                                    || (g == 0
                                        && ((*bs <= 2) != (it.base <= 2)
                                            || *bs != it.base && (*bs <= 2 || it.base <= 2)))
                            })
                        });
                        if clash {
                            for h in &mut hs {
                                h.0 += w;
                            }
                        }
                    }
                }
                heads_at
                    .entry(it.t)
                    .or_default()
                    .extend(hs.iter().map(|h| (h.2.dia(), it.base)));
                for (k, h) in hs.iter().enumerate() {
                    if let Some(a) = accs.get(&(si, bi, li, ii, k)) {
                        acc_here.entry(it.t).or_default().push((h.1, *a));
                    }
                }
                let (top, bot) = (hs[hs.len() - 1].1, hs[0].1);
                let up = if active > 1 {
                    li % 2 == 0
                } else {
                    (top - 2.0) + (bot - 2.0) > 0.001
                };
                placed.push(Placed {
                    x: hs[0].0,
                    top,
                    bot,
                    up,
                    li,
                    bi,
                    ii,
                    heads: hs,
                    w,
                    tip: 0.0,
                    stem_x: 0.0,
                });
            }
        }
        // Rolls stand left of the accidentals, grace notes left of those.
        for (li, l) in st.lanes.iter().enumerate() {
            for (ii, it) in l.2[bi].iter().enumerate() {
                let Some(ev) = it.event.filter(|_| it.first) else {
                    continue;
                };
                let e = &l.1.events[&ev];
                let mut x = pos[ci][&it.t]
                    - cross.get(&it.t).copied().unwrap_or(0.0)
                    - acc_here.get(&it.t).map_or(0.0, |v| accs_w(v));
                if e.arts.contains(&Art::Arpeggio) {
                    let ps = st.shown(l.1, ev, it);
                    let ys: Vec<f64> = ps.iter().map(|p| yof(p.0, it.t)).collect();
                    let mut y = ys[0] + 0.5;
                    let top = ys[ys.len() - 1] - 0.3;
                    x -= 0.9;
                    while y > top {
                        ops.push(Op::Glyph("arp", x + 0.1, y, 1.0));
                        y -= 1.0;
                    }
                }
                if !e.grace.is_empty() {
                    let up = active < 2 || li % 2 == 0;
                    let main = placed.iter().rfind(|p| (p.li, p.bi, p.ii) == (li, bi, ii));
                    let to = main.map_or((x, 2.0), |p| (p.x + p.w / 2.0, p.bot));
                    let x0 = x - grace_w(accs, (si, bi, li, ii), e);
                    let y = |p: Pitch| yof(p, it.t);
                    let at = graces(
                        &mut ops,
                        st,
                        accs,
                        (si, bi, li, ii),
                        (ev, e),
                        x0,
                        up,
                        &y,
                        to,
                    );
                    small_at.insert((li, ev), at);
                }
            }
        }
        for (t, v) in acc_here {
            let x = pos[ci][&t] - cross.get(&t).copied().unwrap_or(0.0);
            for (y, a, col) in acc_cols(&v) {
                let g = acc_glyph(a);
                ops.push(Op::Glyph(g, x - 0.2 - acc_w(a) - col as f64 * 1.15, y, 1.0));
            }
        }
    }
    // Stems and beams.
    let item = |p: &Placed| &st.lanes[p.li].2[p.bi][p.ii];
    let drums = st.part.unpitched();
    let mut i = 0;
    let mut idx: Vec<usize> = (0..placed.len()).collect();
    idx.sort_by_key(|&i| (placed[i].li, placed[i].bi, placed[i].ii));
    while i < idx.len() {
        let it = item(&placed[idx[i]]);
        if it.event.is_none() {
            i += 1;
            continue;
        }
        let next = idx.get(i + 1).map(|&k| item(&placed[k]).pair);
        if let (Some((true, n)), Some(Some((false, _)))) = (it.pair, next) {
            back_and_forth(&mut ops, &mut placed, [idx[i], idx[i + 1]], it.base, n);
            i += 2;
        } else if let Some(g) = it.beam {
            let mut j = i;
            while j < idx.len()
                && item(&placed[idx[j]]).beam == Some(g)
                && placed[idx[j]].bi == placed[idx[i]].bi
                && placed[idx[j]].li == placed[idx[i]].li
            {
                j += 1;
            }
            beam(&mut ops, &mut placed, &idx[i..j], st);
            i = j;
        } else {
            let (base, p) = (it.base, &mut placed[idx[i]]);
            if base >= 2 {
                let extra = if base >= 32 {
                    (base.trailing_zeros() as f64 - 4.0) * 0.75
                } else {
                    0.0
                };
                p.stem_x = if p.up { p.x + HEAD - 0.06 } else { p.x + 0.06 };
                p.tip = if p.up {
                    (p.top - 3.5 - extra).min(2.0)
                } else {
                    (p.bot + 3.5 + extra).max(2.0)
                };
                ops.push(tag(st, p.li, it.event.unwrap()));
                ops.push(Op::Line(
                    p.stem_x,
                    if p.up { p.bot - 0.17 } else { p.top + 0.17 },
                    p.stem_x,
                    p.tip,
                    0.12,
                ));
                if base >= 8 {
                    ops.push(Op::Glyph(flag(base, p.up), p.stem_x - 0.06, p.tip, 1.0));
                }
                ops.push(Op::Tag(Tag::End));
            } else {
                p.tip = if p.up { p.top } else { p.bot };
                p.stem_x = p.x + p.w / 2.0;
            }
            i += 1;
        }
    }
    // Heads, dots, ledger lines, articulation.
    let (mut hi, mut lo) = (-1.0f64, 5.0f64);
    let mut dots_done: Vec<(i64, i64)> = vec![];
    for p in &placed {
        let it = item(p);
        if it.event.is_none() {
            hi = hi.min(p.top);
            lo = lo.max(p.bot);
            continue;
        }
        let g = match it.base {
            0 => "head0",
            1 => "head1",
            2 => "head2",
            _ => "head4",
        };
        ops.push(tag(st, p.li, it.event.unwrap()));
        let small = it.event.is_some_and(|e| st.lanes[p.li].1.events[&e].cue);
        let mut side = vec![false; p.heads.len()];
        if p.up {
            for k in 1..p.heads.len() {
                side[k] = p.heads[k].2.dia() - p.heads[k - 1].2.dia() <= 1 && !side[k - 1];
            }
        } else {
            for k in (0..p.heads.len().saturating_sub(1)).rev() {
                side[k] = p.heads[k + 1].2.dia() - p.heads[k].2.dia() <= 1 && !side[k + 1];
            }
        }
        let wide = side.iter().any(|x| *x) && p.up;
        for (k, h) in p.heads.iter().enumerate() {
            let hx = if side[k] {
                if p.up {
                    h.0 + p.w - 0.1
                } else {
                    h.0 - p.w + 0.1
                }
            } else {
                h.0
            };
            ops.push(Op::Tag(Tag::Head {
                note: k,
                x: hx,
                y: h.1,
                w: p.w,
            }));
            let event = &st.lanes[p.li].1.events[&it.event.unwrap()];
            let cross = drums
                && event
                    .notes
                    .get(k)
                    .is_some_and(|n| crate::instruments::drum_cross(st.part.drum(n)));
            if cross {
                let (a, z) = (hx + 0.08, hx + HEAD - 0.08);
                ops.push(Op::Line(a, h.1 - 0.45, z, h.1 + 0.45, 0.2));
                ops.push(Op::Line(a, h.1 + 0.45, z, h.1 - 0.45, 0.2));
                if it.base <= 2 {
                    // Long ones are circled.
                    let m = (a + z) / 2.0;
                    ops.push(Op::Arc(m - 0.85, h.1, m + 0.85, h.1, -1.1));
                    ops.push(Op::Arc(m - 0.85, h.1, m + 0.85, h.1, 1.1));
                }
            } else if small {
                // Keep the small head against the stem.
                let dx = if p.up { p.w * (1.0 - SMALL) } else { 0.0 };
                ops.push(Op::Glyph(g, hx + dx, h.1, SMALL));
            } else {
                ops.push(Op::Glyph(g, hx, h.1, 1.0));
            }
            let mut y = 5.0;
            while y <= h.1 + 0.01 {
                ops.push(Op::Line(hx - 0.4, y, hx + p.w + 0.4, y, 0.16));
                y += 1.0;
            }
            let mut y = -1.0;
            while y >= h.1 - 0.01 {
                ops.push(Op::Line(hx - 0.4, y, hx + p.w + 0.4, y, 0.16));
                y -= 1.0;
            }
            if it.dots > 0 {
                let on_line = (h.1 - h.1.round()).abs() < 0.1;
                let mut y = if on_line { h.1 - 0.5 } else { h.1 };
                let dx = p.heads[0].0 + p.w + 0.4 + if wide { p.w } else { 0.0 };
                let key = |y: f64| ((dx * 4.0) as i64, (y * 4.0).round() as i64);
                if dots_done.contains(&key(y)) {
                    y += 1.0;
                }
                if !dots_done.contains(&key(y)) {
                    dots_done.push(key(y));
                    for d in 0..it.dots {
                        ops.push(Op::Glyph("dot", dx + d as f64 * 0.6, y, 1.0));
                    }
                }
            }
        }
        let e = &st.lanes[p.li].1.events[&it.event.unwrap()];
        let (mut head_side, mut top) = (
            if p.up { p.bot + 1.0 } else { p.top - 1.0 },
            p.top.min(p.tip).min(0.0) - 0.6,
        );
        let cx = p.x + p.w / 2.0;
        for a in &e.arts {
            if if a.at_end() { it.cont } else { !it.first } {
                continue;
            }
            match a {
                Art::Fermata => {
                    if p.li > 0
                        && st.lanes[0]
                            .1
                            .events
                            .range(..=it.t)
                            .next_back()
                            .is_some_and(|(x, e)| {
                                x + e.dur > it.t && e.arts.contains(&Art::Fermata)
                            })
                    {
                        continue;
                    }
                    ops.push(Op::Glyph("fermata", cx - 1.2, top, 1.0));
                    top -= 1.7;
                }
                Art::Trill => {
                    ops.push(Op::Glyph("trill", cx - 1.0, top, 1.0));
                    top -= 1.9;
                }
                Art::Turn | Art::InvertedTurn | Art::Mordent | Art::ShortTrill => {
                    let (g, w) = match a {
                        Art::Turn => ("turn", 1.84),
                        Art::InvertedTurn => ("turninv", 1.84),
                        Art::Mordent => ("mord", 2.92),
                        _ => ("mordup", 2.92),
                    };
                    ops.push(Op::Glyph(g, cx - w / 2.0, top, 1.0));
                    top -= 1.5;
                }
                Art::Breath => {
                    let y = p.top.min(p.tip).min(0.0) - 0.4;
                    ops.push(Op::Glyph("breath", p.x + p.w + 0.5, y, 1.0));
                    hi = hi.min(y - 1.2);
                }
                Art::Caesura => {
                    ops.push(Op::Glyph("caesura", p.x + p.w + 0.2, 1.0, 1.0));
                    hi = hi.min(-1.4);
                }
                Art::Arpeggio => {}
                Art::Marcato => {
                    ops.push(Op::Glyph("marc", cx - 0.5, top, 1.0));
                    top -= 1.3;
                }
                _ => {
                    let d = if p.up { 1.0 } else { -1.0 };
                    // Inside the staff, sit in a space rather than on a line.
                    if head_side > 0.0
                        && head_side < 4.0
                        && (head_side - head_side.round()).abs() < 0.1
                    {
                        head_side += 0.5 * d;
                    }
                    let (g, w) = match (a, p.up) {
                        (Art::Staccato, _) => ("stacc", 0.17),
                        (Art::Staccatissimo, true) => ("stissB", 0.2),
                        (Art::Staccatissimo, _) => ("stiss", 0.2),
                        (Art::Tenuto, _) => ("ten", 0.67),
                        (_, true) => ("accentB", 0.68),
                        _ => ("accent", 0.68),
                    };
                    ops.push(Op::Glyph(g, cx - w, head_side, 1.0));
                    head_side += d;
                }
            }
        }
        if e.tremolo > 0 {
            const G: [&str; 4] = ["trem1", "trem2", "trem3", "trem4"];
            let (x, y) = if it.base < 2 {
                (cx, p.top - 2.0)
            } else {
                // Clear of the head on one side and of any flags or beams on the other.
                let near = if p.up { p.top } else { p.bot };
                let deep = (it.base.max(4).trailing_zeros() as f64 - 2.0) * 0.76;
                let end = p.tip + if p.up { deep } else { -deep };
                (p.stem_x, (near + if p.up { -0.6 } else { 0.6 } + end) / 2.0)
            };
            ops.push(Op::Glyph(G[e.tremolo.clamp(1, 4) as usize - 1], x, y, 1.0));
            top = top.min(y - 1.6);
        }
        ops.push(Op::Tag(Tag::End));
        for g in e.grace.iter().filter(|_| it.first) {
            for q in st.shown_grace(it.event.unwrap(), g) {
                let y = yof(q.0, it.t);
                hi = hi.min(y - 2.8);
                lo = lo.max(y + 1.2);
            }
        }
        hi = hi.min(top);
        lo = lo
            .max(p.bot.max(p.tip))
            .max(if p.up { head_side - 0.4 } else { 0.0 });
    }
    // Ties and slurs.
    let x_start = pos[0].values().copied().fold(f64::MAX, f64::min) - 1.6;
    let x_stop = end_x - 0.4;
    for (li, l) in st.lanes.iter().enumerate() {
        let mine: Vec<usize> = idx
            .iter()
            .copied()
            .filter(|&i| placed[i].li == li && item(&placed[i]).event.is_some())
            .collect();
        for (n, &i) in mine.iter().enumerate() {
            let p = &placed[i];
            let it = item(p);
            let ev = it.event.unwrap();
            let e = &l.1.events[&ev];
            let c = p.heads.len();
            let bend = |k: usize| {
                if c == 1 {
                    if p.up {
                        1.0
                    } else {
                        -1.0
                    }
                } else if k * 2 >= c {
                    -1.0
                } else {
                    1.0
                }
            };
            for (k, h) in p.heads.iter().enumerate() {
                let d: f64 = bend(k);
                let y = h.1 + 0.62 * d;
                if it.cont || e.notes[k].tie {
                    let to = mine
                        .get(n + 1)
                        .map(|&j| &placed[j])
                        .filter(|q| q.heads.iter().any(|x| x.2 == h.2));
                    let x2 = to.map_or(x_stop, |q| q.x - 0.1);
                    let x1 = h.0 + p.w + 0.1 + it.dots as f64 * 0.6;
                    ops.push(Op::Arc(
                        x1,
                        y,
                        x2,
                        y,
                        d * (0.45 + (x2 - x1) * 0.045).min(1.1),
                    ));
                }
                if n == 0 && (!it.first || st.shown(l.1, ev, it)[k].1) {
                    ops.push(Op::Arc(x_start, y, h.0 - 0.1, y, d * 0.55));
                }
            }
        }
        // Slurs: match starts with stops along the whole lane, then draw what is on this line.
        if l.1
            .events
            .values()
            .all(|e| e.slur_start == 0 && e.grace.iter().all(|g| !g.slur_end))
        {
            continue;
        }
        let (t0, t1) = (
            bars[cells[0].bars.0].start,
            bars[cells[cells.len() - 1].bars.1 - 1].end,
        );
        // Each end is a note, or one of the grace notes before it.
        type End = (T, Option<usize>);
        let mut open: Vec<End> = vec![];
        let mut spans: Vec<(End, End)> = vec![];
        for (&t, e) in l.1.events.range(..t1 + WHOLE * 64) {
            let mut own = false;
            for (g, gr) in e.grace.iter().enumerate() {
                if gr.slur_end {
                    if let Some(a) = open.pop().filter(|_| !own) {
                        spans.push((a, (t, Some(g))));
                    }
                    own = false;
                }
                own |= gr.slur;
            }
            for _ in 0..e.slur_stop {
                if let Some(a) = open.pop() {
                    spans.push((a, (t, None)));
                }
            }
            let mut from = e.grace.iter().position(|g| g.slur_on);
            for _ in 0..e.slur_start {
                open.push((t, from.take()));
            }
        }
        for ((a, ga), (z, gz)) in spans {
            if z < t0 || a >= t1 {
                continue;
            }
            let inside: Vec<&Placed> = mine
                .iter()
                .map(|&i| &placed[i])
                .filter(|p| {
                    let e = item(p).event.unwrap();
                    e >= a && e <= z
                })
                .collect();
            let (Some(p), Some(q)) = (inside.first(), inside.last()) else {
                continue;
            };
            let above = if st.lanes.len() > 1 {
                li % 2 == 0
            } else {
                !inside.iter().all(|p| p.up)
            };
            let y = |p: &Placed| {
                if above {
                    p.top.min(if p.up { p.tip } else { 9.0 }) - 0.75
                } else {
                    p.bot.max(if p.up { -9.0 } else { p.tip }) + 0.75
                }
            };
            let grace = |t: T, g: Option<usize>| {
                let v = small_at.get(&(li, t))?;
                let (x, low, high) = *v.get(g?)?;
                Some((x, if above { high - 0.6 } else { low + 0.6 }))
            };
            let (x1, y1) = if a < t0 {
                (x_start, y(p))
            } else if let Some(at) = grace(a, ga) {
                at
            } else {
                (p.x + p.w / 2.0, y(p))
            };
            let (x2, y2) = if z >= t1 {
                (x_stop, y(q))
            } else if let Some(at) = grace(z, gz) {
                at
            } else {
                (q.x + q.w / 2.0, y(q))
            };
            let sign = if above { -1.0 } else { 1.0 };
            // Lift the curve over whatever is in between.
            let mut h: f64 = (0.9 + (x2 - x1) * 0.06).min(3.2);
            for r in &inside {
                let u = ((r.x + r.w / 2.0 - x1) / (x2 - x1).max(0.1)).clamp(0.0, 1.0);
                if u < 0.08 || u > 0.92 {
                    continue;
                }
                let line = y1 + (y2 - y1) * u;
                let over = (y(r) - line) * sign;
                let shape = 3.0 * u * (1.0 - u);
                h = h.max(over / shape.max(0.2));
            }
            let h = h.min(9.0);
            ops.push(Op::Arc(x1, y1, x2, y2, h * sign));
            if above {
                hi = hi.min(y1.min(y2) - h * 0.8);
            } else {
                lo = lo.max(y1.max(y2) + h * 0.8);
            }
        }
    }
    // Tuplet numbers.
    let mut seen = vec![];
    for &i in &idx {
        let p = &placed[i];
        let Some((ts, t)) = item(p).tuplet else {
            continue;
        };
        if seen.contains(&(p.li, ts)) {
            continue;
        }
        seen.push((p.li, ts));
        let g: Vec<&Placed> = idx
            .iter()
            .map(|&j| &placed[j])
            .filter(|q| q.li == p.li && item(q).tuplet.map(|x| x.0) == Some(ts))
            .collect();
        let up = g.iter().filter(|q| q.up).count() * 2 >= g.len();
        let y = if up {
            g.iter().map(|q| q.tip.min(q.top)).fold(9.0, f64::min) - 1.0
        } else {
            g.iter().map(|q| q.tip.max(q.bot)).fold(-9.0, f64::max) + 1.0
        };
        let (a, z) = (g[0].stem_x, g[g.len() - 1].stem_x);
        let m = (a + z) / 2.0;
        number(&mut ops, t.actual as u32, m, y + 0.45);
        let bg = item(g[0]).beam;
        if bg.is_none() || g.iter().any(|q| item(q).beam != bg) {
            let k = if up { 0.7 } else { -0.7 };
            for (x1, x2) in [(a - 0.6, m - 1.0), (m + 1.0, z + 0.8)] {
                ops.push(Op::Line(x1, y, x2, y, 0.12));
            }
            ops.push(Op::Line(a - 0.6, y, a - 0.6, y + k, 0.12));
            ops.push(Op::Line(z + 0.8, y, z + 0.8, y + k, 0.12));
        }
        if up {
            hi = hi.min(y - 0.9);
        } else {
            lo = lo.max(y + 0.9);
        }
    }
    let xat = |t: T| -> Option<f64> {
        for (ci, c) in cells.iter().enumerate() {
            let (a, z) = (bars[c.bars.0].start, bars[c.bars.1 - 1].end);
            if t < a || t >= z {
                continue;
            }
            if let Some(x) = pos[ci].get(&t) {
                return Some(*x);
            }
            let mut cols: Vec<(T, f64)> = pos[ci].iter().map(|x| (*x.0, *x.1)).collect();
            cols.sort_by_key(|c| c.0);
            cols.push((z, edges[ci].1));
            for w in cols.windows(2) {
                if t >= w[0].0 && t < w[1].0 {
                    return Some(
                        w[0].1 + (w[1].1 - w[0].1) * (t - w[0].0) as f64 / (w[1].0 - w[0].0) as f64,
                    );
                }
            }
        }
        None
    };
    let (t0, t1) = (
        bars[cells[0].bars.0].start,
        bars[cells[cells.len() - 1].bars.1 - 1].end,
    );
    // Octave lines.
    let pieces = |a: T, z: T| -> Option<(f64, f64, bool, bool)> {
        // Left, right, begins on this line, ends on this line.
        if z <= t0 || a >= t1 {
            return None;
        }
        let x1 = if a < t0 { x_start } else { xat(a)? };
        let end_bar = cells
            .iter()
            .position(|c| bars[c.bars.1 - 1].end == z)
            .map(|ci| edges[ci].1 - 0.6);
        let x2 = if z > t1 {
            x_stop
        } else {
            end_bar.or_else(|| xat(z).map(|x| x - 0.5))?
        };
        Some((x1, x2.max(x1 + 0.6), a >= t0, z <= t1))
    };
    for (&t, ms) in st.part.marks.range(..t1) {
        for m in ms {
            let Mark::Octave { staff, shift, end } = m else {
                continue;
            };
            let Some((x1, x2, _, done)) = pieces(t, *end).filter(|_| *staff == st.no) else {
                continue;
            };
            let up = *shift > 0;
            let (g, w) = match (up, shift.abs()) {
                (true, 1) => ("o8a", 3.6),
                (true, _) => ("o15a", 5.3),
                (_, 1) => ("o8b", 3.2),
                _ => ("o15b", 5.0),
            };
            let y = if up {
                hi.min(-1.0) - 0.6
            } else {
                lo.max(5.0) + 2.4
            };
            let line = if up { y - 1.5 } else { y };
            ops.push(Op::Glyph(g, x1 - 0.2, y, 1.0));
            let mut x = x1 + w + 0.2;
            while x < x2 - 0.3 {
                ops.push(Op::Line(x, line, (x + 0.8).min(x2), line, 0.12));
                x += 1.4;
            }
            if done && x2 > x1 + w {
                let hook = if up { 1.0 } else { -1.0 };
                ops.push(Op::Line(x2, line, x2, line + hook, 0.12));
            }
            if up {
                hi = hi.min(y - 2.2);
            } else {
                lo = lo.max(y + 0.4);
            }
        }
    }
    // Words under the notes.
    let sung = st
        .lanes
        .iter()
        .any(|l| l.1.events.values().any(|e| !e.lyrics.is_empty()));
    if sung {
        let mut verses: Vec<(usize, u8)> = vec![];
        for (li, l) in st.lanes.iter().enumerate() {
            for e in l.1.events.values() {
                for ly in &e.lyrics {
                    if !verses.contains(&(li, ly.verse)) {
                        verses.push((li, ly.verse));
                    }
                }
            }
        }
        verses.sort();
        for (row, (li, verse)) in verses.iter().enumerate() {
            let y = lo.max(5.2) + 2.0 + row as f64 * 2.4;
            let l = &st.lanes[*li];
            let mut prev: Option<(f64, bool)> = None;
            for &i in idx.iter().filter(|&&i| placed[i].li == *li) {
                let p = &placed[i];
                let it = item(p);
                if !it.first {
                    continue;
                }
                let Some(ly) = it
                    .event
                    .and_then(|e| l.1.events[&e].lyrics.iter().find(|x| x.verse == *verse))
                else {
                    continue;
                };
                let (cx, w) = (p.x + p.w / 2.0, text_w(&ly.text, LYR));
                ops.push(tag(st, *li, it.event.unwrap()));
                ops.push(Op::Text {
                    x: cx,
                    y,
                    size: LYR,
                    anchor: Anchor::Middle,
                    face: Face::Roman,
                    s: ly.text.clone(),
                });
                ops.push(Op::Tag(Tag::End));
                if let Some((px, true)) = prev {
                    let gap = cx - w / 2.0 - px;
                    let n = (gap / 9.0).floor().max(1.0) as usize;
                    for k in 0..n {
                        ops.push(Op::Line(
                            px + gap * (k as f64 + 1.0) / (n as f64 + 1.0) - 0.33,
                            y - 0.6,
                            px + gap * (k as f64 + 1.0) / (n as f64 + 1.0) + 0.33,
                            y - 0.6,
                            0.14,
                        ));
                    }
                }
                prev = Some((cx + w / 2.0, ly.hyphen));
            }
            if let Some((px, true)) = prev {
                ops.push(Op::Line(px + 0.6, y - 0.6, px + 1.26, y - 0.6, 0.14));
            }
        }
        // Row heights are already in the ops; dynamics go above sung staves.
    }
    // Dynamics, hairpins and text belong to the player's first staff.
    if st.no == 0 {
        let has_dyn = st.part.marks.range(..t1).any(|(t, m)| {
            m.iter().any(|m| match m {
                Mark::Dynamic(_) => *t >= t0,
                Mark::Hairpin { end, .. } => *end > t0,
                _ => false,
            })
        });
        let y = if sung {
            hi.min(-0.5) - 1.3
        } else {
            lo.max(5.0) + 1.7
        };
        if has_dyn && sung {
            hi = y - 1.4;
        }
        let mut text_hi = hi;
        for (&t, ms) in st.part.marks.range(..=t1) {
            // Several dynamics at one moment stand side by side.
            let mut along = 0.0;
            for m in ms {
                match m {
                    Mark::Dynamic(d) => {
                        if let Some(x) = xat(t) {
                            let mut cx = x - 0.4 + along;
                            for ch in d.chars() {
                                let (g, w) = match ch {
                                    'p' => ("dynp", 1.27),
                                    'm' => ("dynm", 1.65),
                                    'f' => ("dynf", 1.0),
                                    's' => ("dyns", 0.75),
                                    'z' => ("dynz", 1.0),
                                    'r' => ("dynr", 0.95),
                                    _ => continue,
                                };
                                ops.push(Op::Glyph(g, cx, y, 1.0));
                                cx += w;
                            }
                            along = cx - x + 1.0;
                        }
                    }
                    Mark::Hairpin { grow, end, words } => {
                        if *end <= t0 || t >= t1 {
                            continue;
                        }
                        let dw = |t: T| {
                            st.part.marks.get(&t).and_then(|m| {
                                m.iter().find_map(|m| {
                                    if let Mark::Dynamic(d) = m {
                                        Some(d.len() as f64 * 1.25)
                                    } else {
                                        None
                                    }
                                })
                            })
                        };
                        let a = xat(t).map_or(x_start + 1.0, |x| x + dw(t).unwrap_or(-0.2) + 0.2);
                        let z = xat(*end)
                            .map_or(x_stop, |x| x - if dw(*end).is_some() { 1.0 } else { 0.0 });
                        if *words {
                            // The word where it begins, and dashes to where it ends.
                            let w = if *grow { "cresc." } else { "dim." };
                            let mut x = a;
                            if t >= t0 {
                                ops.push(Op::Text {
                                    x: a,
                                    y,
                                    size: 2.0,
                                    anchor: Anchor::Start,
                                    face: Face::Italic,
                                    s: w.into(),
                                });
                                x += text_w(w, 2.0) + 0.8;
                            }
                            while x + 0.7 < z {
                                ops.push(Op::Line(x, y - 0.4, x + 0.7, y - 0.4, 0.13));
                                x += 2.6;
                            }
                        } else if z - a > 0.8 {
                            let (h1, h2) = if *grow { (0.0, 0.6) } else { (0.6, 0.0) };
                            let ym = y - 0.45;
                            ops.push(Op::Line(a, ym - h1, z, ym - h2, 0.13));
                            ops.push(Op::Line(a, ym + h1, z, ym + h2, 0.13));
                        }
                    }
                    Mark::Pedal { .. } | Mark::Octave { .. } => {}
                    Mark::Text(x) if t == s.end && t == t1 => {
                        ops.push(Op::Text {
                            x: end_x,
                            y: hi - 0.7,
                            size: 2.0,
                            anchor: Anchor::End,
                            face: Face::Italic,
                            s: x.clone(),
                        });
                        text_hi = text_hi.min(hi - 2.6);
                    }
                    Mark::Text(x) => {
                        if let Some(px) = xat(t) {
                            ops.push(Op::Text {
                                x: px,
                                y: hi - 0.7,
                                size: 2.0,
                                anchor: Anchor::Start,
                                face: Face::Italic,
                                s: x.clone(),
                            });
                            text_hi = text_hi.min(hi - 2.6);
                        }
                    }
                }
            }
        }
        hi = text_hi;
    }
    if st.no as usize + 1 == st.part.clefs.len() {
        // Pedalling: "Ped." where there is room, then a line; a new pedal shows as a notch.
        let downs: Vec<(T, T)> = st
            .part
            .marks
            .range(..t1)
            .flat_map(|(t, m)| m.iter().map(|m| (*t, m)))
            .filter_map(|(t, m)| match m {
                Mark::Pedal { end } if *end > t0 => Some((t, *end)),
                _ => None,
            })
            .collect();
        if !downs.is_empty() {
            let y = extent(&ops).3.max(5.0) + 2.6;
            for &(a, z) in &downs {
                let Some((x1, x2, begins, done)) = pieces(a, z) else {
                    continue;
                };
                let after = downs.iter().any(|d| d.0 == z);
                let notch = downs.iter().any(|d| d.1 == a) && begins;
                let mut x = x1;
                if notch {
                    // The other half of the notch the last pedal began.
                    ops.push(Op::Line(x1, y - 1.0, x1 + 0.5, y, 0.14));
                    x = x1 + 0.5;
                } else if begins && x2 - x1 > 5.2 {
                    ops.push(Op::Glyph("ped", x1 - 0.2, y, 1.0));
                    x = x1 + 4.2;
                } else if begins {
                    ops.push(Op::Line(x1, y, x1, y - 1.0, 0.14));
                }
                let next = if after && z < t1 { xat(z) } else { None };
                if let Some(n) = next {
                    ops.push(Op::Line(x, y, (n - 0.5).max(x), y, 0.14));
                    ops.push(Op::Line((n - 0.5).max(x), y, n, y - 1.0, 0.14));
                } else {
                    ops.push(Op::Line(x, y, x2, y, 0.14));
                    if done {
                        ops.push(Op::Line(x2, y, x2, y - 1.0, 0.14));
                    }
                }
            }
        }
    }
    if top_staff {
        let mut y = hi.min(-1.0) - 1.2;
        let mut any = false;
        for (&t, c) in s.chords.range(t0..t1) {
            if let Some(x) = xat(t) {
                any = true;
                let c = if o.concert {
                    c.clone()
                } else {
                    crate::harmony::transpose(c, st.written)
                };
                ops.push(Op::Text {
                    x: x - 0.1,
                    y,
                    size: 2.4,
                    anchor: Anchor::Start,
                    face: Face::Chord,
                    s: c,
                });
            }
        }
        if any {
            y -= 2.8;
        }
        // What stands over the staff already, from and to, and how high.
        let mut taken: Vec<(f64, f64, f64)> = vec![];
        for (&t, q) in s.tempos.range(t0..t1) {
            if let Some(x) = xat(t) {
                let x = if t == t0 && first { ind + 4.2 } else { x };
                let push = if s.rehearsal.contains_key(&t) {
                    4.2
                } else {
                    0.0
                };
                ops.push(Op::Glyph("qnote", x + push, y, 0.72));
                ops.push(Op::Text {
                    x: x + push + 1.35,
                    y,
                    size: 2.1,
                    anchor: Anchor::Start,
                    face: Face::Bold,
                    s: format!("= {q}"),
                });
                let long = text_w(&format!("= {q}"), 2.1);
                taken.push((x + push, x + push + 1.35 + long, y));
            }
        }
        // Jumps: the places they lead to over the start of a bar, the jumps themselves over the end of one.
        for (&t, v) in s.signs.range(t0..=t1) {
            for k in v {
                if k.at_start() {
                    let Some(ci) = cells.iter().position(|c| bars[c.bars.0].start == t) else {
                        continue;
                    };
                    let push = if s.tempos.contains_key(&t) || s.rehearsal.contains_key(&t) {
                        -2.6
                    } else {
                        0.2
                    };
                    let x = if ci == 0 {
                        ind + 1.2
                    } else {
                        edges[ci].0 + push
                    };
                    let g = if *k == Sign::Segno { "segno" } else { "coda" };
                    ops.push(Op::Glyph(g, x, y, 0.8));
                    taken.push((x - 0.4, x + 3.0, y));
                }
            }
        }
        for (&t, r) in s.rehearsal.range(t0..t1) {
            if let Some(x) = xat(t) {
                let w = text_w(r, 2.6) + 1.2;
                let x = if t == t0 && first { ind + 4.2 } else { x - 0.6 };
                for l in [
                    (0.0, -2.35, w, -2.35),
                    (0.0, 0.65, w, 0.65),
                    (0.0, -2.35, 0.0, 0.65),
                    (w, -2.35, w, 0.65),
                ] {
                    ops.push(Op::Line(x + l.0, y + l.1, x + l.2, y + l.3, 0.18));
                }
                ops.push(Op::Text {
                    x: x + w / 2.0,
                    y,
                    size: 2.6,
                    anchor: Anchor::Middle,
                    face: Face::Bold,
                    s: r.clone(),
                });
                taken.push((x, x + w, y));
            }
        }
        for (&t, v) in s.signs.range(t0..=t1) {
            let Some(ci) = cells.iter().position(|c| bars[c.bars.1 - 1].end == t) else {
                continue;
            };
            for k in v.iter().filter(|k| !k.at_start()) {
                let x = edges[ci].1 - 0.2;
                let w = k.words();
                let sign = *k == Sign::ToCoda;
                let long = text_w(w, 2.1) + if sign { 2.6 } else { 0.0 };
                // In a short bar it goes above whatever is there.
                let mut y = y;
                while let Some(o) = taken.iter().find(|o| {
                    o.2 - y < 2.8 && y - o.2 < 2.8 && o.0 < x + 0.5 && o.1 > x - long - 0.5
                }) {
                    y = o.2 - 2.9;
                }
                taken.push((x - long, x, y));
                ops.push(Op::Text {
                    x: x - if sign { 2.6 } else { 0.0 },
                    y,
                    size: 2.1,
                    anchor: Anchor::End,
                    face: Face::Bold,
                    s: w.into(),
                });
                if sign {
                    ops.push(Op::Glyph("coda", x - 2.3, y, 0.62));
                }
            }
        }
        // Ending brackets go above everything else on the line.
        let y = extent(&ops).1.min(-1.5) - 0.8;
        for (&t, e) in s.endings.range(..t1).filter(|x| x.1.end > t0) {
            let x1 = cells
                .iter()
                .position(|c| bars[c.bars.0].start == t)
                .map_or(ind + 0.2, |ci| {
                    edges[ci].0 + if ci == 0 { 0.2 } else { 0.35 }
                });
            let x2 = cells
                .iter()
                .position(|c| bars[c.bars.1 - 1].end == e.end)
                .map_or(end_x, |ci| edges[ci].1 - 0.35);
            ops.push(Op::Line(x1, y - 2.0, x2, y - 2.0, 0.16));
            if t >= t0 {
                ops.push(Op::Line(x1, y - 2.0, x1, y, 0.16));
                let n: Vec<String> = e.numbers.iter().map(|n| format!("{n}.")).collect();
                ops.push(Op::Text {
                    x: x1 + 0.5,
                    y: y - 0.2,
                    size: 1.9,
                    anchor: Anchor::Start,
                    face: Face::Roman,
                    s: n.join(" "),
                });
            }
            if e.end <= t1 && !e.open {
                ops.push(Op::Line(x2, y - 2.0, x2, y, 0.16));
            }
        }
    }
    ops
}
fn tag(st: &Staff, li: usize, t: T) -> Op {
    Op::Tag(Tag::Event {
        part: st.part.id,
        lane: (st.no, st.lanes[li].0),
        t,
    })
}
/// The sign for a clef, and the line it sits on.
fn clef(c: Clef) -> (&'static str, f64) {
    match c {
        Clef::Treble => ("clefG", 3.0),
        Clef::Treble8 => ("clefG8", 3.0),
        Clef::Treble8Up => ("clefG8a", 3.0),
        Clef::Bass => ("clefF", 1.0),
        Clef::Bass8 => ("clefF8", 1.0),
        Clef::Alto => ("clefC", 2.0),
        Clef::Tenor => ("clefC", 1.0),
        Clef::Percussion => ("clefP", 2.0),
    }
}
/// The small notes before a main note, starting at `x`. `to` is the middle of the main note's head.
#[allow(clippy::too_many_arguments)]
fn graces(
    ops: &mut Vec<Op>,
    st: &Staff,
    accs: &Accs,
    at: (usize, usize, usize, usize),
    (ev, e): (T, &Event),
    mut x: f64,
    up: bool,
    yof: &dyn Fn(Pitch) -> f64,
    to: (f64, f64),
) -> Vec<(f64, f64, f64)> {
    let mut at_all = vec![];
    let w = HEAD * SMALL;
    let sg = if up { -1.0 } else { 1.0 };
    // Stem position and the ends of the chord nearest the head and the tip.
    let mut stems: Vec<(f64, f64, f64)> = vec![];
    let mut slur = None;
    for (g, gr) in e.grace.iter().enumerate() {
        let (acc, step) = grace_step(accs, at, g, gr);
        let hx = x + acc;
        let ps = st.shown_grace(ev, gr);
        let mut prev: Option<(i32, bool)> = None;
        for (k, (p, _)) in ps.iter().enumerate() {
            let y = yof(*p);
            if let Some(a) = accs.get(&(at.0, at.1, at.2, at.3, grace_key(g, k))) {
                ops.push(Op::Glyph(acc_glyph(*a), x, y, SMALL));
            }
            let side = prev.is_some_and(|(d, s)| p.dia() - d <= 1 && !s);
            prev = Some((p.dia(), side));
            let px = hx + if side { w - 0.06 } else { 0.0 };
            ops.push(Op::Glyph(
                if gr.value == 2 { "head2" } else { "head4" },
                px,
                y,
                SMALL,
            ));
            let mut l = 5.0;
            while l <= y + 0.01 {
                ops.push(Op::Line(px - 0.25, l, px + w + 0.25, l, 0.13));
                l += 1.0;
            }
            let mut l = -1.0;
            while l >= y - 0.01 {
                ops.push(Op::Line(px - 0.25, l, px + w + 0.25, l, 0.13));
                l -= 1.0;
            }
        }
        let (low, high) = (yof(ps[0].0), yof(ps[ps.len() - 1].0));
        let (root, near) = if up { (low, high) } else { (high, low) };
        stems.push((if up { hx + w - 0.05 } else { hx + 0.05 }, root, near));
        at_all.push((hx + w / 2.0, low, high));
        if gr.slur_end {
            if let Some((sx, sy)) = slur.take() {
                ops.push(Op::Arc(sx, sy + 0.6, hx + w / 2.0, low + 0.6, 0.6));
            }
        }
        if gr.slur {
            slur = Some((hx + w / 2.0, low));
        }
        x += step;
    }
    let beamed = e.grace.len() > 1 && e.grace.iter().all(|g| g.value >= 8);
    let far = stems.iter().map(|s| s.2 * sg).fold(f64::MIN, f64::max);
    for (g, s) in e.grace.iter().zip(&stems) {
        let tip = if beamed { far * sg } else { s.2 } + 2.4 * sg;
        ops.push(Op::Line(s.0, s.1, s.0, tip, 0.1));
        if !beamed && g.value >= 8 {
            ops.push(Op::Glyph(flag(g.value, up), s.0 - 0.04, tip, SMALL));
        }
        if g.slash && (!beamed || s.0 == stems[0].0) {
            let m = tip - sg * 0.9;
            ops.push(Op::Line(
                s.0 - 0.6,
                m - sg * 0.45,
                s.0 + 0.75,
                m + sg * 0.45,
                0.1,
            ));
        }
    }
    if beamed {
        let (a, z) = (stems[0].0 - 0.05, stems[stems.len() - 1].0 + 0.05);
        let n = e.grace.iter().map(|g| g.value).min().unwrap_or(8);
        for l in 0..n.trailing_zeros().saturating_sub(2) {
            let y = (far + 2.4) * sg - sg * l as f64 * 0.52;
            ops.push(Op::Poly(vec![
                (a, y),
                (z, y),
                (z, y - sg * 0.33),
                (a, y - sg * 0.33),
            ]));
        }
    }
    if let Some((sx, sy)) = slur {
        ops.push(Op::Arc(sx, sy + 0.6, to.0 - 0.3, to.1 + 0.7, 0.7));
    }
    at_all
}
/// Two notes a tremolo goes back and forth between: stems the same way, and strokes from one to the other.
fn back_and_forth(ops: &mut Vec<Op>, placed: &mut [Placed], two: [usize; 2], base: u16, n: u8) {
    let up = {
        let [p, q] = two.map(|i| &placed[i]);
        if p.up == q.up {
            p.up
        } else {
            p.top + p.bot + q.top + q.bot > 8.0
        }
    };
    let sg = if up { -1.0 } else { 1.0 };
    let beams = (base.max(4).trailing_zeros() - 2) as f64;
    let deep = (beams + n as f64) * 0.76;
    for i in two {
        let p = &mut placed[i];
        p.up = up;
        if base >= 2 {
            p.stem_x = if up { p.x + HEAD - 0.06 } else { p.x + 0.06 };
            let near = if up { p.top } else { p.bot };
            p.tip = near + sg * (2.2 + deep).max(3.5);
            p.tip = if up { p.tip.min(2.0) } else { p.tip.max(2.0) };
        } else {
            p.stem_x = p.x + p.w / 2.0;
            p.tip = if up { p.top } else { p.bot };
        }
    }
    let [p, q] = two.map(|i| &placed[i]);
    let (mut a, mut z) = ((p.stem_x, p.tip), (q.stem_x, q.tip));
    if base < 2 {
        a = (
            p.x + p.w + 0.5,
            (p.top + p.bot) / 2.0 - 0.6 * n as f64 / 2.0,
        );
        z = (q.x - 0.5, (q.top + q.bot) / 2.0 - 0.6 * n as f64 / 2.0);
    } else {
        // Not too steep.
        let rise = (z.1 - a.1).clamp(-1.5, 1.5);
        if up {
            let y = a.1.min(z.1 - rise);
            (a.1, z.1) = (y, y + rise);
        } else {
            let y = a.1.max(z.1 - rise);
            (a.1, z.1) = (y, y + rise);
        }
        for (i, y) in [(two[0], a.1), (two[1], z.1)] {
            let p = &mut placed[i];
            p.tip = y;
            let foot = if up { p.bot - 0.17 } else { p.top + 0.17 };
            ops.push(Op::Line(p.stem_x, foot, p.stem_x, y, 0.12));
        }
    }
    let y = |x: f64| a.1 + (z.1 - a.1) * (x - a.0) / (z.0 - a.0).max(0.1);
    let down = if base < 2 { 1.0 } else { -sg };
    for l in 0..beams as i32 + n as i32 {
        // Beams touch the stems and strokes do not, except that half notes' strokes may look like beams.
        let gap = if (l as f64) < beams || base < 2 {
            0.0
        } else {
            0.7
        };
        let (x1, x2) = (a.0 + gap, z.0 - gap);
        let d = down * l as f64 * 0.76;
        let t = down * 0.5;
        ops.push(Op::Poly(vec![
            (x1, y(x1) + d),
            (x2, y(x2) + d),
            (x2, y(x2) + d + t),
            (x1, y(x1) + d + t),
        ]));
    }
}
fn acc_glyph(a: i8) -> &'static str {
    match a {
        2 => "acc2",
        1 => "acc1",
        0 => "acc0",
        -1 => "accm1",
        _ => "accm2",
    }
}
fn key_max(st: &Staff, k: i8, o: &Options) -> f64 {
    key_w(key_for(st, k, o.concert))
}
fn key(ops: &mut Vec<Op>, c: Clef, k: i8, old: i8, x: f64) {
    const SH: [i32; 7] = [8, 5, 9, 6, 3, 7, 4];
    const FL: [i32; 7] = [4, 7, 3, 6, 2, 5, 1];
    let shift = match c {
        Clef::Bass | Clef::Bass8 => -2,
        Clef::Alto => -1,
        Clef::Tenor => 1,
        _ => 0,
    };
    // Tenor clef sharps start low so they stay on the staff.
    let line = |sharp: bool, i: usize| -> f64 {
        let mut l = if sharp { SH[i] } else { FL[i] } + shift;
        if c == Clef::Tenor && sharp && l > 8 {
            l -= 7;
        }
        4.0 - l as f64 / 2.0
    };
    let n = k.unsigned_abs().min(7) as usize;
    if n == 0 {
        for i in 0..old.unsigned_abs().min(7) as usize {
            ops.push(Op::Glyph(
                "acc0",
                x + i as f64 * 0.95,
                line(old > 0, i),
                1.0,
            ));
        }
    }
    for i in 0..n {
        ops.push(Op::Glyph(
            if k > 0 { "acc1" } else { "accm1" },
            x + i as f64 * 1.02,
            line(k > 0, i),
            1.0,
        ));
    }
}
const TNUM: [&str; 10] = ["t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8", "t9"];
fn meter(ops: &mut Vec<Op>, m: &Meter, x: f64) {
    for (n, y) in [(m.num, 1.0), (m.den, 3.0)] {
        let d: Vec<u8> = n.to_string().bytes().map(|b| b - 48).collect();
        let off = if d.len() == 1 { 0.0 } else { -0.8 };
        for (i, k) in d.iter().enumerate() {
            ops.push(Op::Glyph(
                TNUM[*k as usize],
                x + 0.1 + off + i as f64 * 1.7 + if d.len() > 1 { 0.6 } else { 0.0 },
                y,
                1.0,
            ));
        }
    }
}
const NUM: [&str; 10] = ["n0", "n1", "n2", "n3", "n4", "n5", "n6", "n7", "n8", "n9"];
fn number(ops: &mut Vec<Op>, n: u32, x: f64, y: f64) {
    let d: Vec<u8> = n.to_string().bytes().map(|b| b - 48).collect();
    let w = 1.05;
    for (i, k) in d.iter().enumerate() {
        ops.push(Op::Glyph(
            NUM[*k as usize],
            x - d.len() as f64 * w / 2.0 + i as f64 * w,
            y,
            1.0,
        ));
    }
}
fn rest(b: u16) -> &'static str {
    match b {
        0 | 1 => "rest1",
        2 => "rest2",
        4 => "rest4",
        8 => "rest8",
        16 => "rest16",
        32 => "rest32",
        64 => "rest64",
        _ => "rest128",
    }
}
fn flag(b: u16, up: bool) -> &'static str {
    match (b, up) {
        (8, true) => "fu8",
        (8, _) => "fd8",
        (16, true) => "fu16",
        (16, _) => "fd16",
        (32, true) => "fu32",
        (32, _) => "fd32",
        (64, true) => "fu64",
        (64, _) => "fd64",
        (_, true) => "fu128",
        _ => "fd128",
    }
}

fn beam(ops: &mut Vec<Op>, placed: &mut [Placed], g: &[usize], st: &Staff) {
    let two = st
        .lanes
        .iter()
        .filter(|l| l.2[placed[g[0]].bi].iter().any(|i| i.event.is_some()))
        .count()
        > 1;
    let up = if two {
        placed[g[0]].li.is_multiple_of(2)
    } else {
        // Whichever note is furthest from the middle decides.
        let far = g
            .iter()
            .map(|&i| &placed[i])
            .flat_map(|p| [p.top - 2.0, p.bot - 2.0])
            .fold(0.0f64, |a, b| if b.abs() > a.abs() { b } else { a });
        far > 0.0
    };
    let levels: Vec<u32> = g
        .iter()
        .map(|&i| {
            let p = &placed[i];
            st.lanes[p.li].2[p.bi][p.ii].base.trailing_zeros() - 2
        })
        .collect();
    let deep = *levels.iter().max().unwrap() as f64;
    let sg = if up { -1.0 } else { 1.0 };
    let sx: Vec<f64> = g
        .iter()
        .map(|&i| {
            if up {
                placed[i].x + HEAD - 0.06
            } else {
                placed[i].x + 0.06
            }
        })
        .collect();
    let near: Vec<f64> = g
        .iter()
        .map(|&i| if up { placed[i].top } else { placed[i].bot })
        .collect();
    let n = g.len() - 1;
    let run = sx[n] - sx[0];
    let mut slope = (near[n] - near[0]) / run.max(0.1) * 0.5;
    // Flat when an inner note sticks out towards the beam.
    let ends = if up {
        near[0].min(near[n])
    } else {
        near[0].max(near[n])
    };
    if near[1..n.max(1)]
        .iter()
        .any(|y| (ends - y) * -sg > 0.01 && if up { *y < ends } else { *y > ends })
    {
        slope = 0.0;
    }
    let rise = (slope * run).clamp(-1.25, 1.25);
    let slope = rise / run.max(0.1);
    let want = 3.4 + (deep - 1.0).max(0.0) * 0.55;
    let mut y0 = if up { f64::MAX } else { f64::MIN };
    for i in 0..=n {
        let y = near[i] + sg * if i == 0 || i == n { want } else { want - 0.7 }
            - slope * (sx[i] - sx[0]);
        y0 = if up { y0.min(y) } else { y0.max(y) };
    }
    // Ledger-line groups reach back to the middle of the staff.
    y0 = if up {
        y0.min(2.0 - rise.min(0.0).abs())
    } else {
        y0.max(2.0 + rise.max(0.0).abs() * 0.0)
    };
    let at = |x: f64| y0 + slope * (x - sx[0]);
    for i in 0..=n {
        let p = &mut placed[g[i]];
        p.up = up;
        p.stem_x = sx[i];
        p.tip = at(sx[i]);
        ops.push(Op::Line(
            sx[i],
            if up { p.bot - 0.17 } else { p.top + 0.17 },
            sx[i],
            p.tip,
            0.12,
        ));
    }
    let mut bar = |x1: f64, x2: f64, l: u32| {
        let d = -sg * l as f64 * 0.76;
        let t = -sg * 0.5;
        ops.push(Op::Poly(vec![
            (x1 - 0.06, at(x1) + d),
            (x2 + 0.06, at(x2) + d),
            (x2 + 0.06, at(x2) + d + t),
            (x1 - 0.06, at(x1) + d + t),
        ]));
    };
    bar(sx[0], sx[n], 0);
    for l in 1..deep as u32 {
        let mut i = 0;
        while i <= n {
            if levels[i] <= l {
                i += 1;
                continue;
            }
            let mut j = i;
            while j < n && levels[j + 1] > l {
                j += 1;
            }
            if j > i {
                bar(sx[i], sx[j], l);
            } else if i == 0 {
                bar(sx[0], sx[0] + 1.1, l);
            } else {
                bar(sx[i] - 1.1, sx[i], l);
            }
            i = j + 1;
        }
    }
}

// ---- SVG ----
const GLYPHS: &str = include_str!("../../assets/glyphs.json");
/// Outlines of the music symbols as SVG paths, ten units to a staff space.
pub fn glyphs() -> &'static HashMap<String, String> {
    static G: std::sync::OnceLock<HashMap<String, String>> = std::sync::OnceLock::new();
    G.get_or_init(|| serde_json::from_str(GLYPHS).expect("bundled glyphs"))
}
pub fn svg(l: &Layout, page: usize) -> String {
    let p = &l.pages[page];
    // Drawn at ten units to a space, matching the glyph outlines.
    let k = 10.0;
    let mut o = String::with_capacity(p.ops.len() * 90);
    let _ = write!(o, "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{:.3}mm\" height=\"{:.3}mm\" viewBox=\"0 0 {:.1} {:.1}\"><defs>", p.w * l.space_mm, p.h * l.space_mm, p.w * k, p.h * k);
    let mut used: Vec<&str> = p
        .ops
        .iter()
        .filter_map(|x| {
            if let Op::Glyph(g, ..) = x {
                Some(*g)
            } else {
                None
            }
        })
        .collect();
    used.sort_unstable();
    used.dedup();
    for g in used {
        if let Some(d) = glyphs().get(g) {
            let _ = write!(o, "<path id=\"{g}\" d=\"{d}\"/>");
        }
    }
    o.push_str("</defs><g fill=\"#000\" stroke=\"none\">");
    for x in &p.ops {
        let _ = match x {
        Op::Glyph(g, x, y, s) if (*s - 1.0).abs() < 1e-6 => write!(o, "<use xlink:href=\"#{g}\" x=\"{:.1}\" y=\"{:.1}\"/>", x * k, y * k),
        // Braces stretch in height only.
        Op::Glyph("brace", x, y, s) => write!(o, "<use xlink:href=\"#brace\" transform=\"translate({:.1} {:.1}) scale({:.3} {s:.3})\"/>", x * k, y * k, 1.0 + s.ln().max(0.0) * 0.75),
        Op::Glyph(g, x, y, s) => write!(o, "<use xlink:href=\"#{g}\" transform=\"translate({:.1} {:.1}) scale({s:.3})\"/>", x * k, y * k),
        Op::Line(a, b, c, d, w) => write!(o, "<path d=\"M{:.1} {:.1}L{:.1} {:.1}\" stroke=\"#000\" stroke-width=\"{:.2}\"/>", a * k, b * k, c * k, d * k, w * k),
        Op::Poly(v) => { o.push_str("<path d=\"M"); for p in v { let _ = write!(o, "{:.1} {:.1} ", p.0 * k, p.1 * k); } write!(o, "Z\"/>") }
        Op::Arc(a, b, c, d, h) => { let (dx, t) = ((c - a) * 0.25, 0.22 * h.signum()); let c1 = |e: f64| (a + dx, b + (d - b) * 0.25 + h * 1.333 * 0.75 + e, c - dx, b + (d - b) * 0.75 + h * 1.333 * 0.75 + e); let (p, q) = (c1(0.0), c1(-t)); write!(o, "<path d=\"M{:.1} {:.1}C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}Z\" stroke=\"#000\" stroke-width=\"0.6\"/>", a * k, b * k, p.0 * k, p.1 * k, p.2 * k, p.3 * k, c * k, d * k, q.2 * k, q.3 * k, q.0 * k, q.1 * k, a * k, b * k) }
        Op::Text { x, y, size, anchor, face, s } => {
            let (fam, st) = match face { Face::Roman => ("Source Serif 4", ""), Face::Bold => ("Source Serif 4", " font-weight=\"600\""), Face::Italic => ("Source Serif 4", " font-style=\"italic\""), Face::Chord => ("Instrument Sans", " font-weight=\"600\"") };
            let a = match anchor { Anchor::Start => "start", Anchor::Middle => "middle", Anchor::End => "end" };
            let s = s.replace('&', "&amp;").replace('<', "&lt;");
            write!(o, "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"'{fam}'\"{st} font-size=\"{:.1}\" text-anchor=\"{a}\">{s}</text>", x * k, y * k, size * k)
        }
        Op::Tag(_) => Ok(()),
    };
    }
    o.push_str("</g></svg>");
    o
}
