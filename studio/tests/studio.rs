use descant_engine::{edit::Editor, engrave, file, model::*};
use descant_studio::{sound, view, Studio};
use proptest::prelude::*;
use serde_json::{json, Value};

fn go(s: &mut Studio, c: Value) -> Value {
    let r: Value = serde_json::from_str(&s.run(&c.to_string())).unwrap();
    assert!(r.get("error").is_none(), "{c}: {}", r["error"]);
    r
}
fn new(instruments: &[&str]) -> Studio {
    let mut s = Studio::new();
    go(
        &mut s,
        json!({"do": "new", "title": "Test", "instruments": instruments}),
    );
    s
}
/// Plain keys as a person would press them.
fn keys(s: &mut Studio, text: &str) {
    for c in text.chars() {
        let c = match c {
            'a'..='g' => json!({"do": "note", "step": "cdefgab".find(c).unwrap()}),
            'A'..='G' => {
                json!({"do": "note", "step": "cdefgab".find(c.to_ascii_lowercase()).unwrap(), "chord": true})
            }
            '0'..='9' => json!({"do": "digit", "n": c as u8 - b'0'}),
            'r' => json!({"do": "rest"}),
            '.' => json!({"do": "dot"}),
            '#' => json!({"do": "alter", "by": 1}),
            '-' => json!({"do": "alter", "by": -1}),
            't' => json!({"do": "triplet"}),
            '~' => json!({"do": "tie"}),
            '<' => json!({"do": "move", "by": -1}),
            '>' => json!({"do": "move", "by": 1}),
            '^' => json!({"do": "move", "by": -1, "extend": true}),
            'x' => json!({"do": "delete", "back": true}),
            ' ' => continue,
            _ => panic!("{c}"),
        };
        go(s, c);
    }
}
/// The first player's main line as text.
fn line(s: &Studio) -> String {
    let p = &s.score().parts[0];
    let Some(v) = p.voices.get(&(0, 0)) else {
        return String::new();
    };
    let mut out = vec![];
    let mut at = 0;
    for (t, e) in &v.events {
        if *t > at {
            out.push(format!("r:{}", (t - at) as f64 / Q as f64));
        }
        let n: Vec<String> = e.notes.iter().map(|n| n.pitch.name()).collect();
        out.push(format!("{}:{}", n.join("+"), e.dur as f64 / Q as f64));
        at = t + e.dur;
    }
    out.join(" ")
}

#[test]
fn letters_and_lengths_write_music() {
    let mut s = new(&["Flute"]);
    keys(&mut s, "e8 d8 e4 g2 a4. b8");
    assert_eq!(line(&s), "E5:0.5 D5:0.5 E5:1 G5:2 A5:1.5 B5:0.5");
    keys(&mut s, "c16 c#");
    assert_eq!(
        line(&s),
        "E5:0.5 D5:0.5 E5:1 G5:2 A5:1.5 B5:0.5 C6:0.25 C#6:0.25"
    );
    keys(&mut s, "xxx");
    assert_eq!(line(&s), "E5:0.5 D5:0.5 E5:1 G5:2 A5:1.5");
}
#[test]
fn chords_rests_and_corrections() {
    let mut s = new(&["Piano"]);
    keys(&mut s, "c4 E G r c2");
    assert_eq!(
        line(&s),
        "C5+E5+G5:1 r:1 G5:2".replace("G5:2", "C6:2").as_str()
    );
    // Back to the first chord and shorter: the rest of its time is silent.
    keys(&mut s, "<<<8");
    assert_eq!(line(&s), "C5+E5+G5:0.5 r:1.5 C6:2");
    go(&mut s, json!({"do": "undo"}));
    assert_eq!(line(&s), "C5+E5+G5:1 r:1 C6:2");
}
#[test]
fn triplets_fill_and_go_on() {
    let mut s = new(&["Flute"]);
    keys(&mut s, "c8 t c d e c d e t c4");
    let v = s.score().parts[0].voices[&(0, 0)].clone();
    assert_eq!(v.tuplets.len(), 2);
    assert_eq!(v.events.len(), 8);
    assert_eq!(v.events.keys().next_back(), Some(&(Q / 2 + 2 * Q)));
    // One taken out of the middle leaves the others alone.
    keys(&mut s, "<<<x");
    let v = &s.score().parts[0].voices[&(0, 0)];
    assert_eq!((v.tuplets.len(), v.events.len()), (2, 7));
}
#[test]
fn transposing_players_type_what_they_read() {
    let mut s = new(&["Clarinet in Bb"]);
    keys(&mut s, "c4");
    // In C, a clarinet reads two sharps.
    assert_eq!(line(&s), "B4:1");
    let r = go(&mut s, json!({"do": "look"}));
    assert_eq!(r["note"]["names"][0], "C#5");
    go(&mut s, json!({"do": "concert", "on": true}));
    keys(&mut s, "c4");
    assert_eq!(line(&s), "B4:1 C5:1");
}
#[test]
fn arrows_move_notes_within_the_key() {
    let mut s = new(&["Flute"]);
    go(&mut s, json!({"do": "key", "fifths": 1}));
    keys(&mut s, "e4");
    go(&mut s, json!({"do": "shift", "steps": 1}));
    assert_eq!(line(&s), "F#5:1");
    go(&mut s, json!({"do": "shift", "steps": 0, "semis": 1}));
    go(&mut s, json!({"do": "shift", "steps": -7}));
    assert_eq!(line(&s), "G4:1");
    // A drag is one step to undo.
    for _ in 0..3 {
        go(&mut s, json!({"do": "shift", "steps": 1, "merge": true}));
    }
    assert_eq!(line(&s), "C5:1");
    go(&mut s, json!({"do": "undo"}));
    assert_eq!(line(&s), "G4:1");
}
#[test]
fn there_is_always_room_to_write() {
    let mut s = new(&["Flute"]);
    for _ in 0..40 {
        keys(&mut s, "c1");
    }
    assert_eq!(s.score().bars().len(), 41);
    // The spare bar is not printed.
    assert_eq!(descant_studio::trimmed(s.score()).bars().len(), 40);
}
#[test]
fn takes_are_kept_and_typed() {
    let mut s = new(&["Voice"]);
    keys(&mut s, "c4 d e f g a b c");
    go(&mut s, json!({"do": "goto", "t": 4 * Q}));
    go(&mut s, json!({"do": "new_take"}));
    keys(&mut s, "e1");
    assert_eq!(line(&s), "C5:1 D5:1 E5:1 F5:1 E5:4");
    let r = go(&mut s, json!({"do": "typed", "text": "c8 d8 e2."}));
    assert_eq!(r["takes"][0]["names"], json!(["A", "B", "C"]));
    let r = go(&mut s, json!({"do": "typed", "text": "c8 d8 e2. "}));
    assert_eq!(r["takes"][0]["names"], json!(["A", "B", "C"]));
    let before = line(&s);
    // A mistake while typing keeps the last good version.
    let bad: Value = serde_json::from_str(&s.run(r#"{"do":"typed","text":"c8 d8 q"}"#)).unwrap();
    assert!(bad["error"].is_string());
    assert_eq!(line(&s), before);
    go(&mut s, json!({"do": "take", "id": 1, "n": 0}));
    assert_eq!(line(&s), "C5:1 D5:1 E5:1 F5:1 G5:1 A5:1 B5:1 C6:1");
    go(&mut s, json!({"do": "drop_take", "id": 1, "n": 0}));
    assert_eq!(line(&s), "C5:1 D5:1 E5:1 F5:1 E5:4");
    for n in 0..2 {
        assert!(s.picture(&format!("take:1:{n}")).len() > 200);
    }
}
#[test]
fn clicking_the_page_finds_notes_and_writes_them() {
    let mut s = new(&["Piano"]);
    keys(&mut s, "c4 e g b");
    s.picture("ribbon");
    let (score, o) = s.plan("ribbon");
    let l = engrave::layout(&score, &o);
    let heads: Vec<(f64, f64)> = l.pages[0]
        .ops
        .iter()
        .filter_map(|x| match x {
            engrave::Op::Tag(engrave::Tag::Head { x, y, w, .. }) => Some((x + w / 2.0, *y)),
            _ => None,
        })
        .collect();
    assert_eq!(heads.len(), 4);
    let r = go(
        &mut s,
        json!({"do": "click", "view": "ribbon", "page": 0, "x": heads[2].0, "y": heads[2].1}),
    );
    assert_eq!(
        (r["answer"]["hit"].as_str(), r["on"].as_i64()),
        (Some("note"), Some(2 * Q))
    );
    assert_eq!(r["note"]["names"][0], "G5");
    // Shift-click selects up to and including the note.
    let r = go(
        &mut s,
        json!({"do": "click", "view": "ribbon", "page": 0, "x": heads[3].0, "y": heads[3].1, "extend": true}),
    );
    assert_eq!(
        (r["sel"]["from"].as_i64(), r["sel"]["to"].as_i64()),
        (Some(2 * Q), Some(4 * Q))
    );
    // A double click in the empty second bar, one space above the second note.
    let bar2 = view::times(&l.pages[0], 2.0)
        .iter()
        .find(|t| t.0 == 4 * Q)
        .unwrap()
        .1;
    go(
        &mut s,
        json!({"do": "click", "view": "ribbon", "page": 0, "x": bar2 + 0.5, "y": heads[1].1 - 1.0, "write": true}),
    );
    assert!(line(&s).ends_with("B5:1 G5:1"), "{}", line(&s));
}
#[test]
fn words_and_chords_move_along() {
    let mut s = new(&["Voice"]);
    keys(&mut s, "c4 d e2");
    go(&mut s, json!({"do": "goto", "t": 0}));
    go(
        &mut s,
        json!({"do": "lyric", "verse": 1, "text": "Al", "hyphen": true, "go": 1}),
    );
    let r = go(
        &mut s,
        json!({"do": "lyric", "verse": 1, "text": "le", "go": 1}),
    );
    assert_eq!(r["on"], 2 * Q);
    go(&mut s, json!({"do": "goto", "t": 0}));
    let r = go(&mut s, json!({"do": "chord", "text": "Am7", "go": 1}));
    assert_eq!(r["caret"]["t"], Q);
    assert_eq!(s.score().chords[&0], "Am7");
    assert_eq!(
        s.score().parts[0].voices[&(0, 0)].events[&0].lyrics[0].text,
        "Al"
    );
}
#[test]
fn bars_can_be_added_and_deleted() {
    let mut s = new(&["Voice", "Piano"]);
    keys(&mut s, "c1 d1 e1");
    go(&mut s, json!({"do": "goto", "t": 4 * Q}));
    go(&mut s, json!({"do": "add_bars", "n": 2, "before": true}));
    assert_eq!(line(&s), "C5:4 r:8 D5:4 E5:4");
    assert_eq!(s.score().bars().len(), 10);
    go(&mut s, json!({"do": "goto", "t": 8 * Q}));
    go(&mut s, json!({"do": "delete_bars"}));
    assert_eq!(line(&s), "C5:4 r:4 D5:4 E5:4");
    go(&mut s, json!({"do": "all"}));
    go(&mut s, json!({"do": "delete_bars"}));
    assert_eq!(line(&s), "");
    go(&mut s, json!({"do": "undo"}));
    assert_eq!(line(&s), "C5:4 r:4 D5:4 E5:4");
}
#[test]
fn keyboards_write_chords_when_keys_are_held() {
    let mut s = new(&["Piano"]);
    for m in [
        [0x90, 60, 80],
        [0x90, 64, 80],
        [0x80, 60, 0],
        [0x80, 64, 0],
        [0x90, 67, 80],
        [0x90, 67, 0],
    ] {
        s.press(m);
    }
    assert!(s.pump());
    assert_eq!(line(&s), "C4+E4:1 G4:1");
}
#[test]
fn jumps_drums_and_meters_of_ones_own() {
    let mut s = new(&["Violin", "Drum Set"]);
    keys(&mut s, "c4 d4");
    go(&mut s, json!({"do": "goto", "t": 0}));
    assert_eq!(go(&mut s, json!({"do": "pair", "n": 3}))["note"]["pair"], 3);
    assert_eq!(go(&mut s, json!({"do": "pair", "n": 3}))["note"]["pair"], 0);
    go(&mut s, json!({"do": "jump", "text": "Segno"}));
    go(&mut s, json!({"do": "goto", "t": 3 * WHOLE}));
    go(&mut s, json!({"do": "jump", "text": "D.S. al Fine"}));
    go(&mut s, json!({"do": "jump", "text": "D.C."}));
    assert_eq!(s.score().signs[&0], [Sign::Segno]);
    assert_eq!(s.score().signs[&(4 * WHOLE)], [Sign::DaCapo(Until::End)]);
    go(&mut s, json!({"do": "jump", "text": ""}));
    assert!(!s.score().signs.contains_key(&(4 * WHOLE)));
    go(
        &mut s,
        json!({"do": "hairpin", "grow": true, "words": true}),
    );

    let kit = s.score().parts[1].id;
    go(&mut s, json!({"do": "goto", "t": 0, "part": kit}));
    let v = go(&mut s, json!({"do": "drum", "key": 38}));
    assert_eq!(
        (v["drums"].as_bool(), &v["note"]["drums"]),
        (Some(true), &json!([38]))
    );
    let v = go(&mut s, json!({"do": "drum", "key": 42, "chord": true}));
    assert_eq!(v["note"]["drums"], json!([38, 42]));
    assert_eq!(
        go(&mut s, json!({"do": "undo"}))["note"]["drums"],
        json!([38])
    );
    go(&mut s, json!({"do": "undo"}));
    assert!(
        s.score().parts[1].voices.values().all(|v| v.is_empty()),
        "one step to undo"
    );
    go(&mut s, json!({"do": "goto", "t": 0, "part": kit}));
    go(
        &mut s,
        json!({"do": "meter", "num": 12, "den": 8, "own": true}),
    );
    assert_eq!(s.score().parts[1].meters[&0], Meter { num: 12, den: 8 });
    assert_eq!(s.score().meter_at(0), Meter { num: 4, den: 4 });
    go(
        &mut s,
        json!({"do": "meter", "num": 0, "den": 0, "own": true}),
    );
    assert!(s.score().parts[1].meters.is_empty());
}
#[test]
fn songs_are_saved_by_themselves() {
    let dir = std::env::temp_dir().join(format!("descant-test-{}", std::process::id()));
    let mut s = Studio::new();
    go(&mut s, json!({"do": "folder", "path": dir}));
    go(
        &mut s,
        json!({"do": "new", "title": "A/B: c?", "instruments": ["Voice"]}),
    );
    keys(&mut s, "c4");
    let r = go(&mut s, json!({"do": "save"}));
    assert_eq!(r["dirty"], false);
    let path = r["path"].as_str().unwrap().to_string();
    assert!(path.ends_with("A B c.descant"), "{path}");
    go(&mut s, json!({"do": "new", "title": "A/B: c?"}));
    let r = go(&mut s, json!({"do": "songs"}));
    assert_eq!(r["answer"].as_array().unwrap().len(), 2);
    go(&mut s, json!({"do": "open", "path": path}));
    assert_eq!(line(&s), "C5:1");
    let pdf = dir.join("x.pdf");
    go(&mut s, json!({"do": "export", "path": pdf}));
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
    go(&mut s, json!({"do": "delete_song", "path": path}));
    assert!(dir.join("Deleted/A B c.descant").exists());
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn a_plan_follows_repeats() {
    let mut s = new(&["Voice"]);
    keys(&mut s, "c1 d1");
    go(&mut s, json!({"do": "goto", "t": 0}));
    go(&mut s, json!({"do": "barline", "kind": "repeat"}));
    let p = sound::Plan::new(&descant_studio::trimmed(s.score()));
    assert_eq!(p.end, 12 * Q);
    assert_eq!((p.heard(5 * Q), p.heard(9 * Q)), (Q, 5 * Q));
    assert_eq!(p.when(5 * Q), 9 * Q);
}
/// The sounds are not in the repository; run `tools/sounds.py` and set DESCANT_SOUNDS to test with them.
#[test]
fn recordings_are_music() {
    let Ok(path) = std::env::var("DESCANT_SOUNDS") else {
        return;
    };
    let mut f = std::fs::File::open(path).unwrap();
    let font = std::sync::Arc::new(rustysynth::SoundFont::new(&mut f).unwrap());
    let mut e = Editor::new(descant_studio::demo::song());
    e.commit("x", vec![]).unwrap();
    let start = std::time::Instant::now();
    let w = sound::record(e.score(), &font, 44100).unwrap();
    let pcm: Vec<f32> = w[44..]
        .chunks(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
        .collect();
    let secs = pcm.len() as f64 / 88200.0;
    let loud = (pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len() as f32).sqrt();
    let top = pcm.iter().fold(0.0f32, |a, x| a.max(x.abs()));
    println!(
        "{secs:.1} s of music in {:.2} s, level {loud:.3}, peak {top:.2}",
        start.elapsed().as_secs_f64()
    );
    assert!(secs > 10.0 && loud > 0.01 && top <= 0.96 && top > 0.1);
    if let Ok(p) = std::env::var("DESCANT_WAV") {
        std::fs::write(p, w).unwrap();
    }
}

fn anything() -> impl Strategy<Value = Value> {
    let t = 0i64..60 * Q;
    prop_oneof![
        6 => (0u8..7, any::<bool>()).prop_map(|(s, c)| json!({"do": "note", "step": s, "chord": c})),
        2 => Just(json!({"do": "rest"})),
        3 => (0u8..10).prop_map(|n| json!({"do": "digit", "n": n})),
        1 => Just(json!({"do": "dot"})),
        2 => Just(json!({"do": "triplet"})),
        2 => (-1i8..2).prop_map(|b| json!({"do": "alter", "by": b})),
        2 => (-8i32..9, -2i32..3, any::<bool>()).prop_map(|(a, b, m)| json!({"do": "shift", "steps": a, "semis": b, "merge": m})),
        3 => any::<bool>().prop_map(|b| json!({"do": "delete", "back": b})),
        1 => Just(json!({"do": "tie"})),
        1 => Just(json!({"do": "slur"})),
        1 => Just(json!({"do": "grace"})),
        1 => (0u8..5).prop_map(|n| json!({"do": "tremolo", "n": n})),
        1 => prop_oneof![Just("Staccato"), Just("Fermata"), Just("Trill"), Just("Arpeggio")].prop_map(|a| json!({"do": "art", "name": a})),
        5 => (-2i32..3, prop_oneof![Just(""), Just("bar"), Just("end")], any::<bool>()).prop_map(|(b, u, e)| json!({"do": "move", "by": b, "unit": u, "extend": e})),
        2 => (-2i32..3).prop_map(|b| json!({"do": "staff", "by": b})),
        1 => (0u8..3).prop_map(|n| json!({"do": "voice", "n": n})),
        2 => t.prop_map(|t| json!({"do": "goto", "t": t})),
        3 => (0.0f64..120.0, -4.0f64..40.0, any::<bool>(), any::<bool>()).prop_map(|(x, y, e, w)| json!({"do": "click", "view": "ribbon", "page": 0, "x": x, "y": y, "extend": e, "write": w})),
        2 => (0.0f64..120.0, 0.0f64..120.0, 0.0f64..30.0, 0.0f64..30.0).prop_map(|(a, b, c, d)| json!({"do": "sweep", "view": "ribbon", "page": 0, "x0": a, "x1": b, "y0": c, "y1": d})),
        1 => Just(json!({"do": "all"})),
        1 => Just(json!({"do": "copy"})),
        1 => Just(json!({"do": "cut"})),
        2 => Just(json!({"do": "paste"})),
        3 => Just(json!({"do": "undo"})),
        2 => Just(json!({"do": "redo"})),
        1 => ("[a-z]{0,6}", -1i32..2).prop_map(|(w, g)| json!({"do": "lyric", "verse": 1, "text": w, "go": g})),
        1 => (prop_oneof![Just("C"), Just("F#m7"), Just("")], -1i32..2).prop_map(|(w, g)| json!({"do": "chord", "text": w, "go": g})),
        1 => any::<bool>().prop_map(|g| json!({"do": "hairpin", "grow": g, "words": !g})),
        1 => (0u8..5).prop_map(|n| json!({"do": "pair", "n": n})),
        3 => (20u8..90, any::<bool>()).prop_map(|(k, c)| json!({"do": "drum", "key": k, "chord": c})),
        1 => prop_oneof![Just("Segno"), Just("Coda"), Just("To Coda"), Just("Fine"), Just("D.S. al Coda"), Just("D.C. al Fine"), Just("")].prop_map(|t| json!({"do": "jump", "text": t})),
        1 => (0u8..13, prop_oneof![Just(4u8), Just(8)]).prop_map(|(n, d)| json!({"do": "meter", "num": n, "den": d, "own": true})),
        1 => Just(json!({"do": "pedal"})),
        1 => (-2i8..3).prop_map(|s| json!({"do": "octave", "shift": s})),
        1 => (1u8..10, prop_oneof![Just(2u8), Just(4), Just(8), Just(16)]).prop_map(|(n, d)| json!({"do": "meter", "num": n, "den": d})),
        1 => (-7i8..8).prop_map(|k| json!({"do": "key", "fifths": k})),
        1 => prop_oneof![Just("Bass"), Just("Treble"), Just("Alto")].prop_map(|c| json!({"do": "clef", "name": c})),
        1 => prop_oneof![Just("repeat"), Just("double"), Just("none")].prop_map(|k| json!({"do": "barline", "kind": k})),
        1 => Just(json!({"do": "ending", "numbers": [1]})),
        2 => (1u32..4, any::<bool>()).prop_map(|(n, b)| json!({"do": "add_bars", "n": n, "before": b})),
        2 => Just(json!({"do": "delete_bars"})),
        1 => prop_oneof![Just("Flute"), Just("Choir"), Just("Horn in F")].prop_map(|n| json!({"do": "add_part", "name": n})),
        1 => (1u32..5).prop_map(|p| json!({"do": "drop_part", "part": p})),
        1 => (1u32..5, -2i32..3).prop_map(|(p, b)| json!({"do": "move_part", "part": p, "by": b})),
        1 => any::<bool>().prop_map(|b| json!({"do": "concert", "on": b})),
        2 => Just(json!({"do": "new_take"})),
        2 => (1u32..4, 0usize..4).prop_map(|(i, n)| json!({"do": "take", "id": i, "n": n})),
        1 => (1u32..4, 0usize..4).prop_map(|(i, n)| json!({"do": "drop_take", "id": i, "n": n})),
        2 => prop_oneof![Just("c8 d8 e4"), Just("3(c8 d8 e8) g2."), Just(""), Just("c1 q")].prop_map(|t| json!({"do": "typed", "text": t})),
        1 => (0usize..4, -120i16..120, -10i16..120).prop_map(|(p, x, y)| json!({"do": "place", "player": p, "x": x, "y": y, "done": true})),
        1 => (-3i32..4, any::<bool>()).prop_map(|(s, k)| json!({"do": "transpose", "steps": s, "semis": s * 2, "with_key": k})),
    ]
}
proptest! {
    #![proptest_config(ProptestConfig { cases: std::env::var("MONKEYS").ok().and_then(|x| x.parse().ok()).unwrap_or(400), failure_persistence: None, ..Default::default() })]
    /// Whatever is pressed, in any order, the score stays one that can be saved, drawn, played and undone.
    #[test]
    fn any_keys_in_any_order(cmds in prop::collection::vec(anything(), 1..60)) {
        let mut s = new(&["Voice", "Piano", "Drum Set"]);
        let first = s.score().clone();
        s.picture("ribbon");
        for (i, c) in cmds.iter().enumerate() {
            let r: Value = serde_json::from_str(&s.run(&c.to_string())).unwrap();
            if let Some(e) = r.get("error") {
                prop_assert!(!e.as_str().unwrap().contains("not understood"), "{c}: {e}");
            }
            if let Err(e) = file::validate(s.score()) {
                prop_assert!(false, "after {c}: {e}");
            }
            prop_assert!(s.caret().t >= 0 && s.caret().t <= s.score().end);
            if i % 8 == 0 {
                s.picture("ribbon");
            }
        }
        s.picture("page");
        sound::Plan::new(s.score());
        let b = file::to_bytes(s.score()).unwrap();
        prop_assert_eq!(&file::from_bytes(&b).unwrap(), s.score());
        for _ in 0..500 {
            let r: Value = serde_json::from_str(&s.run(r#"{"do":"undo"}"#)).unwrap();
            if r["undo"].is_null() {
                break;
            }
        }
        prop_assert_eq!(s.score(), &first);
    }
}
