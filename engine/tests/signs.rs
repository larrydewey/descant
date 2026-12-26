//! Jumps, percussion, paired tremolos, words with dashes, slurs on grace notes and meters of one's own.
use descant_engine::{engrave, instruments, midi, model::*, musicxml, notate, signs};
use std::collections::BTreeMap;

fn bar(n: T) -> T {
    n * WHOLE
}
fn eight_bars() -> Score {
    let mut p = instruments::make(1, "Violin I").unwrap();
    let mut v = Voice::default();
    for i in 0..32 {
        v.events
            .insert(i * Q, Event::new(Q, &[Pitch::new((i % 7) as u8, 0, 5)]));
    }
    p.voices.insert((0, 0), v);
    Score {
        end: bar(8),
        parts: vec![p],
        ..Default::default()
    }
}
fn order(s: &Score) -> Vec<(T, T)> {
    // Joined up, and in bars from 1.
    let mut v: Vec<(T, T)> = vec![];
    for (a, b) in midi::play_order(s) {
        match v.last_mut() {
            Some(x) if x.1 == a => x.1 = b,
            _ => v.push((a, b)),
        }
    }
    v.iter().map(|(a, b)| (a / WHOLE + 1, b / WHOLE)).collect()
}
#[test]
fn jumps_are_followed() {
    let with = |v: &[(T, Sign)]| {
        let mut s = eight_bars();
        for &(t, k) in v {
            s.signs.entry(bar(t)).or_default().push(k);
        }
        order(&s)
    };
    use Sign::*;
    assert_eq!(
        with(&[(8, DaCapo(Until::Fine)), (4, Fine)]),
        [(1, 8), (1, 4)]
    );
    assert_eq!(
        with(&[(2, Segno), (8, DalSegno(Until::Fine)), (4, Fine)]),
        [(1, 8), (3, 4)]
    );
    assert_eq!(
        with(&[
            (1, Segno),
            (3, ToCoda),
            (6, DalSegno(Until::Coda)),
            (6, Coda)
        ]),
        [(1, 6), (2, 3), (7, 8)]
    );
    // The same sign in both places.
    assert_eq!(
        with(&[(3, Coda), (6, DaCapo(Until::Coda)), (6, Coda)]),
        [(1, 6), (1, 3), (7, 8)]
    );
    // Nowhere to go back to, and nothing to stop at.
    assert_eq!(with(&[(8, DalSegno(Until::Fine))]), [(1, 8)]);
    assert_eq!(with(&[(8, DaCapo(Until::End))]), [(1, 8), (1, 8)]);
}
#[test]
fn repeats_are_not_made_again_after_a_jump() {
    let mut s = eight_bars();
    s.barlines.insert(bar(4), Barline::RepeatEnd);
    let ending = |end, n| Ending {
        end: bar(end),
        numbers: vec![n],
        open: false,
    };
    s.endings.insert(bar(3), ending(4, 1));
    s.endings.insert(bar(4), ending(5, 2));
    s.signs.insert(bar(8), vec![Sign::DaCapo(Until::Fine)]);
    s.signs.insert(bar(5), vec![Sign::Fine]);
    assert_eq!(order(&s), [(1, 4), (1, 3), (5, 8), (1, 3), (5, 5)]);
}
#[test]
fn jumps_are_read_from_words() {
    use Sign::*;
    for (w, k) in [
        ("D.C. al Fine", DaCapo(Until::Fine)),
        ("Da Capo al Coda", DaCapo(Until::Coda)),
        ("d.s. al coda", DalSegno(Until::Coda)),
        ("Dal Segno", DalSegno(Until::End)),
        ("Fine", Fine),
        ("To Coda", ToCoda),
    ] {
        assert_eq!(Sign::read(w), Some(k), "{w}");
    }
    for w in ["finely", "dolce", "", "decresc.", "D"] {
        assert_eq!(Sign::read(w), None, "{w}");
    }
    for k in signs::ALL {
        assert_eq!(Sign::read(k.words()), Some(k));
    }
}

/// A bit of everything new.
fn all_of_it() -> Score {
    let mut s = eight_bars();
    s.title = "Everything new".into();
    s.signs = BTreeMap::from([
        (bar(1), vec![Sign::Segno]),
        (bar(3), vec![Sign::ToCoda]),
        (bar(6), vec![Sign::DalSegno(Until::Coda), Sign::Coda]),
    ]);
    let p = &mut s.parts[0];
    p.marks.insert(
        bar(1),
        vec![
            Mark::Dynamic("p".into()),
            Mark::Hairpin {
                grow: true,
                end: bar(3),
                words: true,
            },
        ],
    );
    p.marks.insert(bar(3), vec![Mark::Dynamic("f".into())]);
    let v = p.voices.get_mut(&(0, 0)).unwrap();
    // Half notes, then eighths, then whole notes, going back and forth.
    for t in (0..4).map(|i| bar(2) + i * Q) {
        v.events.remove(&t);
    }
    let two = |v: &mut Voice, t: T, d: T, n: u8| {
        let mut a = Event::new(d, &[Pitch::new(0, 0, 5)]);
        a.pair = n;
        v.events.insert(t, a);
        v.events
            .insert(t + d, Event::new(d, &[Pitch::new(4, 0, 5)]));
    };
    two(v, bar(2), Q, 3);
    two(v, bar(2) + 2 * Q, Q / 2, 1);
    two(v, bar(2) + 3 * Q, Q / 4, 2);
    two(v, bar(2) + 3 * Q + Q / 2, Q / 4, 2);
    for i in 0..4 {
        v.events.remove(&(bar(4) + i * Q));
    }
    two(v, bar(4), 2 * Q, 3);
    let g = |step, slur, slur_end, slur_on| Grace {
        notes: vec![Pitch::new(step, 0, 5)],
        value: 16,
        slash: false,
        slur,
        slur_end,
        slur_on,
    };
    // Among themselves, from before, and on past the main note.
    v.events.get_mut(&bar(3)).unwrap().grace =
        vec![g(1, true, false, false), g(2, false, true, false)];
    v.events.get_mut(&(bar(3) + Q)).unwrap().slur_start = 1;
    v.events.get_mut(&(bar(3) + 2 * Q)).unwrap().grace =
        vec![g(3, false, true, false), g(4, true, false, false)];
    let e = v.events.get_mut(&bar(5)).unwrap();
    e.grace = vec![g(5, false, false, true)];
    e.slur_start = 1;
    v.events.get_mut(&(bar(5) + 2 * Q)).unwrap().slur_stop = 1;

    let mut d = instruments::make(2, "Drum Set").unwrap();
    let mut v = Voice::default();
    for i in 0..64 {
        let mut e = Event::new(Q / 2, &[Pitch::new(4, 0, 5)]);
        if i % 4 == 0 {
            e = Event::new(Q / 2, &[Pitch::new(4, 0, 5), Pitch::new(3, 0, 4)]);
        }
        if i % 4 == 2 {
            e.notes[0].drum = 46;
        }
        v.events.insert(i * Q / 2, e);
    }
    d.voices.insert((0, 0), v);
    s.parts.push(d);

    // 12/8 against everyone else's 4/4, for four bars.
    let mut c = instruments::make(3, "Cello").unwrap();
    c.meters.insert(bar(2), Meter { num: 12, den: 8 });
    c.meters.insert(bar(6), Meter { num: 4, den: 4 });
    let mut v = Voice::default();
    for i in 24..72 {
        v.events.insert(
            i * Q / 3,
            Event::new(Q / 3, &[Pitch::new((i % 3) as u8, 0, 3)]),
        );
    }
    c.voices.insert((0, 0), v);
    s.parts.push(c);
    s
}
#[test]
fn everything_new_survives_musicxml() {
    let s = all_of_it();
    let (t, report) = musicxml::import(musicxml::export(&s).as_bytes()).unwrap();
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert_eq!(t.signs, s.signs);
    for (a, b) in s.parts.iter().zip(&t.parts) {
        assert_eq!(a.marks, b.marks, "{}", a.name);
        assert_eq!(a.meters, b.meters, "{}", a.name);
        assert_eq!(a.clefs, b.clefs);
        for (t, e) in &a.voices[&(0, 0)].events {
            assert_eq!(
                Some(e),
                b.voices[&(0, 0)].events.get(t),
                "{} at {t}",
                a.name
            );
        }
    }
    let o = engrave::Options::default();
    let l = engrave::layout(&s, &o);
    if let Ok(to) = std::env::var("DESCANT_DRAW") {
        std::fs::write(to, engrave::svg(&l, 0)).unwrap();
    }
}
#[test]
fn a_meter_of_ones_own_writes_plain_eighths() {
    let s = all_of_it();
    let c = &s.parts[2];
    let own = c.bars(&s.bars());
    let v = notate::voice(&own, &c.voices[&(0, 0)], true);
    assert_eq!(v[2].len(), 12);
    assert!(v[2].iter().all(|i| i.base == 8 && i.tuplet.is_none()));
    assert_eq!(own[6].meter, Meter { num: 4, den: 4 });
}
#[test]
fn both_notes_of_a_tremolo_take_turns() {
    let mut s = all_of_it();
    s.signs.clear();
    let keys: Vec<u8> = midi::play(&s)[0]
        .events
        .iter()
        .filter(|e| e.2[0] & 0xF0 == 0x90 && (bar(2)..bar(2) + 2 * Q).contains(&e.0))
        .map(|e| e.2[1])
        .collect();
    assert_eq!(keys.len(), 16);
    assert!(keys.chunks(2).all(|k| k == [72, 79]));
}
#[test]
fn ways_of_playing_choose_their_sounds() {
    let mut s = eight_bars();
    let p = &mut s.parts[0];
    p.marks.insert(bar(1), vec![Mark::Text("pizz.".into())]);
    p.marks.insert(bar(2), vec![Mark::Text("arco".into())]);
    p.marks.insert(bar(4), vec![Mark::Text("con sord.".into())]);
    p.marks
        .insert(bar(5), vec![Mark::Text("senza sord.".into())]);
    let v = p.voices.get_mut(&(0, 0)).unwrap();
    v.events.get_mut(&bar(3)).unwrap().arts = vec![Art::Staccato];
    v.events.get_mut(&bar(6)).unwrap().tremolo = 3;
    let t = &midi::play(&s)[0];
    let way = |at: T| {
        let on = |e: &&(T, u8, [u8; 3])| e.0 == at && e.2[0] & 0xF0 == 0x90;
        (t.events.iter().find(on).unwrap().2[0] & 15) % 4
    };
    assert_eq!(way(0), midi::HELD);
    assert_eq!(way(bar(1) + Q), midi::PLUCK);
    assert_eq!(way(bar(2)), midi::HELD);
    assert_eq!(way(bar(3)), midi::SHORT);
    assert_eq!(way(bar(6)), midi::ROLL);
    // Trumpets and horns have recordings with a mute; violins do not, and play on as they are.
    let muted = |s: &Score| {
        let is = |e: &(T, u8, [u8; 3])| e.0 == bar(4) && e.2[0] == 0x90 | midi::MUTED;
        midi::play(s)[0].events.iter().any(is)
    };
    assert!(!muted(&s));
    s.parts[0].program = 56;
    assert!(muted(&s));
}
#[test]
fn a_held_note_swells_through_a_hairpin() {
    let mut s = eight_bars();
    let p = &mut s.parts[0];
    let v = p.voices.get_mut(&(0, 0)).unwrap();
    v.events.clear();
    v.events
        .insert(0, Event::new(bar(2), &[Pitch::new(0, 0, 5)]));
    v.events
        .insert(bar(2), Event::new(Q, &[Pitch::new(0, 0, 5)]));
    let pin = Mark::Hairpin {
        grow: true,
        end: bar(2),
        words: false,
    };
    p.marks.insert(0, vec![Mark::Dynamic("p".into()), pin]);
    p.marks.insert(bar(2), vec![Mark::Dynamic("mf".into())]);
    let swell: Vec<u8> = midi::play(&s)[0]
        .events
        .iter()
        .filter(|e| e.2[1] == 11 && e.2[0] & 0xF0 == 0xB0)
        .map(|e| e.2[2])
        .collect();
    assert!(swell.len() > 5);
    let n = swell.len() - 1;
    assert!(swell[..n].windows(2).all(|w| w[0] < w[1]), "{swell:?}");
    assert_eq!(swell[n], midi::EVEN, "back to even for the next note");
}
