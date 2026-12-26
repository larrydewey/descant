//! MIDI files opened as music.
use descant_engine::{edit::Editor, entry, instruments, midi, midi_in, model::*};
use proptest::prelude::*;

fn score(part: &str, notes: &str, key: i8) -> Score {
    let mut e = Editor::new(Score {
        parts: vec![instruments::make(1, part).unwrap()],
        ..Default::default()
    });
    e.commit("key", vec![descant_engine::edit::Edit::Key(0, Some(key))])
        .unwrap();
    e.write(
        1,
        (0, 0),
        0,
        entry::parse(notes, key, Pitch::new(0, 0, 5)).unwrap(),
    )
    .unwrap();
    let end = e.score().bars().last().unwrap().end;
    e.commit("end", vec![descant_engine::edit::Edit::End(end)])
        .unwrap();
    e.score().clone()
}
fn heard(s: &Score) -> Vec<(T, T, Vec<Pitch>)> {
    s.parts[0].voices[&(0, 0)]
        .events
        .iter()
        .map(|(t, e)| (*t, e.dur, e.notes.iter().map(|n| n.pitch).collect()))
        .collect()
}
fn back(s: &Score) -> Score {
    midi_in::import(&midi::export(s)).unwrap().0
}
/// A MIDI file of one track, 480 ticks to a beat: when each key goes down and up.
fn file(notes: &[(u32, u32, u8)]) -> Vec<u8> {
    let mut ev: Vec<(u32, [u8; 3])> = vec![];
    for &(a, z, k) in notes {
        ev.push((a, [0x90, k, 80]));
        ev.push((z, [0x80, k, 0]));
    }
    ev.sort();
    let mut body = vec![];
    let mut now = 0;
    for (t, m) in ev {
        let d = t - now;
        now = t;
        if d > 16383 {
            body.push((d >> 14) as u8 | 128);
        }
        if d > 127 {
            body.push((d >> 7) as u8 & 127 | 128);
        }
        body.push(d as u8 & 127);
        body.extend(m);
    }
    body.extend([0, 0xff, 0x2f, 0]);
    let mut b = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk".to_vec();
    b.extend((body.len() as u32).to_be_bytes());
    b.extend(body);
    b
}
#[test]
fn a_tune_comes_back_as_written() {
    for (tune, key) in [
        ("c4 d e f g2 g a4 a a a g1", 0),
        ("d8 e f g a4 a b c16 b a g f4 e d1", 2),
        ("g4 a b c d8 e f g a4 f g1", -3),
    ] {
        let s = score("Flute", tune, key);
        let t = back(&s);
        assert_eq!(heard(&t), heard(&s), "{tune}");
        assert_eq!(t.keys, s.keys);
        assert_eq!(t.meters, s.meters);
        assert_eq!(t.parts[0].name, "Flute");
        assert!(t.parts[0].voices[&(0, 0)].tuplets.is_empty());
    }
}
#[test]
fn a_pickup_stays_before_the_first_bar() {
    for (tune, len) in [("g4 c d e f g1", Q), ("g8 c8 d8 3(e8 d8 c8) f4 g4", Q / 2)] {
        let mut s = score("Flute", tune, 0);
        s.pickup = len;
        s.end = s.bars().last().unwrap().end;
        let t = back(&s);
        assert_eq!(t.pickup, len);
        assert_eq!(t.meters, s.meters);
        assert_eq!(heard(&t), heard(&s));
        assert_eq!(t.bars()[1].start, len);
    }
}
#[test]
fn unsteady_playing_is_straightened() {
    // Quarters, eighths and a triplet, up to a thirtieth of a beat early or late, let go a little early.
    let want = [0, 480, 960, 1200, 1440, 1600, 1760, 1920];
    let off = [6i32, -14, 9, -11, 15, 3, -16, -9];
    let notes: Vec<(u32, u32, u8)> = (0..8)
        .map(|i| {
            let t = |i: usize| (want[i] as i32 + off[i]).max(0) as u32;
            let z = if i < 7 { t(i + 1) - 30 } else { t(i) + 440 };
            (t(i), z, 60 + i as u8)
        })
        .collect();
    let (s, _) = midi_in::import(&file(&notes)).unwrap();
    let v = &s.parts[0].voices[&(0, 0)];
    let got: Vec<T> = v.events.keys().map(|t| t * 480 / Q).collect();
    assert_eq!(got, want);
    assert_eq!(v.tuplets.keys().copied().collect::<Vec<_>>(), [3 * Q]);
}
#[test]
fn both_hands_get_a_staff() {
    let mut notes = vec![];
    for i in 0..8 {
        notes.push((i * 480, i * 480 + 470, 72 + (i % 5) as u8));
        notes.push((i * 480, i * 480 + 470, 40 + (i % 5) as u8));
    }
    let (s, _) = midi_in::import(&file(&notes)).unwrap();
    let p = &s.parts[0];
    assert_eq!(p.clefs, [Clef::Treble, Clef::Bass]);
    assert_eq!(p.voices[&(0, 0)].events.len(), 8);
    assert_eq!(p.voices[&(1, 0)].events.len(), 8);
}
#[test]
fn keys_are_spelled_as_the_key_expects() {
    for m in 0..128 {
        for k in -7..=7 {
            assert_eq!(midi_in::spell(k, m).midi(), m, "{m} in {k}");
        }
    }
    assert_eq!(midi_in::spell(2, 66), Pitch::new(3, 1, 4));
    assert_eq!(midi_in::spell(-4, 68), Pitch::new(5, -1, 4));
    assert_eq!(midi_in::spell(0, 70), Pitch::new(6, -1, 4));
}
proptest! {
    #![proptest_config(ProptestConfig { cases: 400, failure_persistence: None, ..Default::default() })]
    #[test] fn nonsense_is_refused_not_crashed_on(at in prop::collection::vec((0usize..4000, any::<u8>()), 1..12), cut in 0usize..4000) {
        let s = score("Piano", "c4 d8 e f4 g c2 e4 d c8 d e f g1", 0);
        let mut b = midi::export(&s);
        for (i, x) in at { let n = b.len(); b[i % n] = x; }
        let _ = midi_in::import(&b);
        b.truncate(cut % b.len());
        let _ = midi_in::import(&b);
    }
    #[test] fn any_playing_makes_a_valid_score(v in prop::collection::vec((0u32..20_000, 1u32..3000, 21u8..108), 1..80)) {
        let notes: Vec<_> = v.iter().map(|x| (x.0, x.0 + x.1, x.2)).collect();
        let (s, _) = midi_in::import(&file(&notes)).unwrap();
        // Every key pressed is somewhere in the music.
        let mut keys: Vec<i32> = notes.iter().map(|n| n.2 as i32).collect();
        keys.sort_unstable(); keys.dedup();
        let mut got: Vec<i32> = s.parts[0].voices.values().flat_map(|v| v.events.values()).flat_map(|e| &e.notes).map(|n| n.pitch.midi()).collect();
        got.sort_unstable(); got.dedup();
        prop_assert_eq!(keys, got);
        descant_engine::engrave::layout(&s, &Default::default());
    }
}
