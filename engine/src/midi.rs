//! Standard MIDI file export, with dynamics, articulation and repeats played out.
use crate::model::*;

const DIV: T = Q / 480;
fn vlq(mut n: u32, out: &mut Vec<u8>) {
    let mut b = vec![(n & 127) as u8];
    while {
        n >>= 7;
        n > 0
    } {
        b.push((n & 127) as u8 | 128);
    }
    out.extend(b.iter().rev());
}
fn track(mut ev: Vec<(T, u8, Vec<u8>)>) -> Vec<u8> {
    ev.sort_by_key(|e| (e.0, e.1));
    let (mut d, mut at) = (vec![], 0);
    for (t, _, b) in ev {
        vlq(((t - at) / DIV) as u32, &mut d);
        at = t / DIV * DIV;
        d.extend(b);
    }
    d.extend([0, 0xff, 0x2f, 0]);
    let mut o = b"MTrk".to_vec();
    o.extend((d.len() as u32).to_be_bytes());
    o.extend(d);
    o
}
/// Score ranges in the order they are played, with repeats and numbered endings followed.
pub fn play_order(s: &Score) -> Vec<(T, T)> {
    let mut stops: Vec<T> = s
        .barlines
        .iter()
        .filter(|b| b.1.starts() || b.1.ends())
        .map(|b| *b.0)
        .chain(s.endings.iter().flat_map(|(t, e)| [*t, e.end]))
        .filter(|t| *t > 0 && *t < s.end)
        .chain([s.end])
        .collect();
    stops.sort_unstable();
    stops.dedup();
    // How many times the passage closing at `t` is played.
    let times = |t: T| -> u8 {
        let Some((mut a, mut e)) = s.endings.range(..t).next_back().filter(|x| x.1.end >= t) else {
            return 2;
        };
        while let Some(x) = s.endings.range(..a).next_back().filter(|x| x.1.end == *a) {
            (a, e) = x;
        }
        let mut n = 2;
        loop {
            n = n.max(e.numbers.iter().copied().max().unwrap_or(1));
            match s.endings.get(&e.end) {
                Some(x) => e = x,
                None => return n,
            }
        }
    };
    let mut v: Vec<(T, T)> = vec![];
    let (mut at, mut open, mut pass) = (0, 0, 1u8);
    let mut skipping = false;
    while at < s.end && v.len() < 20_000 {
        if s.starts_repeat(at) && at != open {
            (open, pass) = (at, 1);
        }
        if let Some(e) = s.endings.get(&at) {
            if !e.numbers.contains(&pass) && e.end > at {
                skipping = true;
                at = e.end;
                continue;
            }
        }
        // Past the last ending the music goes on as if nothing had been repeated.
        if skipping && !s.endings.contains_key(&at) {
            (open, pass) = (at, 1);
        }
        skipping = false;
        let Some(&next) = stops.iter().find(|t| **t > at) else {
            break;
        };
        v.push((at, next));
        let closes = s.endings.values().any(|e| e.end == next);
        at = next;
        if s.ends_repeat(next) {
            if pass < times(next) {
                pass += 1;
                at = open;
            } else {
                (open, pass) = (next, 1);
            }
        } else if closes {
            (open, pass) = (next, 1);
        }
    }
    v
}
fn loudness(d: &str) -> Option<i32> {
    Some(match d {
        "ppp" => 20,
        "pp" => 33,
        "p" => 49,
        "mp" => 64,
        "mf" => 80,
        "f" => 96,
        "ff" => 112,
        "fff" => 124,
        "sfz" | "fz" | "sf" => 112,
        "fp" => 96,
        _ => return None,
    })
}
/// One player's music as it sounds, repeats included.
pub struct Track {
    pub part: u32,
    /// Set when every voice of a choir is a singer of its own.
    pub lane: Option<Lane>,
    /// Ticks from the start of playing, an order for things at the same moment, and a MIDI message
    /// on channel 0.
    pub events: Vec<(T, u8, [u8; 3])>,
}
/// Choir voices sing separately; everyone else plays all their own notes.
pub fn players(p: &Part) -> Vec<Option<Lane>> {
    if p.family == "Voice" && p.voices.len() > 1 {
        p.voices.keys().map(|l| Some(*l)).collect()
    } else {
        vec![None]
    }
}
pub fn play(s: &Score) -> Vec<Track> {
    let order = play_order(s);
    s.parts
        .iter()
        .flat_map(|p| players(p).into_iter().map(move |l| (p, l)))
        .map(|(p, lane)| Track {
            part: p.id,
            lane,
            events: perform(p, lane, &order),
        })
        .collect()
}
fn perform(p: &Part, only: Option<Lane>, order: &[(T, T)]) -> Vec<(T, u8, [u8; 3])> {
    let mut starts = vec![];
    let mut acc = 0;
    for (a, b) in order {
        starts.push(acc);
        acc += b - a;
    }
    let mut ev: Vec<(T, u8, [u8; 3])> = vec![];
    let level = |t: T| -> i32 {
        let mut base = (0, 80);
        for (&mt, ms) in p.marks.range(..=t) {
            for m in ms {
                if let Mark::Dynamic(d) = m {
                    if let Some(l) = loudness(d) {
                        base = (mt, l);
                    }
                }
            }
        }
        for (&mt, ms) in p.marks.range(..=t) {
            for m in ms {
                if let Mark::Hairpin { grow, end } = m {
                    if mt >= base.0 && *end > mt {
                        let target = p
                            .marks
                            .range(*end..)
                            .next()
                            .and_then(|x| {
                                x.1.iter().find_map(|m| {
                                    if let Mark::Dynamic(d) = m {
                                        loudness(d)
                                    } else {
                                        None
                                    }
                                })
                            })
                            .unwrap_or(base.1 + if *grow { 16 } else { -16 });
                        let f = ((t - mt) as f64 / (end - mt) as f64).min(1.0);
                        base.1 += ((target - base.1) as f64 * f) as i32;
                    }
                }
            }
        }
        base.1.clamp(1, 127)
    };
    for (i, (a, b)) in order.iter().enumerate() {
        let off = starts[i] - a;
        for (&t, ms) in p.marks.range(..*b) {
            for m in ms {
                if let Mark::Pedal { end } = m {
                    let (x, y) = (t.max(*a), (*end).min(*b));
                    if x < y {
                        ev.push((x + off, 2, [0xb0, 64, 127]));
                        ev.push((y + off, 1, [0xb0, 64, 0]));
                    }
                }
            }
        }
        for (_, v) in p.voices.iter().filter(|v| only.is_none_or(|l| l == *v.0)) {
            let mut held: Vec<Pitch> = vec![];
            for (&t, e) in v.events.range(*a..*b) {
                if e.cue {
                    held.clear();
                    continue;
                }
                let has = |x| e.arts.contains(&x);
                let full = e.dur.min(b - t);
                let len = if has(Art::Staccatissimo) {
                    full / 4
                } else if has(Art::Staccato) {
                    full / 2
                } else if has(Art::Tenuto) {
                    full
                } else {
                    full - (full / 16).min(Q / 16)
                };
                let vel = (level(t)
                    + if has(Art::Accent) {
                        14
                    } else if has(Art::Marcato) {
                        20
                    } else {
                        0
                    })
                .clamp(1, 127) as u8;
                // Grace notes are quick and borrow their time from the note they lead to.
                let each = (Q / 8).min(len / (2 * e.grace.len().max(1) as T));
                let lead = each * e.grace.len() as T;
                for (n, g) in e.grace.iter().enumerate().filter(|_| each > 0) {
                    let x = t + off + each * n as T;
                    for p in &g.notes {
                        let k = p.midi().clamp(0, 127) as u8;
                        ev.push((x, 3, [0x90, k, vel]));
                        ev.push((x + each, 2, [0x80, k, 0]));
                    }
                }
                let roll = if has(Art::Arpeggio) {
                    (Q / 12).min((len - lead) / (2 * e.notes.len() as T))
                } else {
                    0
                };
                let again = if e.tremolo > 0 {
                    let mut step = Q;
                    while step > e.dur && step > Q / 8 {
                        step /= 2;
                    }
                    (step >> e.tremolo).max(Q / 16)
                } else {
                    T::MAX
                };
                let mut now = vec![];
                for (n, nt) in e.notes.iter().enumerate() {
                    let k = nt.pitch.midi().clamp(0, 127) as u8;
                    let from = lead + roll * n as T;
                    if !held.contains(&nt.pitch) {
                        ev.push((t + off + from, 3, [0x90, k, vel]));
                    }
                    let mut x = from.saturating_add(again);
                    while x < len {
                        ev.push((t + off + x, 2, [0x80, k, 0]));
                        ev.push((t + off + x, 3, [0x90, k, vel]));
                        x += again;
                    }
                    // Only hold on if the next event really has this pitch.
                    let next = nt.tie
                        && v.events.range(t + 1..*b).next().is_some_and(|(nt2, ne)| {
                            *nt2 == t + e.dur && ne.notes.iter().any(|x| x.pitch == nt.pitch)
                        });
                    if next {
                        now.push(nt.pitch);
                    } else {
                        ev.push((t + off + len, 2, [0x80, k, 0]));
                    }
                }
                held = now;
            }
        }
    }
    ev
}
pub fn export(s: &Score) -> Vec<u8> {
    let order = play_order(s);
    let mut starts = vec![];
    let mut acc = 0;
    for (a, b) in &order {
        starts.push(acc);
        acc += b - a;
    }
    let mut tracks = vec![];
    let mut ev = vec![];
    if !s.title.is_empty() {
        let mut b = vec![0xff, 3];
        vlq(s.title.len() as u32, &mut b);
        b.extend(s.title.bytes());
        ev.push((0, 0, b));
    }
    for (i, (a, b)) in order.iter().enumerate() {
        let off = starts[i] - a;
        let mut at = |t: T| {
            let q = *s.tempos.range(..=t).next_back().map_or(&96, |x| x.1);
            let us = 60_000_000 / q.max(1);
            ev.push((
                (t + off),
                1,
                vec![0xff, 0x51, 3, (us >> 16) as u8, (us >> 8) as u8, us as u8],
            ));
            let m = s.meter_at(t);
            ev.push((
                t + off,
                1,
                vec![0xff, 0x58, 4, m.num, m.den.trailing_zeros() as u8, 24, 8],
            ));
            ev.push((t + off, 1, vec![0xff, 0x59, 2, s.key_at(t) as u8, 0]));
        };
        at(*a);
        let mut changes: Vec<T> = s
            .tempos
            .range(a + 1..*b)
            .map(|x| *x.0)
            .chain(s.meters.range(a + 1..*b).map(|x| *x.0))
            .chain(s.keys.range(a + 1..*b).map(|x| *x.0))
            .collect();
        changes.sort_unstable();
        changes.dedup();
        for t in changes {
            at(t);
        }
    }
    tracks.push(track(ev));
    for (n, p) in s.parts.iter().enumerate() {
        let ch = {
            let c = (n % 15) as u8;
            if c >= 9 {
                c + 1
            } else {
                c
            }
        };
        let mut ev = vec![(0, 0, vec![0xc0 | ch, p.program])];
        let mut nm = vec![0xff, 3];
        vlq(p.name.len() as u32, &mut nm);
        nm.extend(p.name.bytes());
        ev.push((0, 0, nm));
        ev.extend(
            perform(p, None, &order)
                .into_iter()
                .map(|(t, o, m)| (t, o, vec![m[0] | ch, m[1], m[2]])),
        );
        tracks.push(track(ev));
    }
    let mut o = b"MThd".to_vec();
    o.extend(6u32.to_be_bytes());
    o.extend(1u16.to_be_bytes());
    o.extend((tracks.len() as u16).to_be_bytes());
    o.extend(480u16.to_be_bytes());
    for t in tracks {
        o.extend(t);
    }
    o
}
