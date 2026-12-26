use descant_engine::{
    edit::*, engrave, entry, file, harmony, instruments, midi, model::*, musicxml, notate, proof,
};
use proptest::prelude::*;

fn c5() -> Pitch {
    Pitch::new(0, 0, 5)
}
fn one(notes: &str) -> Editor {
    let mut e = Editor::new(Score {
        parts: vec![
            instruments::make(1, "Voice").unwrap(),
            instruments::make(2, "Piano").unwrap(),
        ],
        ..Default::default()
    });
    let (v, len) = entry::parse_timed(notes, 0, c5()).unwrap();
    e.write_over(1, (0, 0), 0, len, v).unwrap();
    e
}
#[test]
fn typed_rests_clear_what_was_there() {
    let mut e = one("c4 d4 e4 f4");
    let (v, len) = entry::parse_timed("g4 r2", 0, c5()).unwrap();
    e.write_over(1, (0, 0), 0, len, v).unwrap();
    assert_eq!(
        e.score().parts[0].voices[&(0, 0)]
            .events
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [0, 3 * Q]
    );
}
fn written(s: &Score) -> Vec<Vec<(u16, u8, bool, bool)>> {
    notate::voice(&s.bars(), &s.parts[0].voices[&(0, 0)], true)
        .into_iter()
        .map(|b| {
            b.into_iter()
                .map(|i| (i.base, i.dots, i.event.is_some(), i.cont))
                .collect()
        })
        .collect()
}

#[test]
fn long_notes_tie_over_the_barline() {
    let e = one("r2. c2");
    assert_eq!(
        written(e.score()),
        vec![
            vec![
                (2, 0, false, false),
                (4, 0, false, false),
                (4, 0, true, true)
            ],
            vec![
                (4, 0, true, false),
                (4, 0, false, false),
                (2, 0, false, false)
            ]
        ]
    );
}
#[test]
fn changing_the_meter_rebars_the_same_music() {
    let mut e = one("c4 d4 e4 f4 g4 a4");
    e.commit(
        "Meter",
        vec![Edit::Meter(0, Some(Meter { num: 3, den: 4 }))],
    )
    .unwrap();
    e.commit("End", vec![Edit::End(6 * Q)]).unwrap();
    let w = written(e.score());
    assert_eq!(w.len(), 2);
    assert!(w.iter().all(|b| b.len() == 3));
}
#[test]
fn syncopation_is_written_the_usual_way() {
    assert_eq!(written(one("c8 d4 e8 f2").score())[0].len(), 4);
    // But the middle of the bar stays visible.
    assert_eq!(
        written(one("c4. d4. e4").score())[0],
        vec![
            (4, 1, true, false),
            (8, 0, true, true),
            (4, 0, true, false),
            (4, 0, true, false)
        ]
    );
}
#[test]
fn compound_meter_groups_in_threes() {
    let mut e = one("c4. r4.");
    e.commit(
        "Meter",
        vec![
            Edit::Meter(0, Some(Meter { num: 6, den: 8 })),
            Edit::End(3 * Q),
        ],
    )
    .unwrap();
    assert_eq!(
        written(e.score())[0],
        vec![(4, 1, true, false), (4, 1, false, false)]
    );
}
#[test]
fn triplets_are_exact() {
    let e = one("3(c8 d8 e8) f4 g2");
    let v = &e.score().parts[0].voices[&(0, 0)];
    assert_eq!(
        v.events.keys().copied().collect::<Vec<_>>(),
        vec![0, Q / 3, 2 * Q / 3, Q, 2 * Q]
    );
    assert_eq!(written(e.score())[0].iter().filter(|i| i.0 == 8).count(), 3);
}
#[test]
fn takes_keep_every_version() {
    let mut e = one("c4 d4 e4 f4");
    let a = e.score().parts.clone();
    let id = e.new_take(vec![1], 0, WHOLE).unwrap();
    e.write(1, (0, 0), 0, entry::parse("g1", 0, c5()).unwrap())
        .unwrap();
    let b = e.score().parts.clone();
    e.choose_take(id, 0).unwrap();
    assert_eq!(e.score().parts, a);
    e.choose_take(id, 1).unwrap();
    assert_eq!(
        e.score().parts,
        b,
        "changes made to a take survive switching away"
    );
    while e.undo() {}
    assert!(e.score().takes.is_empty());
}
#[test]
fn a_take_shortens_a_note_that_reaches_into_it() {
    let mut e = one("c1 d1");
    e.write(1, (0, 0), 2 * Q, entry::parse("g2", 0, c5()).unwrap())
        .unwrap();
    let v = &e.score().parts[0].voices[&(0, 0)];
    assert_eq!(v.events[&0].dur, 2 * Q);
    file::validate(e.score()).unwrap();
}
#[test]
fn failed_edits_change_nothing() {
    let mut e = one("c1");
    let before = e.score().clone();
    assert!(e
        .commit("x", vec![Edit::End(WHOLE * 9), Edit::DropPart(77)])
        .is_err());
    assert_eq!(e.score(), &before);
}
#[test]
fn transposing_moves_key_and_chords() {
    let mut e = one("c4 e4 g4 b4");
    e.commit("c", vec![Edit::Chord(0, Some("Cmaj7/E".into()))])
        .unwrap();
    e.transpose(&[1], 0, WHOLE, Interval { steps: 1, semis: 2 }, true)
        .unwrap();
    let n: Vec<String> = e.score().parts[0].voices[&(0, 0)]
        .events
        .values()
        .map(|e| e.notes[0].pitch.name())
        .collect();
    assert_eq!(
        n,
        ["D5", "F#5", "A5", "C#5"]
            .map(String::from)
            .to_vec()
            .iter()
            .enumerate()
            .map(|(i, s)| if i == 3 { "C#6".to_string() } else { s.clone() })
            .collect::<Vec<_>>()
    );
    assert_eq!(e.score().keys[&0], 2);
    assert_eq!(e.score().chords[&0], "Dmaj7/F#");
}
#[test]
fn clarinet_reads_a_tone_higher() {
    let mut s = Score {
        parts: vec![instruments::make(1, "Clarinet in Bb").unwrap()],
        ..Default::default()
    };
    s.end = WHOLE;
    s.parts[0]
        .voices
        .entry((0, 0))
        .or_default()
        .events
        .insert(0, Event::new(WHOLE, &[Pitch::new(6, -1, 4)]));
    let x = musicxml::export(&s);
    assert!(x.contains("<step>C</step><octave>5</octave>") && x.contains("<fifths>2</fifths>"));
    let (b, _) = musicxml::import(x.as_bytes()).unwrap();
    assert_eq!(b.parts[0].voices, s.parts[0].voices);
}
#[test]
fn accidentals_last_one_bar() {
    let e = one("f#4 f#4 f4 f4 f4 f4 f4 f4");
    let x = musicxml::export(e.score());
    assert_eq!(x.matches("<accidental>sharp").count(), 1);
    assert_eq!(x.matches("<accidental>natural").count(), 1);
}
#[test]
fn entry_explains_mistakes() {
    assert_eq!(entry::parse("c4 h4", 0, c5()).unwrap_err().at, 3);
    for bad in [
        "3(c8 d8", "c5", "+c4", "c4 +", "4(c8)", "c4 \"la", "3(c8 d8)", "~", ")",
    ] {
        assert!(entry::parse(bad, 0, c5()).is_err(), "{bad}");
    }
}
#[test]
fn proofreading_finds_parallel_fifths() {
    let mut e = Editor::new(Score {
        parts: vec![instruments::make(1, "Choir").unwrap()],
        ..Default::default()
    });
    for (l, n, p) in [
        ((0, 0), "g4 a4 g2", 4),
        ((0, 1), "d4 d4 e2", 4),
        ((1, 0), "g4 a4 g2", 3),
        ((1, 1), "c4 d4 c2", 3),
    ] {
        e.write(1, l, 0, entry::parse(n, 0, Pitch::new(3, 0, p)).unwrap())
            .unwrap();
    }
    let v = proof::check(e.score());
    assert!(v
        .iter()
        .any(|i| i.message == "parallel fifths" && i.part == "Tenor and Bass"));
}
#[test]
fn suggested_chords_fit() {
    let e = one("c4 e4 g4 e4 f4 a4 c4 a4 g4 b4 d4 b4 c1");
    let c: Vec<String> = harmony::suggest(e.score(), 1, (0, 0))
        .into_iter()
        .map(|x| x.1)
        .collect();
    assert_eq!(c, ["C", "F", "G", "C"]);
}
#[test]
fn repeats_play_twice() {
    let mut e = one("c1 d1");
    e.commit("r", vec![Edit::Barline(WHOLE, Some(Barline::RepeatEnd))])
        .unwrap();
    assert_eq!(
        midi::play_order(e.score()),
        vec![(0, WHOLE), (0, WHOLE), (WHOLE, 2 * WHOLE)]
    );
}
#[test]
fn damaged_files_are_refused_not_crashed_on() {
    let b = file::to_bytes(one("c4 d4").score()).unwrap();
    for n in 0..b.len() {
        let _ = file::from_bytes(&b[..n]);
        let mut x = b.clone();
        x[n] ^= 0x55;
        let _ = file::from_bytes(&x);
    }
    assert!(musicxml::import(b"<score-partwise><part/>").is_err());
    assert!(musicxml::import(b"").is_err());
}
#[test]
fn saving_keeps_the_last_good_copy() {
    let d = std::env::temp_dir().join(format!("descant-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join("a.descant");
    file::save(&p, one("c1").score()).unwrap();
    file::save(&p, one("d1").score()).unwrap();
    assert_eq!(&file::open(&p).unwrap(), one("d1").score());
    assert_eq!(
        &file::open(&d.join("a.descant.bak")).unwrap(),
        one("c1").score()
    );
    std::fs::remove_dir_all(d).unwrap();
}

fn token() -> impl Strategy<Value = String> {
    prop_oneof![
        8 => (prop::sample::select(vec!["c", "d", "e", "f", "g", "a", "b", "f#", "bb", "r"]), prop::sample::select(vec!["1", "2", "2.", "4", "4.", "8", "8.", "16", "16.", "32"])).prop_map(|(a, b)| format!("{a}{b}")),
        1 => Just("3(c:58 d8 e8)".to_string()), 1 => Just("3(c:54 d8)".to_string()), 1 => Just("5(c:516 d16 e16 f16 g16)".to_string()), 1 => Just("c:54+e+g".to_string()), 1 => Just("d:58~ d8".to_string()),
    ]
}
fn meter() -> impl Strategy<Value = Meter> {
    prop::sample::select(vec![
        (4u8, 4u8),
        (3, 4),
        (2, 4),
        (6, 8),
        (9, 8),
        (5, 4),
        (7, 8),
        (2, 2),
        (12, 8),
        (5, 8),
    ])
    .prop_map(|(num, den)| Meter { num, den })
}
#[derive(Debug, Clone)]
enum Do {
    Write(u32, u8, T, String),
    Clear(T, T),
    Move(T, T, i32),
    Take(T, T),
    Pick(usize),
    Add,
    Meter(T, Meter),
    Undo,
    Redo,
}
fn action() -> impl Strategy<Value = Do> {
    prop_oneof![
        5 => (1u32..3, 0u8..2, 0i64..24, prop::collection::vec(token(), 1..6)).prop_map(|(p, v, t, n)| Do::Write(p, v, t * Q / 2, n.join(" "))),
        1 => (0i64..20, 1i64..9).prop_map(|(a, l)| Do::Clear(a * Q / 2, (a + l) * Q / 2)),
        1 => (0i64..20, 1i64..9, -3i32..4).prop_map(|(a, l, s)| Do::Move(a * Q, (a + l) * Q, s)),
        1 => (0i64..10, 1i64..5).prop_map(|(a, l)| Do::Take(a * Q, (a + l) * Q)), 2 => (0usize..4).prop_map(Do::Pick), 1 => Just(Do::Add),
        1 => (0i64..3, meter()).prop_map(|(b, m)| Do::Meter(b * WHOLE, m)), 2 => Just(Do::Undo), 1 => Just(Do::Redo),
    ]
}
fn run(e: &mut Editor, d: Do) {
    let _ = match d {
        Do::Write(p, v, t, n) => {
            let (m, l) = entry::parse_timed(&n, 0, c5()).unwrap();
            e.write_over(p, (0, v), t, l, m)
        }
        Do::Clear(a, b) => e.clear(1, (0, 0), a, b),
        Do::Move(a, b, s) => e.transpose(
            &[1, 2],
            a,
            b,
            Interval {
                steps: s,
                semis: s * 2,
            },
            true,
        ),
        Do::Take(a, b) => e.new_take(vec![1, 2], a, b).map(|_| ()),
        Do::Pick(n) => {
            let id = e.score().takes.keys().next().copied();
            id.map_or(Ok(()), |i| e.choose_take(i, n))
        }
        Do::Add => {
            let id = e.score().takes.keys().next().copied();
            id.map_or(Ok(()), |i| e.add_take(i))
        }
        Do::Meter(t, m) => e.commit("m", vec![Edit::Meter(t, Some(m))]),
        Do::Undo => {
            e.undo();
            Ok(())
        }
        Do::Redo => {
            e.redo();
            Ok(())
        }
    };
}
proptest! {
    #![proptest_config(ProptestConfig { cases: 600, failure_persistence: None, ..Default::default() })]
    /// Whatever is done, the score stays valid, undo returns to the start and redo to the end.
    #[test] fn any_session_can_be_undone(acts in prop::collection::vec(action(), 1..30)) {
        let mut e = one("c4 d4 e4 f4");
        while e.undo() {}
        let start = e.score().clone();
        for a in acts { run(&mut e, a); prop_assert!(file::validate(e.score()).is_ok(), "{:?}", file::validate(e.score())); }
        while e.redo() {}
        let end = e.score().clone();
        while e.undo() {}
        prop_assert_eq!(e.score(), &start);
        while e.redo() {}
        prop_assert_eq!(e.score(), &end);
        let b = file::to_bytes(&end).unwrap();
        prop_assert_eq!(file::from_bytes(&b).unwrap(), end);
    }
    /// Written notes add up to exactly the bar, in every meter, and nothing sounding is lost.
    #[test] fn bars_always_add_up(n in prop::collection::vec(token(), 1..24), m in meter()) {
        let mut e = one(&n.join(" "));
        e.commit("m", vec![Edit::Meter(0, Some(m))]).unwrap();
        let s = e.score(); let bars = s.bars(); let v = &s.parts[0].voices.get(&(0, 0)).cloned().unwrap_or_default();
        let mut heard = 0;
        for (b, its) in bars.iter().zip(notate::voice(&bars, v, true)) {
            prop_assert_eq!(its.iter().map(|i| i.dur).sum::<T>(), b.end - b.start);
            for w in its.windows(2) { prop_assert_eq!(w[0].t + w[0].dur, w[1].t); }
            for i in &its { if i.event.is_some() { heard += i.dur; }
                if !i.full_bar { let val: T = (0..=i.dots as u32).map(|d| (WHOLE / i.base.max(1) as T) >> d).sum(); let real = i.tuplet.map_or(val, |(_, t)| val * t.normal as T / t.actual as T); prop_assert_eq!(real, i.dur, "{:?}", i); } }
        }
        prop_assert_eq!(heard, v.events.iter().map(|(t, e)| (t + e.dur).min(bars.last().unwrap().end) - t).sum::<T>());
    }
    /// Out to MusicXML and back gives the same music.
    #[test] fn musicxml_round_trip(a in prop::collection::vec(token(), 1..20), b in prop::collection::vec(token(), 1..20), m in meter(), k in -6i8..7) {
        let mut e = one(&a.join(" "));
        let _ = entry::parse(&b.join(" "), 0, c5()).map(|v| if !v.events.is_empty() { e.write(2, (1, 0), 0, v).unwrap() });
        e.commit("m", vec![Edit::Meter(0, Some(m)), Edit::Key(0, Some(k))]).unwrap();
        // Fill out the last bar, as an exchange file always does.
        let end = e.score().bars().last().unwrap().end;
        e.commit("e", vec![Edit::End(end)]).unwrap();
        let x = musicxml::export(e.score());
        let (r, rep) = musicxml::import(x.as_bytes()).unwrap();
        prop_assert!(rep.skipped.is_empty(), "{:?}", rep);
        for (p, q) in e.score().parts.iter().zip(&r.parts) {
            let norm = |p: &Part| -> Vec<(Lane, Voice)> { p.voices.iter().map(|(l, v)| { let mut v = v.clone(); musicxml::join_ties(&mut v); (*l, v) }).collect() };
            prop_assert_eq!(norm(p), norm(q));
        }
        prop_assert_eq!(&r.meters, &e.score().meters);
        prop_assert_eq!(&r.keys, &e.score().keys);
    }
    /// Layout never panics, never leaves the paper sideways, and never produces a broken number.
    #[test] fn layout_is_safe(a in prop::collection::vec(token(), 1..60), m in meter(), k in -7i8..8, mm in 3.0f64..10.0) {
        let mut e = one(&a.join(" "));
        e.commit("m", vec![Edit::Meter(0, Some(m)), Edit::Key(0, Some(k))]).unwrap();
        for ribbon in [false, true] {
            let l = engrave::layout(e.score(), &engrave::Options { staff_mm: mm, ribbon, ..Default::default() });
            for i in 0..l.pages.len() { let s = engrave::svg(&l, i); prop_assert!(!s.contains("NaN") && !s.contains("inf")); }
            for p in &l.pages { for o in &p.ops { if let engrave::Op::Line(x1, _, x2, _, _) = o { prop_assert!(*x1 > -0.01 && *x2 < p.w + 0.01); } } }
        }
        prop_assert!(!midi::export(e.score()).is_empty());
    }
    #[test] fn typed_text_never_crashes(s in ".{0,40}") { let _ = entry::parse(&s, 0, c5()); }
}

// ---- repeats, endings, odd bars, clefs, grace notes ----
fn bar(n: T) -> T {
    n * WHOLE
}
fn repeat_score(bars: T) -> Score {
    Score {
        end: bar(bars),
        ..Default::default()
    }
}
#[test]
fn endings_are_played_on_their_own_turn() {
    // |: A | 1. B :| 2. C | D |
    let mut s = repeat_score(4);
    s.barlines.insert(bar(2), Barline::RepeatEnd);
    for (a, n) in [(1, 1), (2, 2)] {
        s.endings.insert(
            bar(a),
            Ending {
                end: bar(a + 1),
                numbers: vec![n],
                open: false,
            },
        );
    }
    let heard: Vec<T> = midi::play_order(&s).iter().map(|r| r.0 / WHOLE).collect();
    assert_eq!(heard, [0, 1, 0, 2, 3]);
}
#[test]
fn three_times_through_with_a_shared_first_ending() {
    // A | 1. 2. B :| 3. C |
    let mut s = repeat_score(3);
    s.barlines.insert(bar(2), Barline::RepeatEnd);
    for (a, n) in [(1, vec![1, 2]), (2, vec![3])] {
        s.endings.insert(
            bar(a),
            Ending {
                end: bar(a + 1),
                numbers: n,
                open: false,
            },
        );
    }
    let heard: Vec<T> = midi::play_order(&s).iter().map(|r| r.0 / WHOLE).collect();
    assert_eq!(heard, [0, 1, 0, 1, 0, 2]);
}
#[test]
fn back_to_back_repeats_both_play() {
    let mut s = repeat_score(2);
    s.barlines.insert(bar(1), Barline::RepeatBoth);
    s.barlines.insert(bar(2), Barline::RepeatEnd);
    let heard: Vec<T> = midi::play_order(&s).iter().map(|r| r.0 / WHOLE).collect();
    assert_eq!(heard, [0, 0, 1, 1]);
}
#[test]
fn a_bar_split_by_a_repeat_counts_once() {
    let mut s = repeat_score(3);
    let odd = |len, counted| OddBar { len, counted };
    s.odd_bars.insert(bar(1), odd(3 * Q, true));
    s.odd_bars.insert(bar(1) + 3 * Q, odd(Q, false));
    let b = s.bars();
    assert_eq!(b.iter().map(|b| b.number).collect::<Vec<_>>(), [1, 2, 2, 3]);
    assert_eq!(b[2].shift, 3 * Q);
    assert_eq!(b[3].start, bar(2));
}
#[test]
fn grace_notes_move_with_the_music_and_undo() {
    let mut e = one("c4 d4 e4 f4");
    let mut s = e.score().clone();
    let v = s.parts[0].voices.get_mut(&(0, 0)).unwrap();
    v.events.get_mut(&Q).unwrap().grace.push(Grace {
        slur_end: false,
        slur_on: false,
        notes: vec![Pitch::new(4, 0, 5)],
        value: 8,
        slash: true,
        slur: true,
    });
    e = Editor::new(s.clone());
    let up = Interval { steps: 1, semis: 2 };
    e.transpose(&[1], 0, WHOLE, up, false).unwrap();
    let g = &e.score().parts[0].voices[&(0, 0)].events[&Q].grace[0];
    assert_eq!(g.notes, [Pitch::new(4, 0, 5).transpose(up)]);
    e.undo();
    assert_eq!(e.score(), &s);
}
#[test]
fn new_kinds_of_change_undo_and_refuse_nonsense() {
    let mut e = one("c1 d1");
    let start = e.score().clone();
    let id = start.parts[0].id;
    let clefs = |at, c: Vec<(u8, Clef)>| Edit::Clefs {
        part: id,
        at,
        clefs: c,
    };
    let ending = |end| {
        Edit::Ending(
            WHOLE,
            Some(Ending {
                end,
                numbers: vec![1],
                open: false,
            }),
        )
    };
    let odd = |len| Edit::OddBar(0, Some(OddBar { len, counted: true }));
    e.commit(
        "x",
        vec![
            clefs(WHOLE, vec![(0, Clef::Bass)]),
            ending(2 * WHOLE),
            odd(Q),
        ],
    )
    .unwrap();
    assert!(file::validate(e.score()).is_ok());
    let changed = e.score().clone();
    for bad in [
        clefs(0, vec![(0, Clef::Bass)]),
        clefs(Q, vec![(7, Clef::Bass)]),
        ending(Q),
        odd(0),
    ] {
        assert!(e.commit("x", vec![bad]).is_err());
        assert_eq!(e.score(), &changed);
    }
    e.undo();
    assert_eq!(e.score(), &start);
}
