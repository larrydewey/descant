//! Turns positions and lengths into written notes: values, dots, ties, rests, tuplets, beams.
use crate::model::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub t: T,
    /// Real length in ticks.
    pub dur: T,
    /// Written value: 1 whole, 2 half, 4 quarter …
    pub base: u16,
    pub dots: u8,
    pub tuplet: Option<(T, Tuplet)>,
    /// Position of the event this belongs to; `None` is a rest.
    pub event: Option<T>,
    pub first: bool,
    /// More of the same event follows, so every note ties on.
    pub cont: bool,
    /// Beam group number inside the bar.
    pub beam: Option<u16>,
    pub full_bar: bool,
    /// In a tremolo between two notes: whether this is the first, and the strokes. Both are written twice as long.
    pub pair: Option<(bool, u8)>,
}

/// How strong a position in the bar is; 0 is the barline.
fn level(m: &Meter, bar: T, pos: T) -> i32 {
    if pos <= 0 {
        return 0;
    }
    if pos >= bar {
        // A bar longer than its meter carries on counting from one.
        return level(m, bar, pos % bar).max(1);
    }
    let beats = m.beats();
    let total: T = beats.iter().sum();
    let (mut s, mut n) = (0, 0usize);
    for &b in &beats {
        if pos == s {
            let half =
                (beats.len() == 4 && n == 2 && pos * 2 == total) || (beats.len() == 6 && n == 3);
            return if half { 1 } else { 2 };
        }
        if pos < s + b {
            let mut unit =
                if m.compound() || b % (WHOLE / m.den as T) == 0 && b != WHOLE / m.den as T {
                    WHOLE / m.den as T
                } else {
                    b / 2
                };
            let mut l = 3;
            while unit > 0 {
                if (pos - s) % unit == 0 {
                    return l;
                }
                unit /= 2;
                l += 1;
                if l > 12 {
                    break;
                }
            }
            return 12;
        }
        s += b;
        n += 1;
    }
    12
}
fn level_tuplet(unit: T, pos: T, total: T) -> i32 {
    if pos <= 0 || pos >= total {
        return 0;
    }
    let (mut u, mut l) = (unit, 2);
    while u > 0 {
        if pos % u == 0 {
            return l;
        }
        if u % 2 != 0 {
            break;
        }
        u /= 2;
        l += 1;
    }
    12
}
/// A length that one written note can show.
pub fn single(d: T) -> Option<(u16, u8)> {
    for k in 0..8 {
        let b = WHOLE >> k;
        for (dots, len) in [(0u8, b), (1, b + b / 2), (2, b + b / 2 + b / 4)] {
            if len == d {
                return Some((1 << k, dots));
            }
        }
    }
    if d == WHOLE * 2 {
        return Some((0, 0));
    }
    None
}
fn split(
    mut pos: T,
    mut dur: T,
    rest: bool,
    dot_rest: bool,
    lv: &dyn Fn(T) -> i32,
    out: &mut Vec<(T, T, u16, u8)>,
) {
    let g = WHOLE / 128;
    // Each turn writes everything before the strongest boundary, then goes on with what is left.
    while dur > 0 {
        // Strongest boundary strictly inside, on a 128th grid.
        let mut best: Option<(i32, T)> = None;
        let mut p = (pos.div_euclid(g) + 1) * g;
        while p < pos + dur {
            let l = lv(p);
            if best.is_none_or(|b| l < b.0) {
                best = Some((l, p));
            }
            p += g;
        }
        let ends = lv(pos).min(lv(pos + dur));
        if let Some((base, dots)) = single(dur) {
            let inside = best.map_or(99, |b| b.0);
            let ok = if rest {
                inside >= ends
                    && (dots == 0 || (dots == 1 && dot_rest))
                    && (inside > lv(pos) || lv(pos) == 0)
            } else {
                inside >= ends || (dots == 0 && inside == ends - 1)
            };
            if ok {
                out.push((pos, dur, base, dots));
                return;
            }
        }
        let Some((strength, mut at)) = best else {
            // Shorter than the grid: the closest smaller value.
            out.push((pos, dur, 128, 0));
            return;
        };
        if strength >= 12 {
            // No beat to break at: write the longest plain value that fits, then the remainder.
            let mut len = WHOLE;
            while len >= dur && len > g {
                len /= 2;
            }
            at = pos + len.min(dur);
            out.push((pos, at - pos, (WHOLE / len) as u16, 0));
        } else {
            split(pos, at - pos, rest, dot_rest, lv, out);
        }
        (pos, dur) = (at, pos + dur - at);
    }
}

/// Write one voice out bar by bar. `fill` adds rests; secondary voices leave gaps open.
pub fn voice(bars: &[Bar], v: &Voice, fill: bool) -> Vec<Vec<Item>> {
    let mut out = Vec::with_capacity(bars.len());
    for b in bars {
        let mut items: Vec<Item> = vec![];
        let blen = b.end - b.start;
        let full = b.meter.bar();
        let shift = b.shift;
        // Pieces: (start, end, event)
        let mut segs: Vec<(T, T, Option<T>)> = vec![];
        let mut at = b.start;
        let first = v
            .events
            .range(..b.start)
            .next_back()
            .filter(|(s, e)| *s + e.dur > b.start)
            .map(|x| *x.0)
            .unwrap_or(b.start);
        for (&s, e) in v.events.range(first..b.end) {
            let (cs, ce) = (s.max(b.start), (s + e.dur).min(b.end));
            if cs > at {
                segs.push((at, cs, None));
            }
            if ce > cs.max(at) {
                segs.push((cs.max(at), ce, Some(s)));
                at = ce;
            }
        }
        let empty = segs.is_empty();
        if at < b.end {
            segs.push((at, b.end, None));
        }
        if empty {
            if fill {
                items.push(Item {
                    t: b.start,
                    dur: blen,
                    base: 1,
                    dots: 0,
                    tuplet: None,
                    event: None,
                    first: true,
                    cont: false,
                    beam: None,
                    full_bar: true,
                    pair: None,
                });
            }
            out.push(items);
            continue;
        }
        let tups: Vec<(T, Tuplet)> = v
            .tuplets
            .range(..b.end)
            .rev()
            .take_while(|(a, t)| **a + t.dur > b.start)
            .map(|(a, t)| (*a, *t))
            .collect();
        let (num, den) = b.stretch;
        for (s, e, ev) in segs {
            let two = ev.and_then(|x| v.pair(x)).and_then(|(a, n)| {
                let d = v.events[&a].dur;
                let (base, dots) = single(2 * d * num / den)?;
                (a >= b.start && a + 2 * d <= b.end).then_some((a == s, n, base, dots))
            });
            if let Some((first, n, base, dots)) = two {
                items.push(Item {
                    t: s,
                    dur: e - s,
                    base,
                    dots,
                    tuplet: None,
                    event: ev,
                    first: true,
                    cont: false,
                    beam: None,
                    full_bar: false,
                    pair: Some((first, n)),
                });
                continue;
            }
            // Cut at tuplet edges.
            let mut cuts = vec![s, e];
            for (ts, tp) in &tups {
                for c in [*ts, ts + tp.dur] {
                    if c > s && c < e {
                        cuts.push(c);
                    }
                }
            }
            cuts.sort_unstable();
            for w in cuts.windows(2) {
                let (s0, e0) = (w[0], w[1]);
                if s0 == e0 {
                    continue;
                }
                let tup = tups
                    .iter()
                    .find(|(ts, tp)| s0 >= *ts && e0 <= ts + tp.dur)
                    .copied();
                if ev.is_none() && !fill && tup.is_none() {
                    continue;
                }
                let mut parts = vec![];
                if let Some((ts, tp)) = tup {
                    // Exchange files round tuplet lengths, so settle on the nearest written value.
                    let grid = WHOLE / 128;
                    let up = |x: T| {
                        let y = x * num / den * tp.actual as T / tp.normal as T;
                        let near = (y + grid / 2).div_euclid(grid) * grid;
                        if (y - near).abs() <= grid / 4 {
                            near
                        } else {
                            y
                        }
                    };
                    let total = up(tp.dur);
                    let unit = (total / tp.actual as T).max(1);
                    split(
                        up(s0 - ts),
                        up(e0 - ts) - up(s0 - ts),
                        ev.is_none(),
                        true,
                        &|p| level_tuplet(unit, p, total),
                        &mut parts,
                    );
                    if parts.is_empty() {
                        parts.push((0, 0, 128, 0));
                    }
                    // Back to real time by edges, so rounding never opens a gap between pieces.
                    let mut from = s0;
                    let n = parts.len();
                    for i in 0..n {
                        let to = if i + 1 == n {
                            e0
                        } else {
                            (ts + parts[i + 1].0 * tp.normal as T / tp.actual as T * den / num)
                                .clamp(from, e0)
                        };
                        (parts[i].0, parts[i].1) = (from, to - from);
                        from = to;
                    }
                    parts.retain(|p| p.1 > 0);
                } else {
                    split(
                        (s0 - b.start) * num / den + shift,
                        (e0 - s0) * num / den,
                        ev.is_none(),
                        b.meter.compound(),
                        &|p| level(&b.meter, full, p),
                        &mut parts,
                    );
                    for p in &mut parts {
                        p.0 = b.start + (p.0 - shift) * den / num;
                        p.1 = p.1 * den / num;
                    }
                }
                for (t, dur, base, dots) in parts {
                    items.push(Item {
                        t,
                        dur,
                        base,
                        dots,
                        tuplet: tup,
                        event: ev,
                        first: ev.is_none_or(|x| x == t),
                        cont: ev.is_some_and(|x| t + dur < x + v.events[&x].dur),
                        beam: None,
                        full_bar: false,
                        pair: None,
                    });
                }
            }
        }
        beam(b, shift, &mut items);
        out.push(items);
    }
    out
}
fn beam(b: &Bar, shift: T, items: &mut [Item]) {
    let beats = b.meter.beats();
    let group = |t: T, eighths: bool| -> usize {
        let p = (t - b.start) * b.stretch.0 / b.stretch.1 + shift;
        let full = b.meter.bar();
        let (mut s, mut i) = (p.div_euclid(full) * full, 0);
        let round = p.div_euclid(full) as usize * 16;
        for &x in &beats {
            if p < s + x {
                break;
            }
            s += x;
            i += 1;
        }
        // Plain eighths in 4/4 (and 3/4) beam across beats; anything quicker stays inside one.
        if eighths && b.meter.den == 4 {
            if b.meter.num == 4 {
                round + i / 2
            } else if b.meter.num == 3 {
                round
            } else {
                round + i
            }
        } else {
            round + i
        }
    };
    let quick: Vec<usize> = items
        .iter()
        .filter(|i| i.base > 8)
        .map(|i| group(i.t, true))
        .collect();
    let (mut n, mut i) = (0u16, 0);
    while i < items.len() {
        if items[i].event.is_none() || items[i].base < 8 || items[i].pair.is_some() {
            i += 1;
            continue;
        }
        let wide = !quick.contains(&group(items[i].t, true));
        let g = |x: &Item| (group(x.t, wide), x.tuplet.map(|t| t.0));
        let g0 = g(&items[i]);
        let mut j = i + 1;
        while j < items.len()
            && items[j].event.is_some()
            && items[j].base >= 8
            && items[j].pair.is_none()
            && items[j].t == items[j - 1].t + items[j - 1].dur
            && g(&items[j]) == g0
        {
            j += 1;
        }
        if j - i > 1 {
            for it in &mut items[i..j] {
                it.beam = Some(n);
            }
            n += 1;
        }
        i = j;
    }
}

/// Which accidentals to print. Returns one entry per (item index, note index).
pub fn accidentals(key: i8, staff_items: &[(&Item, Vec<(Pitch, bool)>)]) -> Vec<Vec<Option<i8>>> {
    use std::collections::HashMap;
    let mut order: Vec<usize> = (0..staff_items.len()).collect();
    order.sort_by_key(|&i| staff_items[i].0.t);
    let mut state: HashMap<i32, i8> = HashMap::new();
    let mut out: Vec<Vec<Option<i8>>> = staff_items.iter().map(|i| vec![None; i.1.len()]).collect();
    for i in order {
        for (k, (p, tied)) in staff_items[i].1.iter().enumerate() {
            let cur = *state.get(&p.dia()).unwrap_or(&key_alter(key, p.step));
            if *tied {
                continue;
            }
            if cur != p.alter {
                out[i][k] = Some(p.alter);
                state.insert(p.dia(), p.alter);
            }
        }
    }
    out
}
pub fn key_alter(key: i8, step: u8) -> i8 {
    const S: [u8; 7] = [3, 0, 4, 1, 5, 2, 6];
    if key > 0 && S[..key.min(7) as usize].contains(&step) {
        1
    } else if key < 0 && S[7 - (-key).min(7) as usize..].contains(&step) {
        -1
    } else {
        0
    }
}
