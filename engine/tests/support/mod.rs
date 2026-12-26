//! Checks shared by the tests and the `corpus` example.
use descant_engine::{engrave, midi, model::*, musicxml};
use std::collections::BTreeMap;

/// A score reduced to what must survive a trip through MusicXML.
fn essence(s: &Score) -> Vec<(String, String)> {
    let mut v = vec![
        ("barlines".into(), format!("{:?}", s.barlines)),
        ("bars".into(), format!("{:?}", s.odd_bars)),
        ("endings".into(), format!("{:?}", s.endings)),
        ("meters".into(), format!("{:?}", s.meters)),
        ("keys".into(), format!("{:?}", s.keys)),
        ("tempos".into(), format!("{:?}", s.tempos)),
    ];
    for p in &s.parts {
        v.push((
            "clefs".into(),
            format!("{:?} {:?}", p.clefs, p.clef_changes),
        ));
        let marks: std::collections::BTreeSet<String> = p
            .marks
            .iter()
            .flat_map(|(t, m)| m.iter().map(move |m| format!("{t} {m:?}")))
            .collect();
        v.extend(marks.into_iter().map(|m| ("marks".into(), m)));
        for (l, x) in &p.voices {
            let mut x = x.clone();
            musicxml::join_ties(&mut x);
            for (t, e) in &mut x.events {
                e.arts.sort_by_key(|a| *a as u8);
                v.push((format!("event {l:?} at {t}"), format!("{e:?}")));
            }
        }
    }
    v
}
/// Every sounding note as (part, start, length, pitch), with ties joined.
fn sounding(s: &Score) -> Vec<(usize, T, T, i32)> {
    let mut v = vec![];
    for (i, p) in s.parts.iter().enumerate() {
        for voice in p.voices.values() {
            for (t, e) in &voice.events {
                v.extend(e.notes.iter().map(|n| (i, *t, e.dur, n.pitch.midi())));
            }
        }
    }
    v.sort();
    v
}
pub enum Outcome {
    Fine(BTreeMap<String, u32>, Vec<String>),
    Refused(String),
    Broken(String),
}
/// Import, lay out, play and send one file through a round trip.
pub fn try_file(b: &[u8]) -> Outcome {
    let (s, r) = match musicxml::import(b) {
        Ok(x) => x,
        Err(e) => return Outcome::Refused(e),
    };
    let mut hits = vec![];
    for ribbon in [false, true] {
        let l = engrave::layout(
            &s,
            &engrave::Options {
                ribbon,
                ..Default::default()
            },
        );
        for i in 0..l.pages.len() {
            if !ribbon {
                hits.extend(engrave::collisions(&l.pages[i]).iter().map(|c| {
                    let mut k =
                        [c.0, c.1].map(|g| g.trim_end_matches(|x: char| x.is_ascii_digit()));
                    k.sort();
                    format!("{} on {}", k[0], k[1])
                }));
            }
            let v = engrave::svg(&l, i);
            if v.contains("NaN") || v.contains("inf\"") {
                return Outcome::Broken("a broken number in the layout".into());
            }
        }
    }
    midi::export(&s);
    match musicxml::import(musicxml::export(&s).as_bytes()) {
        Err(e) => Outcome::Broken(format!("cannot read back our own export: {e}")),
        Ok((q, _)) => {
            let (a, b) = (sounding(&s), sounding(&q));
            if a != b {
                let n = a.iter().zip(&b).position(|(x, y)| x != y);
                Outcome::Broken(format!(
                    "round trip changed the notes: {} became {}, first at {:?}",
                    a.len(),
                    b.len(),
                    n.map(|n| (a[n], b[n]))
                ))
            } else {
                let (a, b) = (essence(&s), essence(&q));
                match a.iter().zip(&b).find(|(x, y)| x != y) {
                    Some((x, y)) => Outcome::Broken(format!(
                        "round trip changed {}: {} became {}",
                        x.0, x.1, y.1
                    )),
                    None => Outcome::Fine(r.skipped, hits),
                }
            }
        }
    }
}
