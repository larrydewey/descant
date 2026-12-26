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
pub use crate::signs::play_order;
fn loudness(d: &str) -> Option<i32> {
    Some(match d {
        "pppp" => 12,
        "ppp" => 20,
        "pp" => 33,
        "p" | "fp" => 49,
        "mp" => 64,
        "mf" => 80,
        "f" => 96,
        "ff" => 112,
        "fff" => 124,
        "ffff" => 127,
        _ => return None,
    })
}
/// Dynamics that belong to one moment only, and how much louder they make it.
fn stress(d: &str) -> i32 {
    match d {
        "sfz" | "sf" | "fz" => 26,
        "sffz" | "ffz" | "fp" => 40,
        "rf" | "rfz" => 16,
        _ => 0,
    }
}
/// Ways of playing, which are also the channels their sounds are on. Only a sampler that knows them hears
/// more than `HELD`; in an exported file there is no difference except for plucking.
pub const HELD: u8 = 0;
pub const SHORT: u8 = 1;
pub const PLUCK: u8 = 2;
pub const ROLL: u8 = 3;
pub const MUTED: u8 = 4;
/// Every second short or plucked note, so that repeated ones are not copies of each other.
pub const OTHER: u8 = 4;
/// Whether there are recordings of an instrument played in some other way than held.
pub fn recorded(program: u8, way: u8) -> bool {
    let strings = matches!(program, 40..=45 | 48..=51 | 110);
    match way % OTHER {
        HELD => way == HELD || matches!(program, 56 | 60),
        SHORT => strings || matches!(program, 56..=58 | 60 | 66 | 68 | 70..=73),
        PLUCK => strings,
        _ => strings || program == 47,
    }
}
/// The level of the expression control when nothing swells.
pub const EVEN: u8 = 100;

/// One player's music as it sounds, repeats included.
pub struct Track {
    pub part: u32,
    /// Set when every voice of a choir is a singer of its own.
    pub lane: Option<Lane>,
    /// Ticks from the start of playing, an order for things at the same moment, and a MIDI message
    /// on the channel of its way of playing.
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
            events: perform(s, p, lane, &order, true),
        })
        .collect()
}
/// How loud a player is at any moment.
struct Level {
    set: Vec<(T, i32)>,
    pins: Vec<(T, T, bool)>,
    stress: Vec<(T, i32)>,
}
impl Level {
    fn new(p: &Part) -> Level {
        let mut l = Level {
            set: vec![(0, 80)],
            pins: vec![],
            stress: vec![],
        };
        for (&t, ms) in &p.marks {
            for m in ms {
                match m {
                    Mark::Dynamic(d) => {
                        if let Some(x) = loudness(d) {
                            l.set.push((t, x));
                        }
                        if stress(d) > 0 {
                            l.stress.push((t, stress(d)));
                        }
                    }
                    Mark::Hairpin { grow, end, .. } => l.pins.push((t, *end, *grow)),
                    // Plain words work until the next dynamic, if there is one before long.
                    Mark::Text(x) => {
                        let soon = p.marks.range(t + 1..t + 16 * WHOLE).find(|(_, v)| {
                            v.iter()
                                .any(|m| matches!(m, Mark::Dynamic(d) if loudness(d).is_some()))
                        });
                        if let Some((grow, z)) = crate::signs::swell(x).zip(soon) {
                            l.pins.push((t, *z.0, grow));
                        }
                    }
                    _ => {}
                }
            }
        }
        // Where a hairpin leads: the dynamic at or soon after its end, or a step up or down.
        let mut made = vec![];
        for &(a, z, grow) in &l.pins {
            let from = l.base(a);
            let next = l.set.iter().find(|x| x.0 >= z && x.0 <= z + Q);
            let to = next
                .map(|x| x.1)
                .unwrap_or(from + if grow { 16 } else { -16 });
            if next.is_none() {
                made.push((z, to.clamp(8, 127)));
            }
        }
        l.set.extend(made);
        l.set.sort_by_key(|x| x.0);
        l
    }
    fn base(&self, t: T) -> i32 {
        self.set[self.set.partition_point(|x| x.0 <= t).max(1) - 1].1
    }
    fn at(&self, t: T) -> i32 {
        let from = self.base(t);
        for &(a, z, _) in self.pins.iter().rev() {
            // A dynamic inside a hairpin takes over from it.
            if a <= t && t < z && !self.set.iter().any(|x| x.0 > a && x.0 <= t) {
                let to = self.set.iter().find(|x| x.0 >= z).map_or(from, |x| x.1);
                let f = (t - a) as f64 / (z - a) as f64;
                return (from + ((to - from) as f64 * f) as i32).clamp(1, 127);
            }
        }
        from.clamp(1, 127)
    }
    fn stress(&self, t: T) -> i32 {
        self.stress.iter().find(|x| x.0 == t).map_or(0, |x| x.1)
    }
    fn swells(&self, a: T, z: T) -> bool {
        self.pins.iter().any(|p| p.0 < z && p.1 > a)
    }
}
/// Where plucking and mutes begin and end, from words such as "pizz." and "con sord.".
fn ways(p: &Part) -> Vec<(T, u8)> {
    // General MIDI has an instrument for plucked strings.
    let (mut pluck, mut muted) = (p.program == 45, false);
    let mut v = vec![(0, if pluck { PLUCK } else { HELD })];
    for (&t, ms) in &p.marks {
        for m in ms {
            let Mark::Text(x) = m else { continue };
            let x = x.to_lowercase();
            if x.contains("pizz") {
                pluck = true;
            }
            if x.contains("arco") {
                pluck = false;
            }
            if x.contains("con sord") || x.starts_with("mute") || x.contains("with mute") {
                muted = true;
            }
            if x.contains("senza sord") || x == "open" || x.contains("mute off") {
                muted = false;
            }
            v.push((
                t,
                if pluck {
                    PLUCK
                } else if muted {
                    MUTED
                } else {
                    HELD
                },
            ));
        }
    }
    v
}
/// The next note up or down in the key.
fn beside(s: &Score, t: T, p: Pitch, up: bool) -> Pitch {
    let d = p.dia() + if up { 1 } else { -1 };
    let step = d.rem_euclid(7) as u8;
    Pitch::new(
        step,
        crate::notate::key_alter(s.key_at(t), step),
        d.div_euclid(7) as i8,
    )
}
/// Slurs from the music before that end on one of this note's grace notes.
fn ends(e: &Event) -> i32 {
    let mut own = false;
    let mut n = 0;
    for g in &e.grace {
        if g.slur_end {
            n += !own as i32;
            own = false;
        }
        own |= g.slur;
    }
    n
}
fn perform(
    s: &Score,
    p: &Part,
    only: Option<Lane>,
    order: &[(T, T)],
    rich: bool,
) -> Vec<(T, u8, [u8; 3])> {
    let mut ev: Vec<(T, u8, [u8; 3])> = vec![];
    let level = Level::new(p);
    let ways = ways(p);
    let drums = p.unpitched();
    let bowed = matches!(p.program, 40..=45 | 48..=51 | 110) && !drums;
    // Instruments whose notes can grow and fade while they sound.
    let sings = matches!(p.program, 16..=23 | 40..=44 | 48..=79 | 110) && !drums;
    let mut even = [EVEN; 16];
    let mut count = 0u32;
    let key = |x: &Note| {
        if drums {
            p.drum(x)
        } else {
            x.pitch.midi().clamp(0, 127) as u8
        }
    };
    let mut start = 0;
    for (a, b) in order {
        let off = start - a;
        start += b - a;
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
            let mut held: Vec<(Pitch, u8)> = vec![];
            // Slurs already open where this passage begins.
            let mut slurs: i32 = v
                .events
                .range(..*a)
                .map(|(_, e)| e.slur_start as i32 - e.slur_stop as i32 - ends(e))
                .sum();
            for (&t, e) in v.events.range(*a..*b) {
                slurs = (slurs - e.slur_stop as i32 - ends(e)).max(0) + e.slur_start as i32;
                if e.cue {
                    held.clear();
                    continue;
                }
                let has = |x| e.arts.contains(&x);
                let full = e.dur.min(b - t);
                let short = has(Art::Staccatissimo) || has(Art::Staccato);
                let way = ways[ways.partition_point(|x| x.0 <= t).max(1) - 1].1;
                let roll = rich
                    && !drums
                    && (bowed && e.tremolo > 2
                        || p.program == 47 && (e.tremolo > 1 || has(Art::Trill)));
                let mut ch = if drums {
                    HELD
                } else if way == PLUCK && bowed {
                    PLUCK
                } else if !rich {
                    HELD
                } else if roll {
                    ROLL
                } else if short && e.dur <= Q && recorded(p.program, SHORT) {
                    SHORT
                } else if recorded(p.program, way) {
                    way
                } else {
                    HELD
                };
                if rich && matches!(ch, SHORT | PLUCK) {
                    count += 1;
                    if count.is_multiple_of(2) {
                        ch += OTHER;
                    }
                }
                let len = if ch % OTHER == SHORT || ch % OTHER == PLUCK {
                    // The recording is already short; cutting it would only lose its end.
                    full.max(Q / 4).min(b - t)
                } else if has(Art::Staccatissimo) {
                    full / 4
                } else if has(Art::Staccato) {
                    full / 2
                } else if has(Art::Tenuto) || slurs > 0 {
                    full
                } else {
                    full - (full / 16).min(Q / 16)
                };
                let vel = (level.at(t)
                    + level.stress(t)
                    + if has(Art::Accent) {
                        14
                    } else if has(Art::Marcato) {
                        20
                    } else {
                        0
                    })
                .clamp(1, 127);
                if rich && sings && matches!(ch, HELD | ROLL | MUTED) {
                    let c = ch as usize;
                    let swell = level.swells(t, t + full);
                    let start = if held.is_empty() {
                        EVEN as i32
                    } else {
                        even[c] as i32
                    };
                    if even[c] as i32 != start {
                        ev.push((t + off, 2, [0xb0 | ch, 11, start as u8]));
                        even[c] = start as u8;
                    }
                    if swell {
                        let from = level.at(t).max(1);
                        let mut x = Q / 4;
                        while x < full {
                            let to = (start * level.at(t + x) / from).clamp(8, 127) as u8;
                            if to != even[c] {
                                ev.push((t + off + x, 1, [0xb0 | ch, 11, to]));
                                even[c] = to;
                            }
                            x += Q / 4;
                        }
                    }
                }
                let vel = vel as u8;
                let (on, end) = (0x90 | ch, 0x80 | ch);
                // Back and forth between two notes, over the time of both.
                if let Some((first, strokes)) = v.pair(t) {
                    held.clear();
                    if first != t {
                        continue;
                    }
                    let two = &v.events[&(t + e.dur)];
                    let written = 2 * e.dur;
                    let mut step = Q;
                    while step > written {
                        step /= 2;
                    }
                    let step = (step >> strokes).max(Q / 16);
                    let mut x = 0;
                    let mut n = 0;
                    while x < written && t + x < *b {
                        for k in if n % 2 == 0 { &e.notes } else { &two.notes } {
                            ev.push((t + off + x, 3, [on, key(k), vel]));
                            ev.push((t + off + (x + step).min(written), 2, [end, key(k), 0]));
                        }
                        x += step;
                        n += 1;
                    }
                    continue;
                }
                // Grace notes are quick and borrow their time from the note they lead to.
                let each = (Q / 8).min(len / (2 * e.grace.len().max(1) as T));
                let lead = each * e.grace.len() as T;
                for (n, g) in e.grace.iter().enumerate().filter(|_| each > 0) {
                    let x = t + off + each * n as T;
                    for &pitch in &g.notes {
                        let k = key(&Note {
                            pitch,
                            tie: false,
                            drum: 0,
                        });
                        ev.push((x, 3, [on, k, vel]));
                        ev.push((x + each, 2, [end, k, 0]));
                    }
                }
                let spread = if has(Art::Arpeggio) {
                    (Q / 12).min((len - lead) / (2 * e.notes.len() as T))
                } else {
                    0
                };
                let again = if e.tremolo > 0 && !roll {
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
                    let mut k = key(nt);
                    let from = lead + spread * n as T;
                    // A long roll on a drum or cymbal is one recording.
                    let rolled = match k {
                        38 | 40 if rich && drums && e.tremolo > 2 => Some(102),
                        54 if rich && drums && e.tremolo > 2 => Some(104),
                        49 | 51 | 57 | 59 if rich && drums && e.tremolo > 2 => Some(105),
                        _ => None,
                    };
                    let again = if rolled.is_some() { T::MAX } else { again };
                    k = rolled.unwrap_or(k);
                    let before = held.iter().find(|h| h.0 == nt.pitch).map(|h| h.1);
                    // The top note carries the ornament.
                    let top = n + 1 == e.notes.len() && before.is_none() && !drums && !roll;
                    let turn = |up: bool| beside(s, t, nt.pitch, up).midi().clamp(0, 127) as u8;
                    let quick = (Q / 8).min(len / 8);
                    let mut from2 = from;
                    if top && quick > 0 && has(Art::Trill) {
                        let mut x = from;
                        let mut i = 0;
                        while x + quick <= len {
                            let y = if i % 2 == 0 { k } else { turn(true) };
                            ev.push((t + off + x, 3, [on, y, vel]));
                            ev.push((t + off + x + quick, 2, [end, y, 0]));
                            x += quick;
                            i += 1;
                        }
                        continue;
                    }
                    let few: Vec<u8> = if !top || quick == 0 {
                        vec![]
                    } else if has(Art::Mordent) {
                        vec![k, turn(false)]
                    } else if has(Art::ShortTrill) {
                        vec![k, turn(true)]
                    } else if has(Art::Turn) {
                        vec![turn(true), k, turn(false)]
                    } else if has(Art::InvertedTurn) {
                        vec![turn(false), k, turn(true)]
                    } else {
                        vec![]
                    };
                    for y in few {
                        ev.push((t + off + from2, 3, [on, y, vel]));
                        ev.push((t + off + from2 + quick, 2, [end, y, 0]));
                        from2 += quick;
                    }
                    let end = 0x80 | before.unwrap_or(ch);
                    if before.is_none() {
                        ev.push((t + off + from2, 3, [on, k, vel]));
                    }
                    let mut x = from2.saturating_add(again);
                    while x < len {
                        ev.push((t + off + x, 2, [end, k, 0]));
                        ev.push((t + off + x, 3, [(end & 15) | 0x90, k, vel]));
                        x += again;
                    }
                    // Only hold on if the next event really has this pitch.
                    let next = nt.tie
                        && rolled.is_none()
                        && v.events.range(t + 1..*b).next().is_some_and(|(nt2, ne)| {
                            *nt2 == t + e.dur
                                && ne.pair == 0
                                && !ne.cue
                                && ne.notes.iter().any(|x| x.pitch == nt.pitch)
                        });
                    if next {
                        now.push((nt.pitch, end & 15));
                    } else {
                        ev.push((t + off + len.max(from2 + 1), 2, [end, k, 0]));
                    }
                }
                held = now;
            }
        }
    }
    ev
}
/// The meters a MIDI file needs, where a bar that is short, such as a pickup, has one of its own.
fn meters(s: &Score) -> std::collections::BTreeMap<T, Meter> {
    let own = |len: T| {
        let fits = |d: &&u8| len % (WHOLE / **d as T) == 0 && len / (WHOLE / **d as T) <= 64;
        let den = *[4u8, 8, 16, 32].iter().find(fits)?;
        let num = (len / (WHOLE / den as T)) as u8;
        Some(Meter { num, den })
    };
    let mut m = std::collections::BTreeMap::new();
    for b in s.bars() {
        let len = b.end - b.start;
        let real = own(len).filter(|_| len != b.meter.bar());
        m.insert(b.start, real.unwrap_or(b.meter.clone()));
    }
    m
}
pub fn export(s: &Score) -> Vec<u8> {
    let order = play_order(s);
    let meters = meters(s);
    let meter_at = |t: T| meters.range(..=t).next_back().map(|x| x.1);
    let turns = |t: &T| meter_at(*t) != meter_at(*t - 1);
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
            let m = meter_at(t).cloned().unwrap_or_else(|| s.meter_at(t));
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
            .chain(meters.range(a + 1..*b).map(|x| *x.0).filter(turns))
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
        let ch = if p.unpitched() {
            9
        } else {
            let c = (n % 15) as u8;
            if c >= 9 {
                c + 1
            } else {
                c
            }
        };
        let program = if p.unpitched() { 0 } else { p.program };
        let mut ev = vec![(0, 0, vec![0xc0 | ch, program])];
        let mut nm = vec![0xff, 3];
        vlq(p.name.len() as u32, &mut nm);
        nm.extend(p.name.bytes());
        ev.push((0, 0, nm));
        let mut plucked = false;
        let mut music = perform(s, p, None, &order, false);
        music.sort_by_key(|e| (e.0, e.1));
        for (t, o, m) in music {
            // Plucked strings are an instrument of their own in General MIDI.
            if m[0] & 0xf0 == 0x90 && plucked != (m[0] & 15 == PLUCK) {
                plucked = !plucked;
                let program = if plucked { 45 } else { p.program };
                ev.push((t, 2, vec![0xc0 | ch, program]));
            }
            ev.push((t, o, vec![(m[0] & 0xf0) | ch, m[1], m[2]]));
        }
        for (i, (a, b)) in order.iter().enumerate() {
            for e in p.voices.values().flat_map(|v| v.events.range(*a..*b)) {
                if let Some(l) = e.1.lyrics.first() {
                    let text = format!("{}{}", l.text, if l.hyphen { "-" } else { " " });
                    let mut b = vec![0xff, 5];
                    vlq(text.len() as u32, &mut b);
                    b.extend(text.bytes());
                    ev.push((e.0 + starts[i] - a, 2, b));
                }
            }
        }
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
