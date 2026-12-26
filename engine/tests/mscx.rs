//! MuseScore files opened as music.
use descant_engine::{import, model::*, mscx};
use proptest::prelude::*;

const SONG: &[u8] = include_bytes!("mscx/song.mscx");
const SAME: &[u8] = include_bytes!("mscx/song.mxl");

fn sounding(s: &Score) -> Vec<(usize, T, T, Pitch)> {
    let mut v = vec![];
    for (i, p) in s.parts.iter().enumerate() {
        for (t, e) in p.voices.values().flat_map(|v| &v.events) {
            v.extend(e.notes.iter().map(|n| (i, *t, e.dur, n.pitch)));
        }
    }
    v.sort_by_key(|x| (x.0, x.1, x.3.midi()));
    v
}
#[test]
fn a_real_song_matches_its_musicxml() {
    let (a, _) = import::open(SONG).unwrap();
    let (b, _) = import::open(SAME).unwrap();
    assert!(sounding(&a).len() > 100);
    assert_eq!(sounding(&a), sounding(&b));
    assert_eq!(a.meters, b.meters);
    assert_eq!(a.keys, b.keys);
    let words = |s: &Score| -> Vec<Lyric> {
        let v = s.parts[0].voices.values().flat_map(|v| v.events.values());
        v.flat_map(|e| e.lyrics.clone()).collect()
    };
    assert_eq!(words(&a), words(&b));
}
fn wrap(version: &str, measures: &str) -> String {
    format!(
        r#"<museScore version="{version}"><Score><Part><Staff id="1"/><trackName>Flute</trackName>
        <Instrument><longName>Flute</longName><Channel><program value="73"/></Channel></Instrument></Part>
        <Staff id="1">{measures}</Staff></Score></museScore>"#
    )
}
#[test]
fn old_files_number_their_tuplets_slurs_and_ties() {
    let note = |extra: &str, inner: &str, len: &str, k: u8, tpc: u8| {
        format!("<Chord>{extra}<durationType>{len}</durationType><Note>{inner}<pitch>{k}</pitch><tpc>{tpc}</tpc></Note></Chord>")
    };
    let third = "<Tuplet>1</Tuplet>";
    let x = wrap(
        "2.06",
        &format!(
            "<Measure><TimeSig><sigN>2</sigN><sigD>4</sigD></TimeSig>
            <Tuplet id=\"1\"><normalNotes>2</normalNotes><actualNotes>3</actualNotes><baseNote>eighth</baseNote></Tuplet>
            {}{}{}{}<HairPin id=\"9\"><subtype>1</subtype></HairPin></Measure><Measure>{}<endSpanner id=\"9\"/>
            <tick>960</tick>{}</Measure>",
            note(&format!("{third}<Slur type=\"start\" id=\"2\"/>"), "", "eighth", 72, 14),
            note(third, "", "eighth", 74, 16),
            note(third, "", "eighth", 76, 18),
            note("<Slur type=\"stop\" id=\"2\"/>", "<Tie id=\"3\"/>", "quarter", 77, 13),
            note("", "<endSpanner id=\"3\"/>", "half", 77, 13),
            note("<track>1</track>", "", "half", 60, 14),
        ),
    );
    let (s, r) = import::open(x.as_bytes()).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    let p = &s.parts[0];
    let v = &p.voices[&(0, 0)];
    let at: Vec<T> = v.events.keys().copied().collect();
    assert_eq!(at, [0, Q / 3, 2 * Q / 3, Q]);
    assert_eq!(v.tuplets[&0].dur, Q);
    assert_eq!(v.events[&Q].dur, 3 * Q, "tied notes are one note");
    assert_eq!((v.events[&0].slur_start, v.events[&Q].slur_stop), (1, 1));
    assert_eq!(
        p.voices[&(0, 1)].events[&(2 * Q)].notes[0].pitch,
        Pitch::new(0, 0, 4)
    );
}
#[test]
fn jumps_repeats_and_octave_lines() {
    let n = "<Chord><durationType>whole</durationType><Note><pitch>72</pitch><tpc>14</tpc></Note></Chord>";
    let x = wrap(
        "4.60",
        &format!(
            r#"<Measure><voice><Spanner type="Ottava"><Ottava><subtype>8va</subtype></Ottava><next><location><measures>1</measures></location></next></Spanner>{n}</voice></Measure>
            <Measure><Marker><label>fine</label></Marker><voice>{n}</voice></Measure>
            <Measure><startRepeat/><endRepeat>2</endRepeat><voice>{n}</voice></Measure>
            <Measure><Jump><jumpTo>start</jumpTo><playUntil>fine</playUntil><continueAt></continueAt></Jump><voice>{n}</voice></Measure>"#
        ),
    );
    let (s, _) = mscx::import(x.as_bytes()).unwrap();
    assert_eq!(s.signs[&(2 * WHOLE)], [Sign::Fine]);
    assert_eq!(s.signs[&(4 * WHOLE)], [Sign::DaCapo(Until::Fine)]);
    assert_eq!(s.barlines[&(2 * WHOLE)], Barline::RepeatStart);
    assert_eq!(s.barlines[&(3 * WHOLE)], Barline::RepeatEnd);
    let e = &s.parts[0].voices[&(0, 0)].events;
    assert_eq!(
        e[&0].notes[0].pitch.oct, 6,
        "sounds an octave higher under the line"
    );
    assert_eq!(e[&WHOLE].notes[0].pitch.oct, 5);
}
#[test]
fn files_that_are_not_scores_are_refused() {
    for b in [
        &b""[..],
        b"PK\x03\x04",
        b"MThd",
        b"<museScore",
        b"hello",
        &[0xff; 64],
    ] {
        assert!(import::open(b).is_err());
    }
    let e = import::open(wrap("1.14", "").as_bytes()).unwrap_err();
    assert!(e.contains("MuseScore 1"), "{e}");
}
proptest! {
    #![proptest_config(ProptestConfig { cases: 60, failure_persistence: None, ..Default::default() })]
    /// Numbers changed and lines lost anywhere: refused or opened, never a crash.
    #[test] fn damaged_files_never_crash(at in prop::collection::vec((any::<prop::sample::Index>(), 0u8..12), 1..40)) {
        let text = std::str::from_utf8(SONG).unwrap();
        let mut lines: Vec<String> = text.lines().map(String::from).collect();
        for (i, k) in at {
            let l = i.get(&lines).clone();
            let n = i.index(lines.len());
            let swap = |to: &str| l.chars().map(|c| if c.is_ascii_digit() { to.into() } else { c.to_string() }).collect::<String>();
            let whole = l.trim_start().starts_with('<') && l.matches('<').count() == 2;
            match k {
                0 if whole => { lines.remove(n); }
                1 if whole => lines[n] = swap("0"),
                2 if whole => lines[n] = swap("9"),
                3 if whole => lines[n] = swap("-1"),
                4 if whole => lines[n] = swap("99999"),
                5 if whole => lines[n] = l.replace("eighth", "whole").replace("quarter", "64th").replace("16th", "measure"),
                _ => {}
            }
        }
        if let Ok((s, _)) = import::open(lines.join("\n").as_bytes()) {
            descant_engine::engrave::layout(&s, &Default::default());
            descant_engine::midi::export(&s);
        }
    }
}
