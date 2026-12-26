//! Putting bars in and taking them out, which moves everything after them.
use crate::model::*;
use std::collections::BTreeMap;

/// Room for `len` ticks opened at `at`. A note held across the gap carries on after it.
fn open_voice(v: &Voice, at: T, len: T) -> Voice {
    let mut o = Voice::default();
    for (&t, e) in &v.events {
        if t >= at {
            o.events.insert(t + len, e.clone());
        } else if t + e.dur > at && !v.tuplets.iter().any(|(s, x)| *s < at && s + x.dur > at) {
            let mut a = e.clone();
            a.dur = at - t;
            let mut b = Event {
                dur: t + e.dur - at,
                notes: e.notes.clone(),
                slur_stop: std::mem::take(&mut a.slur_stop),
                ..Default::default()
            };
            a.notes.iter_mut().for_each(|n| n.tie = false);
            b.arts = a.arts.iter().copied().filter(|x| x.at_end()).collect();
            a.arts.retain(|x| !x.at_end());
            o.events.insert(t, a);
            o.events.entry(at + len).or_insert(b);
        } else {
            o.events.insert(t, e.clone());
        }
    }
    o.tuplets = v
        .tuplets
        .iter()
        .map(|(&t, &x)| (if t >= at { t + len } else { t }, x))
        .collect();
    o
}
/// Everything from `a` to `b` gone, and what follows moved up to `a`.
fn close_voice(v: &Voice, a: T, b: T) -> Voice {
    let mut o = Voice::default();
    let cut: Vec<(T, T)> = v
        .tuplets
        .iter()
        .map(|(&t, x)| (t, t + x.dur))
        .filter(|(s, e)| (*s < a && *e > a) || (*s < b && *e > b))
        .collect();
    for (&t, e) in &v.events {
        if cut.iter().any(|(s, z)| t >= *s && t < *z) {
            continue;
        }
        if t >= b {
            o.events.insert(t - (b - a), e.clone());
        } else if t < a {
            let mut e = e.clone();
            if t + e.dur > a {
                e.dur = a - t;
                e.notes.iter_mut().for_each(|n| n.tie = false);
            }
            o.events.insert(t, e);
        }
    }
    for (&t, &x) in &v.tuplets {
        if !cut.iter().any(|c| c.0 == t) && (t < a || t >= b) {
            o.tuplets.insert(if t >= b { t - (b - a) } else { t }, x);
        }
    }
    o
}
fn keyed<V: Clone>(m: &BTreeMap<T, V>, f: impl Fn(T) -> Option<T>) -> BTreeMap<T, V> {
    m.iter()
        .filter_map(|(&t, v)| f(t).map(|t| (t, v.clone())))
        .collect()
}
/// `start` moves the moments things begin at, `end` the moments they stop at.
fn everything(
    s: &Score,
    start: &dyn Fn(T) -> Option<T>,
    end: &dyn Fn(T) -> T,
    voice: &dyn Fn(&Voice) -> Voice,
) -> Score {
    let mut n = s.clone();
    n.end = end(s.end);
    for p in &mut n.parts {
        p.voices = p
            .voices
            .iter()
            .map(|(l, v)| (*l, voice(v)))
            .filter(|(_, v)| !v.is_empty())
            .collect();
        p.marks = keyed(&p.marks, start);
        for (&t, ms) in &mut p.marks {
            for m in ms.iter_mut() {
                if let Mark::Hairpin { end: e, .. }
                | Mark::Pedal { end: e }
                | Mark::Octave { end: e, .. } = m
                {
                    *e = end(*e);
                }
            }
            ms.retain(|m| match m {
                Mark::Hairpin { end, .. } | Mark::Pedal { end } | Mark::Octave { end, .. } => {
                    *end > t
                }
                _ => true,
            });
        }
        p.marks.retain(|_, m| !m.is_empty());
        p.clef_changes = keyed(&p.clef_changes, start);
        p.clef_changes.remove(&0);
    }
    n.signs = keyed(&s.signs, start);
    n.odd_bars = keyed(&s.odd_bars, start);
    n.chords = keyed(&s.chords, start);
    n.rehearsal = keyed(&s.rehearsal, start);
    n.endings = keyed(&s.endings, start);
    n.endings.values_mut().for_each(|e| e.end = end(e.end));
    n.endings.retain(|t, e| e.end > *t);
    n
}
/// `n` empty bars before the bar that starts at `at`, or after the last one.
pub fn insert(s: &Score, at: T, n: u32) -> Score {
    let at = at.clamp(0, s.end);
    let meter = if at > 0 {
        s.meter_at(at - 1)
    } else {
        s.meter_at(0)
    };
    let len = meter.bar() * n as T;
    let start = |t: T| Some(if t >= at { t + len } else { t });
    let end = |t: T| if t > at || at == s.end { t + len } else { t };
    let mut o = everything(
        s,
        &start,
        &|t| if t == s.end { t + len } else { end(t) },
        &|v| open_voice(v, at, len),
    );
    // The key, meter and speed in force at the very start stay there.
    let held = |t: T| Some(if t >= at && t > 0 { t + len } else { t });
    o.meters = keyed(&s.meters, held);
    o.keys = keyed(&s.keys, held);
    o.tempos = keyed(&s.tempos, held);
    for (p, old) in o.parts.iter_mut().zip(&s.parts) {
        p.meters = keyed(&old.meters, held);
    }
    // Signs that close the music before stay with it.
    o.signs = BTreeMap::new();
    for (&t, v) in &s.signs {
        for &x in v {
            let to = if t > at || (t == at && x.at_start()) {
                t + len
            } else {
                t
            };
            o.signs.entry(to).or_default().push(x);
        }
    }
    if at == 0 {
        o.pickup = 0;
        if s.pickup > 0 {
            o.odd_bars.insert(
                len,
                OddBar {
                    len: s.pickup,
                    counted: false,
                },
            );
        }
    }
    // A repeat that ends here belongs to the music before; one that begins, to the music after.
    o.barlines = BTreeMap::new();
    for (&t, &b) in &s.barlines {
        match (t.cmp(&at), b) {
            (std::cmp::Ordering::Less, b) => {
                o.barlines.insert(t, b);
            }
            (std::cmp::Ordering::Equal, Barline::RepeatBoth) => {
                o.barlines.insert(t, Barline::RepeatEnd);
                o.barlines.insert(t + len, Barline::RepeatStart);
            }
            (std::cmp::Ordering::Equal, Barline::RepeatStart)
            | (std::cmp::Ordering::Greater, _) => {
                o.barlines.insert(t + len, b);
            }
            (std::cmp::Ordering::Equal, b) => {
                o.barlines.insert(t, b);
            }
        }
    }
    for set in o.takes.values_mut() {
        if set.from >= at {
            set.from += len;
            set.to += len;
        } else if set.to > at {
            let x = at - set.from;
            set.to += len;
            for c in &mut set.clips {
                for l in &mut c.lanes {
                    l.2 = open_voice(&l.2, x, len);
                }
                c.chords = keyed(&c.chords, |t| Some(if t >= x { t + len } else { t }));
            }
        }
    }
    o
}
/// Without the bars from `a` to `b`. The last bar left is never removed.
pub fn delete(s: &Score, a: T, b: T) -> Score {
    let (a, b) = (a.max(0), b.min(s.end));
    if b <= a {
        return s.clone();
    }
    if a == 0 && b == s.end {
        let one = s.bars()[0].end;
        let mut o = delete(s, one, s.end);
        for p in &mut o.parts {
            p.voices.clear();
            p.marks.clear();
        }
        o.chords.clear();
        o.takes.clear();
        o.barlines.clear();
        o.endings.clear();
        o.signs.clear();
        o.rehearsal.clear();
        return o;
    }
    let len = b - a;
    let start = |t: T| {
        if t < a {
            Some(t)
        } else if t >= b {
            Some(t - len)
        } else {
            None
        }
    };
    let end = |t: T| if t <= a { t } else { (t - len).max(a) };
    let mut o = everything(s, &start, &end, &|v| close_voice(v, a, b));
    o.barlines = keyed(&s.barlines, |t| {
        if t == a && t > 0 {
            Some(t)
        } else {
            start(t)
        }
    });
    o.barlines.retain(|t, _| *t <= o.end);
    o.signs = BTreeMap::new();
    for (&t, v) in &s.signs {
        for &x in v {
            // Those at the edges stay if the bar they belong to does.
            let to = match x.at_start() {
                true if t < a => t,
                true if t >= b => t - len,
                false if t <= a && t > 0 => t,
                false if t > b => t - len,
                _ => continue,
            };
            let list = o.signs.entry(to).or_default();
            if !list.contains(&x) {
                list.push(x);
            }
        }
    }
    for (p, old) in o.parts.iter_mut().zip(&s.parts) {
        p.meters = keyed(&old.meters, start);
        let last = old.meters.range(..=b).next_back();
        if let Some((&t, m)) = last.filter(|x| *x.0 > a && *x.0 < b && b < s.end) {
            if s.meters.range(t + 1..=b).next().is_none() {
                p.meters.insert(a, m.clone());
            }
        }
    }
    // What was in force after the gap still is.
    macro_rules! keep {
        ($m:ident, $at:expr) => {
            o.$m = keyed(&s.$m, start);
            if b < s.end && $at(b) != $at((a - 1).max(0)) || a == 0 {
                o.$m.insert(a, $at(b));
            }
        };
    }
    keep!(keys, |t| s.key_at(t));
    keep!(meters, |t| s.meter_at(t));
    let speed = |t: T| s.tempos.range(..=t).next_back().map_or(96, |x| *x.1);
    o.tempos = keyed(&s.tempos, start);
    if (a == 0 && !s.tempos.is_empty()) || b < s.end && speed(b) != speed((a - 1).max(0)) {
        o.tempos.insert(a, speed(b));
    }
    if a == 0 {
        o.pickup = 0;
        if let Some(x) = s.odd_bars.get(&b).filter(|x| !x.counted) {
            o.pickup = x.len;
            o.odd_bars.remove(&0);
        }
    }
    o.takes = BTreeMap::new();
    for (&id, set) in &s.takes {
        if set.from >= a && set.to <= b {
            continue;
        }
        let mut set = set.clone();
        let (x, y) = (
            (a - set.from).clamp(0, set.to - set.from),
            (b - set.from).clamp(0, set.to - set.from),
        );
        if y > x {
            for c in &mut set.clips {
                for l in &mut c.lanes {
                    l.2 = close_voice(&l.2, x, y);
                }
                c.chords = keyed(&c.chords, |t| {
                    if t < x {
                        Some(t)
                    } else if t >= y {
                        Some(t - (y - x))
                    } else {
                        None
                    }
                });
            }
        }
        set.from = end(set.from);
        set.to = end(set.to);
        if set.to > set.from {
            o.takes.insert(id, set);
        }
    }
    o
}
