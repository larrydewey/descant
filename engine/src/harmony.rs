//! Chord symbols: reading, writing, moving, and suggesting them from a melody.
use crate::model::*;

/// Root, quality text, optional bass.
pub fn parse(s: &str) -> Option<(Pitch, String, Option<Pitch>)> {
    let read = |s: &str| -> Option<(Pitch, usize)> {
        let mut c = s.chars();
        let step = "CDEFGAB".find(c.next()?)? as u8;
        let (mut alter, mut n) = (0, 1);
        for ch in c {
            match ch {
                '#' | '♯' => {
                    alter += 1;
                    n += ch.len_utf8()
                }
                'b' | '♭' => {
                    alter -= 1;
                    n += ch.len_utf8()
                }
                _ => break,
            }
        }
        Some((Pitch::new(step, alter, 4), n))
    };
    let (root, n) = read(s)?;
    let rest = &s[n..];
    // "6/9" has a slash that is not a bass note.
    if let Some(i) = rest.rfind('/') {
        if let Some((b, m)) = read(&rest[i + 1..]) {
            if i + 1 + m == rest.len() {
                return Some((root, rest[..i].into(), Some(b)));
            }
        }
    }
    Some((root, rest.into(), None))
}
fn letter(p: Pitch) -> String {
    let n = p.name();
    n.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-')
        .into()
}
pub fn transpose(s: &str, by: Interval) -> String {
    match parse(s) {
        Some((r, q, b)) => format!(
            "{}{}{}",
            letter(r.transpose(by)),
            q,
            b.map_or(String::new(), |b| format!("/{}", letter(b.transpose(by))))
        ),
        None => s.into(),
    }
}
/// MusicXML name for a quality, and the pitch classes above the root.
pub fn kind(q: &str) -> (&'static str, &'static [i32]) {
    match q {
        "" | "maj" | "M" => ("major", &[0, 4, 7]),
        "m" | "min" | "-" => ("minor", &[0, 3, 7]),
        "7" => ("dominant", &[0, 4, 7, 10]),
        "maj7" | "M7" => ("major-seventh", &[0, 4, 7, 11]),
        "m7" | "min7" | "-7" => ("minor-seventh", &[0, 3, 7, 10]),
        "dim" | "°" => ("diminished", &[0, 3, 6]),
        "dim7" | "°7" => ("diminished-seventh", &[0, 3, 6, 9]),
        "m7b5" | "ø" => ("half-diminished", &[0, 3, 6, 10]),
        "aug" | "+" => ("augmented", &[0, 4, 8]),
        "sus4" | "sus" => ("suspended-fourth", &[0, 5, 7]),
        "sus2" => ("suspended-second", &[0, 2, 7]),
        "6" => ("major-sixth", &[0, 4, 7, 9]),
        "m6" => ("minor-sixth", &[0, 3, 7, 9]),
        "9" => ("dominant-ninth", &[0, 4, 7, 10, 2]),
        "maj9" => ("major-ninth", &[0, 4, 7, 11, 2]),
        "m9" => ("minor-ninth", &[0, 3, 7, 10, 2]),
        "11" => ("dominant-11th", &[0, 7, 10, 2, 5]),
        "13" => ("dominant-13th", &[0, 4, 7, 10, 9]),
        "5" => ("power", &[0, 7]),
        _ => ("other", &[0, 4, 7]),
    }
}
/// One chord per bar that fits the melody best, in the key. Suggestions only; nothing is changed.
pub fn suggest(score: &Score, part: u32, lane: Lane) -> Vec<(T, String)> {
    let tune = score.part(part).filter(|p| !p.unpitched());
    let Some(v) = tune.and_then(|p| p.voices.get(&lane)) else {
        return vec![];
    };
    let mut out = vec![];
    let mut prev = 0usize;
    let bars = score.bars();
    for (n, b) in bars.iter().enumerate() {
        let k = b.key as i32;
        // Tonic of the major key on the line of fifths.
        let tonic = Pitch::new([0u8, 4, 1, 5, 2, 6, 3][k.rem_euclid(7) as usize], 0, 4);
        let tonic = Pitch {
            alter: crate::notate::key_alter(b.key, tonic.step),
            ..tonic
        };
        // I ii iii IV V vi
        let deg: [(i32, i32, &str, f64); 6] = [
            (0, 0, "", 1.12),
            (1, 2, "m", 1.0),
            (2, 4, "m", 0.9),
            (3, 5, "", 1.06),
            (4, 7, "", 1.08),
            (5, 9, "m", 1.02),
        ];
        // Common moves from the previous chord.
        const NEXT: [[f64; 6]; 6] = [
            [1., 1., 1., 1.05, 1.05, 1.05],
            [0.9, 0.95, 0.95, 1., 1.12, 0.95],
            [0.95, 0.95, 0.9, 1.05, 0.95, 1.08],
            [1.05, 1., 0.9, 0.98, 1.1, 0.95],
            [1.15, 0.9, 0.9, 0.95, 1., 1.05],
            [0.95, 1.05, 0.95, 1.08, 1.05, 0.95],
        ];
        let mut best = (0.0, 0usize);
        for (i, (steps, semis, q, w)) in deg.iter().enumerate() {
            let root = tonic
                .transpose(Interval {
                    steps: *steps,
                    semis: *semis,
                })
                .midi()
                .rem_euclid(12);
            let mut s = 0.0;
            for (&t, e) in v.events.range(b.start..b.end) {
                let weight = e.dur.min(b.end - t) as f64 * if t == b.start { 1.6 } else { 1.0 };
                for nt in &e.notes {
                    if kind(q).1.contains(&(nt.pitch.midi() - root).rem_euclid(12)) {
                        s += weight;
                    }
                }
            }
            s *= w * if n > 0 { NEXT[prev][i] } else { 1.0 };
            if i == 0 && n + 1 == bars.len() {
                s *= 1.25;
            }
            if s > best.0 {
                best = (s, i);
            }
        }
        if best.0 > 0.0 {
            let d = deg[best.1];
            out.push((
                b.start,
                format!(
                    "{}{}",
                    letter(tonic.transpose(Interval {
                        steps: d.0,
                        semis: d.1
                    })),
                    d.2
                ),
            ));
            prev = best.1;
        }
    }
    out
}
