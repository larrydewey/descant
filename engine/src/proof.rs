//! Proofreading: things a player or conductor would stop a rehearsal for.
use crate::model::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub part: String,
    pub bar: u32,
    pub t: T,
    pub kind: Kind,
    pub message: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Range,
    Parallel,
    Crossing,
    Lyrics,
    Tie,
    Spacing,
}

pub fn check(s: &Score) -> Vec<Issue> {
    let bars = s.bars();
    let num = |t: T| bars[bars.partition_point(|b| b.start <= t).saturating_sub(1)].number;
    let mut out = vec![];
    for p in &s.parts {
        let mut add = |t: T, kind, message: String| {
            out.push(Issue {
                part: p.name.clone(),
                bar: num(t),
                t,
                kind,
                message,
            })
        };
        for (lane, v) in &p.voices {
            let mut open_word: Option<T> = None;
            for (&t, e) in &v.events {
                for n in &e.notes {
                    let m = n.pitch.midi();
                    // A place on a drum staff is not a pitch, so there is no range to leave.
                    let pitched = !p.unpitched();
                    if pitched && m < p.range.0 {
                        add(
                            t,
                            Kind::Range,
                            format!("{} is below the usual range", n.pitch.name()),
                        );
                    }
                    if pitched && m > p.range.1 {
                        add(
                            t,
                            Kind::Range,
                            format!("{} is above the usual range", n.pitch.name()),
                        );
                    }
                    if n.tie
                        && !v
                            .events
                            .get(&(t + e.dur))
                            .is_some_and(|x| x.notes.iter().any(|y| y.pitch == n.pitch))
                    {
                        add(
                            t,
                            Kind::Tie,
                            format!("the tie on {} goes nowhere", n.pitch.name()),
                        );
                    }
                }
                if let Some(l) = e.lyrics.iter().find(|l| l.verse == 1) {
                    open_word = l.hyphen.then_some(t);
                }
            }
            if let Some(t) = open_word {
                add(
                    t,
                    Kind::Lyrics,
                    "a word ends with a hyphen but never finishes".into(),
                );
            }
            if p.family == "Keyboard" {
                for (&t, e) in &v.events {
                    if e.notes.len() > 1 {
                        let span = e.notes.last().unwrap().pitch.midi() - e.notes[0].pitch.midi();
                        if span > 16 {
                            add(
                                t,
                                Kind::Spacing,
                                format!(
                                    "staff {} needs a hand span wider than a tenth",
                                    lane.0 + 1
                                ),
                            );
                        }
                    }
                }
            }
        }
    }
    // Part-writing, for four-part vocal music only; in a band score doubling is normal.
    let voices: Vec<(String, &Voice)> = s
        .parts
        .iter()
        .filter(|p| p.family == "Voice")
        .flat_map(|p| {
            let solo = p.voices.len() == 1;
            p.voices.iter().map(move |(l, v)| {
                (
                    if solo {
                        p.name.clone()
                    } else {
                        ["Soprano", "Alto", "Tenor", "Bass"]
                            .get((l.0 * 2 + l.1) as usize)
                            .copied()
                            .unwrap_or("Voice")
                            .to_string()
                    },
                    v,
                )
            })
        })
        .collect();
    if voices.len() == 4 {
        let at = |v: &Voice, t: T| {
            v.events
                .range(..=t)
                .next_back()
                .filter(|(s, e)| *s + e.dur > t)
                .and_then(|(_, e)| e.notes.last())
                .map(|n| n.pitch)
        };
        let mut times: Vec<T> = voices
            .iter()
            .flat_map(|v| v.1.events.keys().copied())
            .collect();
        times.sort_unstable();
        times.dedup();
        for i in 0..4 {
            for j in i + 1..4 {
                for w in times.windows(2) {
                    if let (Some(a), Some(b), Some(c), Some(d)) = (
                        at(voices[i].1, w[0]),
                        at(voices[j].1, w[0]),
                        at(voices[i].1, w[1]),
                        at(voices[j].1, w[1]),
                    ) {
                        let (g, h) = (a.midi() - b.midi(), c.midi() - d.midi());
                        let up = (c.midi() - a.midi()).signum();
                        if up != 0
                            && up == (d.midi() - b.midi()).signum()
                            && g >= 0
                            && h >= 0
                            && g % 12 == h % 12
                            && (g % 12 == 0 || g % 12 == 7)
                        {
                            out.push(Issue {
                                part: format!("{} and {}", voices[i].0, voices[j].0),
                                bar: num(w[1]),
                                t: w[1],
                                kind: Kind::Parallel,
                                message: format!(
                                    "parallel {}",
                                    if g % 12 == 0 { "octaves" } else { "fifths" }
                                ),
                            });
                        }
                        if j == i + 1 && h < 0 && g >= 0 {
                            out.push(Issue {
                                part: format!("{} and {}", voices[i].0, voices[j].0),
                                bar: num(w[1]),
                                t: w[1],
                                kind: Kind::Crossing,
                                message: "the voices cross".into(),
                            });
                        }
                    }
                }
            }
        }
    }
    out.sort_by_key(|i| i.t);
    out
}
