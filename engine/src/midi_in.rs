//! Opens MIDI files. A MIDI file says when keys go down and up, and nothing about how the music is written, so the
//! rhythm, voices, hands and spelling are worked out here.
use crate::instruments;
use crate::model::*;
use crate::musicxml::Report;
use std::collections::BTreeMap;

struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn number(&mut self) -> Option<u32> {
        let mut n = 0u32;
        for _ in 0..4 {
            let b = self.byte()?;
            n = n << 7 | (b & 127) as u32;
            if b < 128 {
                return Some(n);
            }
        }
        None
    }
}
#[derive(Clone, Copy, Debug)]
struct Played {
    on: T,
    off: T,
    key: u8,
    vel: u8,
}
#[derive(Default)]
struct Line {
    track: usize,
    channel: u8,
    program: u8,
    name: String,
    notes: Vec<Played>,
    pedal: Vec<(T, bool)>,
    words: Vec<(T, String)>,
}
/// Longer than any real piece: a week at a fast tempo.
const FAR: T = WHOLE * 90_000;

fn text(b: &[u8]) -> String {
    let s = match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|&c| c as char).collect(),
    };
    s.chars().filter(|c| !c.is_control()).collect()
}

pub fn import(b: &[u8]) -> Result<(Score, Report), String> {
    let mut b = Bytes(b);
    // Some files are wrapped in a RIFF container.
    if b.0.starts_with(b"RIFF") {
        let at = b.0.windows(4).position(|w| w == b"MThd");
        b.0 = &b.0[at.ok_or("this is not a MIDI file")?..];
    }
    if b.take(4) != Some(b"MThd") {
        return Err("this is not a MIDI file".into());
    }
    let cut = || "this MIDI file is cut short".to_string();
    let size = u32::from_be_bytes(b.take(4).ok_or_else(cut)?.try_into().unwrap());
    let head = b
        .take(size as usize)
        .filter(|h| h.len() >= 6)
        .ok_or_else(cut)?;
    let format = u16::from_be_bytes([head[0], head[1]]);
    let div = i16::from_be_bytes([head[4], head[5]]);
    // Files counted in film frames have no beats; take them at 120 a minute.
    let div: i64 = if div < 0 {
        ((div >> 8) as i64).abs() * (div as i64 & 0xff).max(1) / 2
    } else {
        div.max(1) as i64
    }
    .max(1);
    let mut rep = Report::default();
    let mut lines: Vec<Line> = vec![];
    let mut titles: Vec<(usize, String)> = vec![];
    let mut tempos: BTreeMap<T, u32> = BTreeMap::new();
    let mut meters: BTreeMap<T, Meter> = BTreeMap::new();
    let mut keys: BTreeMap<T, i8> = BTreeMap::new();
    let mut words: Vec<(usize, T, String)> = vec![];
    let mut after = 0;
    let mut no = 0;
    while let Some(tag) = b.take(4) {
        let Some(n) = b.take(4) else { break };
        let n = u32::from_be_bytes(n.try_into().unwrap()) as usize;
        let body = b.take(n.min(b.0.len())).unwrap_or(&[]);
        if tag != b"MTrk" {
            continue;
        }
        no += 1;
        let mut t = Bytes(body);
        // Format 2 holds one tune after another.
        let base = if format == 2 { after } else { 0 };
        let mut at = 0i64;
        let mut run = 0u8;
        let mut name = String::new();
        let mut by: BTreeMap<u8, Line> = BTreeMap::new();
        let mut down: BTreeMap<(u8, u8), Vec<(T, u8)>> = BTreeMap::new();
        let mut now = base;
        while let Some(d) = t.number() {
            at += d as i64;
            now = (base + at * Q / div).min(FAR);
            let Some(&first) = t.0.first() else { break };
            let st = if first >= 128 {
                t.byte();
                first
            } else {
                run
            };
            match st {
                0xff => {
                    let Some((k, n)) = t.byte().zip(t.number()) else {
                        break;
                    };
                    let Some(d) = t.take(n as usize) else { break };
                    match (k, d.len()) {
                        (3, _) if name.is_empty() => name = text(d).trim().into(),
                        (5, _) => words.push((no, now, text(d))),
                        // Karaoke files keep the words in plain text.
                        (1, _) if now > base && !d.starts_with(b"@") => {
                            words.push((no, now, text(d)))
                        }
                        (0x51, 3) => {
                            let us = (d[0] as u32) << 16 | (d[1] as u32) << 8 | d[2] as u32;
                            let q = (60_000_000.0 / us.max(1) as f64).round();
                            tempos.insert(now, q.clamp(10.0, 400.0) as u32);
                        }
                        (0x58, 2..) if d[0] > 0 && d[0] <= 64 && d[1] <= 5 => {
                            meters.insert(
                                now,
                                Meter {
                                    num: d[0],
                                    den: 1 << d[1],
                                },
                            );
                        }
                        (0x59, 1..) if (d[0] as i8).abs() <= 7 => {
                            keys.insert(now, d[0] as i8);
                        }
                        (0x2f, _) => break,
                        _ => {}
                    }
                }
                0xf0 | 0xf7 => {
                    let Some(n) = t.number() else { break };
                    if t.take(n as usize).is_none() {
                        break;
                    }
                }
                0x80..=0xef => {
                    run = st;
                    let ch = st & 15;
                    let Some(x) = t.byte() else { break };
                    let x = x & 127;
                    let y = if (0xc0..0xe0).contains(&st) {
                        0
                    } else {
                        match t.byte() {
                            Some(y) => y & 127,
                            None => break,
                        }
                    };
                    let l = by.entry(ch).or_insert_with(|| Line {
                        track: no,
                        channel: ch,
                        ..Default::default()
                    });
                    match st >> 4 {
                        9 if y > 0 => down.entry((ch, x)).or_default().push((now, y)),
                        8 | 9 => {
                            if let Some((on, vel)) = down
                                .get_mut(&(ch, x))
                                .filter(|v| !v.is_empty())
                                .map(|v| v.remove(0))
                            {
                                l.notes.push(Played {
                                    on,
                                    off: now.max(on + 1),
                                    key: x,
                                    vel,
                                });
                            }
                        }
                        0xb if x == 64 => l.pedal.push((now, y >= 64)),
                        // The instrument the first notes are played on.
                        0xc if l.notes.is_empty() => l.program = x,
                        _ => {}
                    }
                }
                _ => break,
            }
        }
        for ((ch, key), v) in down {
            for (on, vel) in v {
                if let Some(l) = by.get_mut(&ch) {
                    l.notes.push(Played {
                        on,
                        off: now.max(on + Q),
                        key,
                        vel,
                    });
                }
            }
        }
        after = after.max(now);
        if by.values().all(|l| l.notes.is_empty()) && !name.is_empty() {
            titles.push((no, name.clone()));
        }
        let many = by.values().filter(|l| !l.notes.is_empty()).count() > 1;
        for (_, mut l) in by {
            if !l.notes.is_empty() {
                l.name = if many { String::new() } else { name.clone() };
                l.notes.sort_by_key(|n| (n.on, n.key));
                lines.push(l);
            }
        }
    }
    if lines.is_empty() {
        return Err("there are no notes in this MIDI file".into());
    }
    if lines.len() > 200 {
        return Err("this MIDI file has too many instruments".into());
    }
    sing(&mut lines, words);
    // One short bar before the real meter is how a pickup is written. Beats are counted from the barline after it,
    // so everything waits until that is on a whole beat, and moves back at the end.
    let mut two = meters.iter().map(|(t, m)| (*t, m.clone()));
    let mut pickup = 0;
    if let (Some((0, short)), Some((t, real))) = (two.next(), two.next()) {
        if t == short.bar() && t < real.bar() {
            pickup = t;
            meters.remove(&t);
            meters.insert(0, real);
        }
    }
    let pad = (-pickup).rem_euclid(Q);
    if pad > 0 {
        for l in &mut lines {
            for n in &mut l.notes {
                n.on += pad;
                n.off += pad;
            }
            l.pedal.iter_mut().for_each(|p| p.0 += pad);
            l.words.iter_mut().for_each(|w| w.0 += pad);
        }
        tempos = later(tempos, pad);
        meters = later(meters, pad);
        keys = later(keys, pad);
    }
    let last = lines
        .iter()
        .flat_map(|l| &l.notes)
        .map(|n| n.off)
        .max()
        .unwrap_or(0);
    let mut s = Score {
        title: titles
            .into_iter()
            .find(|t| t.0 == 1)
            .map_or(String::new(), |t| t.1),
        meters: BTreeMap::new(),
        keys: BTreeMap::new(),
        tempos: BTreeMap::new(),
        ..Default::default()
    };
    for (t, m) in meters {
        // Meters begin on barlines, which are where the one before says.
        let t = if t < Q / 4 {
            0
        } else {
            (t + Q / 8) / (Q / 4) * (Q / 4)
        };
        if s.meters.range(..=t).next_back().map(|x| x.1) != Some(&m) {
            s.meters.insert(t, m);
        }
    }
    s.meters.entry(0).or_insert(Meter { num: 4, den: 4 });
    s.pickup = pickup + pad;
    for (t, q) in tempos {
        let t = if t < Q / 4 { 0 } else { (t + Q / 2) / Q * Q };
        // A played tempo wavers all the time; keep what a reader would notice.
        let was = s.tempos.range(..=t).next_back().map(|x| *x.1);
        if was.is_none_or(|w| w.abs_diff(q) * 20 > w) {
            s.tempos.insert(t, q);
        }
    }
    s.tempos.entry(0).or_insert(120);
    // A key of C is what programs write when they do not know, so it has to fit the notes.
    if keys.values().any(|k| *k != 0) || !keys.is_empty() && plain(&lines) {
        for (t, k) in keys {
            let t = if t < Q / 4 { 0 } else { (t + Q / 2) / Q * Q };
            if s.keys.range(..=t).next_back().map(|x| x.1) != Some(&k) {
                s.keys.insert(t, k);
            }
        }
    }
    s.keys.entry(0).or_insert_with(|| likely_key(&lines));
    let mut rounded = 0;
    let mut i = 0;
    let mut id = 0;
    while i < lines.len() {
        id += 1;
        // A pianist's hands are often two tracks.
        let two = i + 1 < lines.len() && hands(&lines[i], &lines[i + 1]);
        let l = &lines[i];
        let mut p = player(id, l, two);
        let split: Vec<Vec<Played>> = if two {
            vec![lines[i].notes.clone(), lines[i + 1].notes.clone()]
        } else if p.clefs.len() > 1 {
            apart(&l.notes)
        } else {
            vec![l.notes.clone()]
        };
        for (staff, notes) in split.into_iter().enumerate() {
            let words = if staff == 0 { &l.words[..] } else { &[] };
            let (voices, off) = write(&s, &p, &notes, words);
            rounded += off;
            for (n, v) in voices.into_iter().enumerate() {
                p.voices.insert((staff as u8, n as u8), v);
            }
        }
        let mut pedal = l.pedal.clone();
        if two {
            pedal.extend(&lines[i + 1].pedal);
            pedal.sort_unstable();
        }
        press(&mut p, &pedal, last);
        shade(&s, &mut p, &l.notes);
        s.parts.push(p);
        i += 1 + two as usize;
    }
    if rounded > 0 {
        rep.skipped
            .insert("note moved to the nearest beat".into(), rounded);
    }
    if pad > 0 {
        s.pickup = pickup;
        s.tempos = later(s.tempos, -pad);
        s.meters = later(s.meters, -pad);
        s.keys = later(s.keys, -pad);
        for p in &mut s.parts {
            for v in p.voices.values_mut() {
                *v = crate::edit::shift(std::mem::take(v), -pad);
            }
            p.marks = later(std::mem::take(&mut p.marks), -pad);
            for m in p.marks.values_mut().flatten() {
                if let Mark::Hairpin { end, .. } | Mark::Pedal { end } | Mark::Octave { end, .. } =
                    m
                {
                    *end -= pad;
                }
            }
        }
    }
    let end = s
        .parts
        .iter()
        .flat_map(|p| p.voices.values())
        .filter_map(|v| v.events.iter().next_back().map(|(t, e)| t + e.dur))
        .max()
        .unwrap_or(0);
    s.end = end.max(1);
    s.meters.retain(|t, _| *t < end.max(1));
    s.keys.retain(|t, _| *t < end.max(1));
    s.tempos.retain(|t, _| *t < end.max(1));
    s.end = s.bars().last().map_or(end, |b| b.end);
    let end = s.end;
    for p in &mut s.parts {
        p.marks.retain(|t, _| *t < end);
    }
    number(&mut s);
    crate::file::validate(&s)?;
    Ok((s, rep))
}
/// Give each word to the notes it was sung with: its own track's, or else the closest-fitting line.
/// Everything but what holds from the very beginning, moved in time.
fn later<X>(m: BTreeMap<T, X>, by: T) -> BTreeMap<T, X> {
    let to = |t: T| if t > 0 { (t + by).max(0) } else { 0 };
    m.into_iter().map(|(t, x)| (to(t), x)).collect()
}
fn sing(lines: &mut [Line], words: Vec<(usize, T, String)>) {
    let mut tracks: Vec<usize> = words.iter().map(|w| w.0).collect();
    tracks.dedup();
    for tr in tracks {
        let mine: Vec<(T, String)> = words
            .iter()
            .filter(|w| w.0 == tr)
            .map(|w| (w.1, w.2.clone()))
            .collect();
        let fits = |l: &Line| {
            let hit = mine
                .iter()
                .filter(|w| l.notes.iter().any(|n| (n.on - w.0).abs() < Q / 8))
                .count();
            // As few extra notes as possible.
            hit as i64 * 4 - l.notes.len() as i64
        };
        let best = (0..lines.len())
            .filter(|&i| lines[i].channel != 9)
            .max_by_key(|&i| (lines[i].track == tr, fits(&lines[i])));
        if let Some(i) = best {
            lines[i].words.extend(mine);
        }
    }
}
fn hands(a: &Line, b: &Line) -> bool {
    let keyed = |l: &Line| matches!(l.program, 0..=23 | 46) && l.channel != 9;
    if !keyed(a) || !keyed(b) || a.program != b.program {
        return false;
    }
    let mean = |l: &Line| l.notes.iter().map(|n| n.key as i64).sum::<i64>() / l.notes.len() as i64;
    let said = |l: &Line, w: &[&str]| {
        let n = l.name.to_lowercase();
        w.iter().any(|w| n.contains(w))
    };
    let named = said(a, &["right", "r.h", "rh", "treble", "upper"])
        && said(b, &["left", "l.h", "lh", "bass", "lower"]);
    named || (a.name == b.name && mean(a) > mean(b) && mean(b) < 62)
}
/// Notes for the right hand and the left: whichever hand is closer to where it was.
fn apart(notes: &[Played]) -> Vec<Vec<Played>> {
    let mut out = vec![vec![], vec![]];
    let (mut high, mut low) = (67.0f64, 48.0f64);
    let mut i = 0;
    while i < notes.len() {
        let mut j = i;
        while j < notes.len() && notes[j].on - notes[i].on < Q / 12 {
            j += 1;
        }
        let mut g = notes[i..j].to_vec();
        g.sort_by_key(|n| n.key);
        // Cut where it costs both hands least; a hand spans about an octave.
        let cost = |c: usize| {
            let part = |v: &[Played], home: f64| -> f64 {
                if v.is_empty() {
                    return 0.0;
                }
                let (a, z) = (v[0].key as f64, v[v.len() - 1].key as f64);
                ((a + z) / 2.0 - home).abs() + (z - a - 14.0).max(0.0) * 4.0
            };
            let mid = |v: &[Played]| -> f64 {
                v.iter().map(|n| n.key as f64).sum::<f64>() / v.len().max(1) as f64
            };
            part(&g[..c], low)
                + part(&g[c..], high)
                + if c > 0 {
                    (mid(&g[..c]) - 64.0).max(0.0)
                } else {
                    0.0
                }
                + if c < g.len() {
                    (55.0 - mid(&g[c..])).max(0.0)
                } else {
                    0.0
                }
        };
        let c = (0..=g.len())
            .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
            .unwrap_or(0);
        let follow = |home: &mut f64, v: &[Played], (lo, hi): (f64, f64)| {
            if !v.is_empty() {
                let m = v.iter().map(|n| n.key as f64).sum::<f64>() / v.len() as f64;
                *home = (*home * 0.7 + m * 0.3).clamp(lo, hi);
            }
        };
        follow(&mut low, &g[..c], (36.0, 57.0));
        follow(&mut high, &g[c..], (60.0, 88.0));
        out[1].extend_from_slice(&g[..c]);
        out[0].extend_from_slice(&g[c..]);
        i = j;
    }
    out
}
/// Whether nearly all the notes are white keys.
fn plain(lines: &[Line]) -> bool {
    let (mut all, mut black) = (0, 0);
    for n in lines
        .iter()
        .filter(|l| l.channel != 9)
        .flat_map(|l| &l.notes)
    {
        all += 1;
        black += matches!(n.key % 12, 1 | 3 | 6 | 8 | 10) as usize;
    }
    black * 10 <= all
}
fn likely_key(lines: &[Line]) -> i8 {
    let mut heard = [0i64; 12];
    for n in lines
        .iter()
        .filter(|l| l.channel != 9)
        .flat_map(|l| &l.notes)
    {
        heard[n.key as usize % 12] += (n.off - n.on).min(WHOLE);
    }
    // How well each note suits a major key, or the minor key with the same signature.
    const MAJOR: [f64; 12] = [
        6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
    ];
    const MINOR: [f64; 12] = [
        6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
    ];
    let fit = |k: i8| {
        let tonic = (k as i32 * 7).rem_euclid(12) as usize;
        let like = |shape: &[f64; 12], root: usize| -> f64 {
            let mean = shape.iter().sum::<f64>() / 12.0;
            (0..12)
                .map(|i| (shape[i] - mean) * heard[(root + i) % 12] as f64)
                .sum()
        };
        like(&MAJOR, tonic).max(like(&MINOR, (tonic + 9) % 12))
    };
    (-5..=6)
        .max_by(|a, b| fit(*a).total_cmp(&fit(*b)).then(b.abs().cmp(&a.abs())))
        .unwrap_or(0)
}
/// The usual name of a key pressed, in a key signature.
pub fn spell(key: i8, midi: i32) -> Pitch {
    let pc = midi.rem_euclid(12);
    // Along the circle of fifths: from three flatwards of the key to eight sharpwards.
    let from = key as i32 - 3;
    let f = from + (pc * 7 - from).rem_euclid(12);
    let step = (f * 4).rem_euclid(7) as u8;
    let alter = (f + 1).div_euclid(7) as i8;
    let oct = (midi - NAT[step as usize] - alter as i32).div_euclid(12) - 1;
    Pitch::new(step, alter, oct as i8)
}
fn player(id: u32, l: &Line, two: bool) -> Part {
    if l.channel == 9 {
        let mut p = instruments::make(id, "Drum Set").expect("in the list");
        if !l.name.is_empty() {
            p.name = l.name.clone();
        }
        return p;
    }
    let mean = l.notes.iter().map(|n| n.key as i32).sum::<i32>() / l.notes.len() as i32;
    let named = instruments::ALL.iter().find(|r| {
        let (a, b) = (l.name.to_lowercase(), r.0.to_lowercase());
        !b.starts_with("voice")
            && a.starts_with(b.trim_end_matches(" in bb").trim_end_matches(" in f"))
    });
    let fits = |r: &&instruments::Row| {
        r.3 == l.program && !r.4.contains(&Clef::Percussion) && mean >= r.6 .0 && mean <= r.6 .1
    };
    let row = named
        .filter(|r| !r.4.contains(&Clef::Percussion))
        .or_else(|| instruments::ALL.iter().find(fits));
    let mut p = match row {
        Some(r) => instruments::make(id, r.0).expect("in the list"),
        None => {
            let keyed = matches!(l.program, 0..=7 | 16..=23);
            let base = if keyed { "Piano" } else { "Flute" };
            let mut p = instruments::make(id, base).expect("in the list");
            p.name = GM[l.program as usize & 127].into();
            p.short = String::new();
            p.program = l.program;
            p.range = (0, 127);
            p.family = match l.program {
                0..=7 | 16..=23 => "Keyboard",
                8..=15 => "Percussion",
                24..=31 => "Plucked",
                32..=55 => "Strings",
                56..=63 => "Brass",
                64..=79 => "Woodwind",
                _ => "Other",
            }
            .into();
            if !keyed {
                p.clefs = vec![if l.program / 8 == 4 {
                    // Basses are written an octave above where they sound.
                    p.transpose = Interval {
                        steps: -7,
                        semis: -12,
                    };
                    Clef::Bass
                } else if mean < 57 {
                    Clef::Bass
                } else {
                    Clef::Treble
                }];
            }
            p
        }
    };
    if two && p.clefs.len() < 2 {
        p.clefs = vec![Clef::Treble, Clef::Bass];
    }
    if !l.name.is_empty() && !two && row.is_none_or(|r| !r.0.eq_ignore_ascii_case(&l.name)) {
        p.name = l.name.chars().take(40).collect();
        p.short = String::new();
    }
    p
}
/// Players of the same name get numbers.
fn number(s: &mut Score) {
    let names: Vec<String> = s.parts.iter().map(|p| p.name.clone()).collect();
    for (i, p) in s.parts.iter_mut().enumerate() {
        if names.iter().filter(|n| **n == names[i]).count() > 1 {
            let n = names[..i].iter().filter(|n| **n == names[i]).count() + 1;
            p.name = format!("{} {n}", p.name);
            if !p.short.is_empty() {
                p.short = format!("{} {n}", p.short);
            }
        }
    }
}
/// How one beat is divided: the number of equal steps.
fn steps(on: &[T]) -> T {
    let mut best = (f64::MAX, 1);
    // Finer and odder divisions have to earn their place.
    for (n, price) in [
        (1, 0.0),
        (2, 0.25),
        (4, 0.5),
        (3, 0.6),
        (6, 1.0),
        (8, 1.1),
        (5, 1.8),
    ] {
        let step = Q as f64 / n as f64;
        let miss: f64 = on
            .iter()
            .map(|&t| {
                let x = t as f64 / step;
                ((x - x.round()) * step / Q as f64 * 16.0).abs().powi(2)
            })
            .sum();
        // Two notes landing on one step means the step is too coarse.
        let mut at: Vec<i64> = on
            .iter()
            .map(|&t| (t as f64 / step).round() as i64)
            .collect();
        at.dedup();
        let lost = on.len() - at.len();
        let cost = miss + price + lost as f64 * 3.0;
        if cost < best.0 {
            best = (cost, n);
        }
    }
    best.1
}
/// Notes on one staff as written music, and how many had to move by more than a little.
fn write(s: &Score, p: &Part, notes: &[Played], words: &[(T, String)]) -> (Vec<Voice>, u32) {
    // Keys that go down together, a little apart, are one moment.
    let mut moments: Vec<T> = vec![];
    let mut place = vec![0; notes.len()];
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by_key(|&i| notes[i].on);
    for &i in &order {
        let t = notes[i].on;
        if moments.last().is_none_or(|m| t - m >= Q / 12) {
            moments.push(t);
        }
        place[i] = moments.len() - 1;
    }
    // Each beat is divided in its own way. A note just before a beat belongs to it.
    let mut beats: BTreeMap<T, Vec<T>> = BTreeMap::new();
    for &t in &moments {
        let k = (t + Q / 10).div_euclid(Q);
        beats.entry(k).or_default().push(t - k * Q);
    }
    let grid: BTreeMap<T, T> = beats.iter().map(|(&k, v)| (k, steps(v))).collect();
    let near = |t: T, coarse: bool| -> T {
        let k = (t + if coarse { 0 } else { Q / 10 }).div_euclid(Q);
        let n = grid
            .get(&k)
            .copied()
            .unwrap_or(2)
            .max(if coarse { 2 } else { 1 });
        let step = Q / n;
        k * Q + ((t - k * Q) + step / 2).div_euclid(step) * step
    };
    let mut off = 0;
    let on: Vec<T> = moments
        .iter()
        .map(|&t| {
            let x = near(t, false);
            if (x - t).abs() > Q / 12 {
                off += 1;
            }
            x
        })
        .collect();
    let mut all: BTreeMap<T, Vec<(usize, T)>> = BTreeMap::new();
    for (i, n) in notes.iter().enumerate() {
        let a = on[place[i]];
        all.entry(a)
            .or_default()
            .push((i, near(n.off, true).max(a)));
    }
    let times: Vec<T> = all.keys().copied().collect();
    let mut voices: Vec<Voice> = vec![Voice::default()];
    let mut ends = [0; 4];
    let drums = p.unpitched();
    for (m, (&t, g)) in all.iter().enumerate() {
        let next = times.get(m + 1).copied();
        let bar_end = {
            let meter = s.meter_at(t).bar();
            let from = s.meters.range(..=t).next_back().map_or(0, |x| *x.0);
            let from = if from == 0 { s.pickup } else { from };
            from + ((t - from).div_euclid(meter) + 1) * meter
        };
        // Notes held on while others move are a voice of their own.
        let (mut line, mut hold) = (vec![], vec![]);
        for &(i, z) in g {
            let later = next.is_some_and(|n| z >= n + Q / 2 && z - t >= Q);
            if later && !drums {
                hold.push((i, z));
            } else {
                line.push((i, z));
            }
        }
        if line.is_empty() {
            std::mem::swap(&mut line, &mut hold);
        }
        for (set, alone) in [(line, true), (hold, false)] {
            let Some(z) = set.iter().map(|x| x.1).max() else {
                continue;
            };
            let first = !alone as usize;
            let Some(n) = (first..4).chain(0..first).find(|&n| ends[n] <= t) else {
                continue;
            };
            // Players let go early; what is written lasts until the next note unless the gap is long.
            let limit = if n == 0 {
                next.unwrap_or(bar_end)
            } else {
                bar_end.max(z)
            };
            let real = set
                .iter()
                .map(|x| notes[x.0].off - notes[x.0].on)
                .max()
                .unwrap_or(0);
            let mut z = z.max(t + Q / 8);
            let gap = limit - t;
            if n == 0 {
                if z > limit && next.is_some() {
                    z = limit;
                }
                if z < limit && (real * 2 >= gap || gap <= Q / 2) && gap <= WHOLE {
                    z = limit;
                }
            }
            if drums {
                z = limit.min(t + Q);
            }
            let step = Q / grid.get(&t.div_euclid(Q)).copied().unwrap_or(1);
            let z = z
                .max(t + if step < Q / 4 { step } else { Q / 4 })
                .max(t + 1);
            let z = if n == 0 {
                next.map_or(z, |x| z.min(x))
            } else {
                z
            };
            let key = s.key_at(t);
            let mut e = Event {
                dur: z - t,
                ..Default::default()
            };
            for &(i, _) in &set {
                let k = notes[i].key;
                let note = if drums {
                    let pitch = instruments::drum_place(k);
                    Note {
                        pitch,
                        tie: false,
                        drum: if instruments::drum_at(pitch) == k {
                            0
                        } else {
                            k
                        },
                    }
                } else {
                    Note {
                        pitch: spell(key, k as i32),
                        tie: false,
                        drum: 0,
                    }
                };
                if !e.notes.iter().any(|x| x.pitch == note.pitch) {
                    e.notes.push(note);
                }
            }
            e.notes.sort_by_key(|n| (n.pitch.dia(), n.pitch.alter));
            while voices.len() <= n {
                voices.push(Voice::default());
            }
            ends[n] = z;
            voices[n].events.insert(t, e);
        }
    }
    for v in &mut voices {
        tuplets(v, &grid);
    }
    lyrics(&mut voices[0], words, &moments, &on);
    while voices.len() > 1 && voices.last().is_some_and(|v| v.is_empty()) {
        voices.pop();
    }
    (voices, off)
}
fn tuplets(v: &mut Voice, grid: &BTreeMap<T, T>) {
    let odd = |v: &Voice, k: T, n: T| {
        // Needed only where a note begins or ends off the plain grid.
        v.events
            .range(k * Q - 4 * WHOLE..(k + 1) * Q)
            .flat_map(|(t, e)| [*t, t + e.dur])
            .any(|t| {
                t > k * Q && t < (k + 1) * Q && (t - k * Q) % (Q / if n == 5 { 1 } else { 8 }) != 0
            })
    };
    let mut done = -1;
    for (&k, &n) in grid {
        if !matches!(n, 3 | 5 | 6) || k <= done || !odd(v, k, n) {
            continue;
        }
        // Three over two beats rather than ties across the middle.
        let wide = k % 2 == 0
            && grid.get(&(k + 1)) == Some(&3)
            && n == 3
            && !v.events.contains_key(&((k + 1) * Q))
            && v.events
                .range(k * Q..(k + 2) * Q)
                .all(|(t, e)| (t - k * Q) % (2 * Q / 3) == 0 && t + e.dur <= (k + 2) * Q)
            && v.events.contains_key(&(k * Q + 2 * Q / 3));
        let (actual, normal, dur) = match n {
            5 => (5, 4, Q),
            6 => (6, 4, Q),
            _ if wide => (3, 2, 2 * Q),
            _ => (3, 2, Q),
        };
        if wide {
            done = k + 1;
        }
        v.tuplets.insert(
            k * Q,
            Tuplet {
                actual,
                normal,
                dur,
            },
        );
    }
}
fn lyrics(v: &mut Voice, words: &[(T, String)], moments: &[T], on: &[T]) {
    for (i, (t, w)) in words.iter().enumerate() {
        // Slashes start a line in karaoke files, and a syllable without a space after it goes on.
        let next = words.get(i + 1).map(|x| x.1.as_str()).unwrap_or(" ");
        let clean = w.trim_start_matches(['/', '\\']).trim();
        let hyphen = clean.ends_with('-')
            || !w.ends_with(' ')
                && next.starts_with(|c: char| c.is_alphabetic())
                && words
                    .iter()
                    .any(|x| x.1.ends_with(' ') || x.1.starts_with(' '));
        let clean = clean.trim_end_matches('-').trim();
        if clean.is_empty() {
            continue;
        }
        let at = moments.partition_point(|m| *m < t - Q / 8);
        if let Some(e) = on.get(at).and_then(|t| v.events.get_mut(t)) {
            if (moments[at] - t).abs() <= Q / 4 && e.lyrics.is_empty() {
                e.lyrics.push(Lyric {
                    verse: 1,
                    text: clean.into(),
                    hyphen,
                });
            }
        }
    }
}
fn press(p: &mut Part, pedal: &[(T, bool)], last: T) {
    let round = |t: T| (t + Q / 4) / (Q / 2) * (Q / 2);
    let mut down = None;
    for &(t, on) in pedal.iter().chain([&(last, false)]) {
        if on {
            down = down.or(Some(round(t)));
        } else if let Some(a) = down.take() {
            let end = round(t).max(a + Q / 2);
            // A new pedal cannot begin before the last one ends.
            let clash = p.marks.range(..=a).rev().take(3).any(|(_, m)| {
                m.iter()
                    .any(|m| matches!(m, Mark::Pedal { end } if *end > a))
            });
            if !clash {
                p.marks.entry(a).or_default().push(Mark::Pedal { end });
            }
        }
    }
}
/// Dynamics, from how hard the keys were struck over a few bars at a time.
fn shade(s: &Score, p: &mut Part, notes: &[Played]) {
    let hit = |n: &Played| n.vel;
    let same = notes.iter().all(|n| n.vel == notes[0].vel);
    if same {
        return;
    }
    const NAMES: [(&str, u8); 8] = [
        ("ppp", 26),
        ("pp", 41),
        ("p", 56),
        ("mp", 72),
        ("mf", 88),
        ("f", 104),
        ("ff", 118),
        ("fff", 127),
    ];
    let span = s.meter_at(0).bar() * 2;
    let mut now: Option<usize> = None;
    let mut i = 0;
    while i < notes.len() {
        let k = notes[i].on / span;
        let mut j = i;
        while j < notes.len() && notes[j].on / span == k {
            j += 1;
        }
        let mean = notes[i..j].iter().map(|n| hit(n) as u32).sum::<u32>() / (j - i) as u32;
        let at = NAMES.iter().position(|x| mean as u8 <= x.1).unwrap_or(7);
        // Near a border it stays what it was.
        let edge = now.is_some_and(|w| {
            let (lo, hi) = (if w > 0 { NAMES[w - 1].1 } else { 0 }, NAMES[w].1);
            mean as u8 + 5 > lo && (mean as u8) < hi.saturating_add(5)
        });
        if now != Some(at) && !edge {
            let t = (notes[i].on + Q / 4) / (Q / 2) * (Q / 2);
            p.marks
                .entry(t)
                .or_default()
                .insert(0, Mark::Dynamic(NAMES[at].0.into()));
            now = Some(at);
        }
        i = j;
    }
}
const GM: [&str; 128] = [
    "Piano",
    "Bright Piano",
    "Electric Grand",
    "Honky-tonk Piano",
    "Electric Piano",
    "Electric Piano 2",
    "Harpsichord",
    "Clavinet",
    "Celesta",
    "Glockenspiel",
    "Music Box",
    "Vibraphone",
    "Marimba",
    "Xylophone",
    "Tubular Bells",
    "Dulcimer",
    "Drawbar Organ",
    "Percussive Organ",
    "Rock Organ",
    "Organ",
    "Reed Organ",
    "Accordion",
    "Harmonica",
    "Bandoneon",
    "Guitar",
    "Steel Guitar",
    "Jazz Guitar",
    "Electric Guitar",
    "Muted Guitar",
    "Overdriven Guitar",
    "Distortion Guitar",
    "Guitar Harmonics",
    "Acoustic Bass",
    "Electric Bass",
    "Picked Bass",
    "Fretless Bass",
    "Slap Bass",
    "Slap Bass 2",
    "Synth Bass",
    "Synth Bass 2",
    "Violin",
    "Viola",
    "Cello",
    "Double Bass",
    "Tremolo Strings",
    "Pizzicato Strings",
    "Harp",
    "Timpani",
    "Strings",
    "Slow Strings",
    "Synth Strings",
    "Synth Strings 2",
    "Choir",
    "Voices",
    "Synth Voice",
    "Orchestra Hit",
    "Trumpet",
    "Trombone",
    "Tuba",
    "Muted Trumpet",
    "Horn",
    "Brass",
    "Synth Brass",
    "Synth Brass 2",
    "Soprano Saxophone",
    "Alto Saxophone",
    "Tenor Saxophone",
    "Baritone Saxophone",
    "Oboe",
    "English Horn",
    "Bassoon",
    "Clarinet",
    "Piccolo",
    "Flute",
    "Recorder",
    "Pan Flute",
    "Bottle",
    "Shakuhachi",
    "Whistle",
    "Ocarina",
    "Square Lead",
    "Saw Lead",
    "Calliope Lead",
    "Chiff Lead",
    "Charang Lead",
    "Voice Lead",
    "Fifths Lead",
    "Bass Lead",
    "New Age Pad",
    "Warm Pad",
    "Polysynth Pad",
    "Choir Pad",
    "Bowed Pad",
    "Metallic Pad",
    "Halo Pad",
    "Sweep Pad",
    "Rain",
    "Soundtrack",
    "Crystal",
    "Atmosphere",
    "Brightness",
    "Goblins",
    "Echoes",
    "Sci-fi",
    "Sitar",
    "Banjo",
    "Shamisen",
    "Koto",
    "Kalimba",
    "Bagpipe",
    "Fiddle",
    "Shanai",
    "Tinkle Bell",
    "Agogo",
    "Steel Drums",
    "Woodblock",
    "Taiko",
    "Melodic Tom",
    "Synth Drum",
    "Reverse Cymbal",
    "Fret Noise",
    "Breath Noise",
    "Seashore",
    "Bird",
    "Telephone",
    "Helicopter",
    "Applause",
    "Gunshot",
];
