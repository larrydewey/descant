//! Opens MuseScore files (.mscz and .mscx), worked out from the files themselves: versions 2, 3 and 4.
use crate::instruments;
use crate::model::*;
use crate::musicxml::{finish_part, finish_score, only_real_pairs, Report};
use roxmltree::Node as El;
use std::collections::BTreeMap;

const LONGEST_BAR: T = 64 * WHOLE;

pub fn import(bytes: &[u8]) -> Result<(Score, Report), String> {
    if !bytes.starts_with(b"PK") {
        return read(std::str::from_utf8(bytes).map_err(|_| "the file is not text")?);
    }
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    // The score itself is at the top; single parts are in folders below.
    let name = z
        .file_names()
        .filter(|n| n.ends_with(".mscx"))
        .min_by_key(|n| (n.matches('/').count(), n.len()))
        .map(String::from)
        .ok_or("there is no score in this file")?;
    let mut s = String::new();
    z.by_name(&name)
        .map_err(|e| e.to_string())?
        .take(256 << 20)
        .read_to_string(&mut s)
        .map_err(|e| e.to_string())?;
    read(&s)
}
fn kid<'a, 'i>(n: El<'a, 'i>, t: &str) -> Option<El<'a, 'i>> {
    n.children().find(|c| c.has_tag_name(t))
}
fn val<'a>(n: El<'a, '_>, t: &str) -> Option<&'a str> {
    kid(n, t).and_then(|c| c.text()).map(str::trim)
}
fn num(n: El, t: &str) -> Option<i64> {
    val(n, t)?.parse().ok()
}
fn hidden(n: El) -> bool {
    val(n, "visible") == Some("0")
}
/// Letters for the dynamics in music fonts, and nothing for metronome notes, which end the text.
fn glyph(c: char) -> Option<&'static str> {
    Some(match c as u32 {
        0xe520 => "p",
        0xe521 => "m",
        0xe522 => "f",
        0xe523 => "r",
        0xe524 => "s",
        0xe525 => "z",
        0xe526 => "n",
        0xe529 => "pppp",
        0xe52a => "ppp",
        0xe52b => "pp",
        0xe52c => "mp",
        0xe52d => "mf",
        0xe52f => "ff",
        0xe530 => "fff",
        0xe531 => "ffff",
        0xe534 => "fp",
        0xe535 => "fz",
        0xe536 => "sf",
        0xe537 => "sfp",
        0xe539 => "sfz",
        0xe53b => "sffz",
        _ => return None,
    })
}
/// Words without their formatting, and any dynamic that was drawn among them. A metronome mark ends the text.
fn parts_of(n: El) -> (String, String) {
    let (mut out, mut sign) = (String::new(), String::new());
    'all: for d in n.descendants().filter(|d| d.is_text()) {
        let t = d.text().unwrap_or("");
        if d.parent().is_some_and(|p| p.has_tag_name("sym")) {
            sign += match t {
                "dynamicForte" => "f",
                "dynamicPiano" => "p",
                "dynamicMezzo" => "m",
                "dynamicSforzando" => "s",
                "dynamicRinforzando" => "r",
                "dynamicZ" => "z",
                t if t.starts_with("met") || t.starts_with("note") => break 'all,
                _ => "",
            };
            continue;
        }
        for c in t.chars() {
            match c as u32 {
                0xeca0..=0xecbf | 0xe1d0..=0xe1ef => break 'all,
                0xe000..=0xf8ff => sign += glyph(c).unwrap_or(""),
                _ => out.push(c),
            }
        }
    }
    let out: Vec<&str> = out
        .split([' ', '\n', '\t'])
        .filter(|x| !x.is_empty())
        .collect();
    let out = out.join(" ").trim_end_matches(['(', '[', ' ']).to_string();
    (out, sign)
}
fn words(n: El) -> String {
    parts_of(n).0
}
fn text_of(n: El) -> String {
    kid(n, "text").map(words).unwrap_or_default()
}
fn fraction(s: &str) -> Option<T> {
    let (a, b) = s.trim().split_once('/')?;
    let (a, b) = (a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?);
    (b > 0 && b <= 1 << 20 && a.abs() <= 1 << 24).then(|| a * WHOLE / b)
}
fn value(name: &str) -> Option<(T, u16)> {
    Some(match name {
        "long" => (4 * WHOLE, 1),
        "breve" => (2 * WHOLE, 1),
        "whole" => (WHOLE, 1),
        "half" => (WHOLE / 2, 2),
        "quarter" => (Q, 4),
        "eighth" => (Q / 2, 8),
        "16th" => (Q / 4, 16),
        "32nd" => (Q / 8, 32),
        "64th" => (Q / 16, 64),
        "128th" => (Q / 32, 128),
        _ => return None,
    })
}
/// Notes are numbered along the circle of fifths, with C at 14.
fn spelled(tpc: i64, midi: i64) -> Pitch {
    let f = (tpc - 14).clamp(-15, 19) as i32;
    let step = (f * 4).rem_euclid(7) as u8;
    let alter = (f + 1).div_euclid(7);
    let oct = (midi as i32 - NAT[step as usize] - alter).div_euclid(12) - 1;
    Pitch::new(step, alter as i8, oct as i8)
}
fn clef(name: &str) -> Option<Clef> {
    Some(match name {
        "G" => Clef::Treble,
        "G8vb" | "G8vbo" | "G8vbp" | "G8vbc" => Clef::Treble8,
        "G8va" => Clef::Treble8Up,
        "F" => Clef::Bass,
        "F8vb" => Clef::Bass8,
        "C3" => Clef::Alto,
        "C4" => Clef::Tenor,
        "PERC" | "PERC2" => Clef::Percussion,
        _ => return None,
    })
}
fn arts(name: &str) -> Option<Vec<Art>> {
    let n = name.to_lowercase();
    let mut v = vec![];
    if n.contains("staccatissimo") {
        v.push(Art::Staccatissimo);
    } else if n.contains("staccato") || n == "portato" {
        v.push(Art::Staccato);
    }
    if n.contains("tenuto") || n == "portato" {
        v.push(Art::Tenuto);
    }
    if n.contains("marcato") {
        v.push(Art::Marcato);
    } else if n.contains("accent") || n == "sforzato" {
        v.push(Art::Accent);
    }
    if v.is_empty() {
        v.push(match n.trim_start_matches("ornament") {
            "trill" => Art::Trill,
            "turn" => Art::Turn,
            "turninverted" | "reverseturn" => Art::InvertedTurn,
            "mordent" => Art::Mordent,
            "shorttrill" | "prall" => Art::ShortTrill,
            x if x.starts_with("fermata") => Art::Fermata,
            _ => return None,
        });
    }
    Some(v)
}
/// Where a note is: on which line, when, and, for a grace note, which one before that note.
type Place = (Lane, T, Option<usize>);
struct Bar1<'a, 'i> {
    el: El<'a, 'i>,
    start: T,
    len: T,
}
fn read(src: &str) -> Result<(Score, Report), String> {
    let doc = roxmltree::Document::parse(src).map_err(|e| format!("the file is damaged: {e}"))?;
    let root = doc.root_element();
    if root.tag_name().name() != "museScore" {
        return Err("this is not a MuseScore file".into());
    }
    let old = root
        .attribute("version")
        .and_then(|v| v.split('.').next()?.parse::<u32>().ok())
        .unwrap_or(4)
        < 3;
    if root
        .attribute("version")
        .is_some_and(|v| v.starts_with("1."))
    {
        return Err(
            "this file is from MuseScore 1; open it in a newer MuseScore, save it, and try again"
                .into(),
        );
    }
    let score = kid(root, "Score").ok_or("there is no score in this file")?;
    let mut rep = Report::default();
    let mut skip = |what: &str| *rep.skipped.entry(what.to_string()).or_insert(0) += 1;
    let mut s = Score {
        meters: BTreeMap::new(),
        keys: BTreeMap::new(),
        tempos: BTreeMap::new(),
        ..Default::default()
    };
    let staves: Vec<El> = score
        .children()
        .filter(|n| n.has_tag_name("Staff"))
        .collect();
    let bars_of = |st: &El<'_, '_>| -> usize { st.children().filter(real_bar).count() };
    let count = staves.iter().map(bars_of).max().unwrap_or(0);
    if count == 0 {
        return Err("there are no bars in this file".into());
    }
    titles(&mut s, score, staves[0]);

    // Barlines, from the first staff, which carries everything shared.
    let mut starts: Vec<T> = vec![0];
    let mut uncounted = vec![];
    let mut meter = Meter { num: 4, den: 4 };
    let mut shared = vec![];
    let first: Vec<El> = staves[0].children().filter(real_bar).collect();
    // A signature that is stretched to fit belongs to its own staff only.
    let mut sigs: BTreeMap<usize, El> = BTreeMap::new();
    for st in &staves {
        for (i, m) in st.children().filter(real_bar).enumerate() {
            let sig = m
                .descendants()
                .find(|n| n.has_tag_name("TimeSig") && num(*n, "stretchN") == num(*n, "stretchD"));
            if let Some(t) = sig {
                sigs.entry(i).or_insert(t);
            }
        }
    }
    for (i, m) in first.iter().enumerate() {
        let sig = sigs.get(&i).copied();
        let at = *starts.last().unwrap();
        if let Some(t) = sig {
            match (num(t, "sigN"), num(t, "sigD")) {
                (Some(n @ 1..=64), Some(d @ (1 | 2 | 4 | 8 | 16 | 32))) => {
                    meter = Meter {
                        num: n as u8,
                        den: d as u8,
                    };
                    s.meters.insert(at, meter.clone());
                }
                _ => skip("unusual meter"),
            }
        }
        let len = m.attribute("len").and_then(fraction).unwrap_or(meter.bar());
        shared.push(meter.clone());
        uncounted.push(val(*m, "irregular") == Some("1"));
        starts.push(at + len.clamp(Q / 16, LONGEST_BAR));
    }
    while starts.len() <= count {
        starts.push(starts.last().unwrap() + meter.bar());
        shared.push(meter.clone());
    }
    s.end = *starts.last().unwrap();

    let mut jumps: Vec<(T, Sign)> = vec![];
    let mut keyed: Option<i32> = None;
    let mut next_staff = 0;
    for (pi, p) in score
        .children()
        .filter(|n| n.has_tag_name("Part"))
        .enumerate()
    {
        let defs: Vec<El> = p.children().filter(|n| n.has_tag_name("Staff")).collect();
        let mut part = player(pi as u32 + 1, p);
        let struck = part.clefs[0] == Clef::Percussion;
        let drums = drum_map(p);
        let mut pedals: Vec<(T, bool)> = vec![];
        // Lines are found by the staff a note is seen on, the staff it belongs to and its voice there.
        let mut found: BTreeMap<(u8, bool, u8, u8), Voice> = BTreeMap::new();
        let mut slurs: Vec<(Place2, Place2)> = vec![];
        let mut held: Vec<Art1> = vec![];
        for no in 0..defs.len().max(1) {
            let Some(st) = staves.get(next_staff) else {
                break;
            };
            next_staff += 1;
            let global = next_staff - 1;
            let mut numbered = Numbered::default();
            let mut own = Meter { num: 4, den: 4 };
            let list: Vec<Bar1> = st
                .children()
                .filter(real_bar)
                .enumerate()
                .map(|(i, el)| Bar1 {
                    el,
                    start: starts[i],
                    len: starts[i + 1] - starts[i],
                })
                .collect();
            for (mi, bar) in list.iter().enumerate() {
                let b = bar.el;
                if global == 0 {
                    signs_of(&mut s, &mut jumps, b, bar, &mut skip);
                }
                // The meter this staff reads, and how much its notes are stretched to fit.
                if let Some(t) = b.descendants().find(|n| n.has_tag_name("TimeSig")) {
                    if let (Some(n @ 1..=64), Some(d @ (1 | 2 | 4 | 8 | 16 | 32))) =
                        (num(t, "sigN"), num(t, "sigD"))
                    {
                        own = Meter {
                            num: n as u8,
                            den: d as u8,
                        };
                        if own != shared[mi] || !part.meters.is_empty() {
                            part.meters.insert(bar.start, own.clone());
                        }
                    }
                }
                let ratio = if own != shared[mi] {
                    (shared[mi].bar(), own.bar())
                } else {
                    (1, 1)
                };
                // Version 2 has no voices of its own: each note says which one it is in.
                let voices: Vec<El> = if old {
                    vec![b]
                } else {
                    b.children().filter(|n| n.has_tag_name("voice")).collect()
                };
                for (vi, v) in voices.iter().enumerate() {
                    let mut w = Walk {
                        s: &mut s,
                        part: &mut part,
                        found: &mut found,
                        slurs: &mut slurs,
                        held: &mut held,
                        pedals: &mut pedals,
                        keyed: &mut keyed,
                        jumps: &mut jumps,
                        skip: &mut skip,
                        starts: &starts,
                        drums: &drums,
                        first: global == 0,
                        no: no as u8,
                        global,
                        voice: vi as u8,
                        ratio,
                        mi,
                        at: bar.start,
                        tuplets: vec![],
                        grace: vec![],
                        old: old.then_some(&mut numbered),
                    };
                    w.voice(*v);
                }
            }
        }
        lines(&mut part, found, slurs, held, &mut skip);
        // Notes under an octave line are stored as they look, not as they sound.
        for (&a, ms) in &part.marks {
            for m in ms {
                let Mark::Octave { staff, shift, end } = m else {
                    continue;
                };
                for (_, v) in part.voices.iter_mut().filter(|v| v.0 .0 == *staff) {
                    for (_, e) in v.events.range_mut(a..*end) {
                        e.notes.iter_mut().for_each(|n| n.pitch.oct += shift);
                        let small = e.grace.iter_mut().flat_map(|g| &mut g.notes);
                        small.for_each(|p| p.oct += shift);
                    }
                }
            }
        }
        if struck {
            // The importer's finishing step decides whether this is one drum or a set.
            part.clefs.truncate(1);
        }
        finish_part(&mut part, struck, pedals, s.end, &mut skip);
        part.marks.retain(|t, _| *t < *starts.last().unwrap());
        s.parts.push(part);
    }
    if s.parts.is_empty() {
        return Err("there are no instruments in this file".into());
    }
    finish_score(&mut s, &starts, &uncounted, jumps);
    only_real_pairs(&mut s, &mut rep);
    let end = s.end;
    s.chords.retain(|t, _| *t < end);
    s.tempos.retain(|t, _| *t < end);
    s.rehearsal.retain(|t, _| *t < end);
    crate::file::validate(&s)?;
    Ok((s, rep))
}
/// Bars that only stand for several bars of rest are written as well as the bars themselves.
fn real_bar(n: &El) -> bool {
    n.has_tag_name("Measure") && kid(*n, "multiMeasureRest").is_none()
}
fn titles(s: &mut Score, score: El, first: El) {
    let meta = |k: &str| {
        score
            .children()
            .filter(|n| n.has_tag_name("metaTag") && n.attribute("name") == Some(k))
            .find_map(|n| n.text().map(|t| t.trim().to_string()))
            .unwrap_or_default()
    };
    let framed = |style: &str| {
        first
            .children()
            .filter(|n| n.has_tag_name("VBox"))
            .flat_map(|b| {
                b.children()
                    .filter(|n| n.has_tag_name("Text"))
                    .collect::<Vec<_>>()
            })
            .find(|t| val(*t, "style").is_some_and(|x| x.eq_ignore_ascii_case(style)))
            .map(text_of)
            .unwrap_or_default()
    };
    let either = |a: String, b: String| if a.is_empty() { b } else { a };
    s.title = either(framed("title"), meta("workTitle"));
    s.composer = either(framed("composer"), meta("composer"));
}
fn player(id: u32, p: El) -> Part {
    let ins = kid(p, "Instrument");
    let named = |t: &str| {
        ins.and_then(|i| kid(i, t))
            .map(words)
            .filter(|x| !x.is_empty())
    };
    let name = named("longName")
        .or_else(|| val(p, "trackName").map(String::from))
        .or_else(|| named("trackName"))
        .unwrap_or_default();
    let known = instruments::make(id, &name)
        .or_else(|| named("trackName").and_then(|n| instruments::make(id, &n)));
    let mut part = known.unwrap_or(Part {
        id,
        name: name.clone(),
        short: String::new(),
        family: String::new(),
        program: 0,
        clefs: vec![],
        transpose: Interval::default(),
        range: (0, 127),
        voices: BTreeMap::new(),
        marks: BTreeMap::new(),
        clef_changes: BTreeMap::new(),
        meters: BTreeMap::new(),
    });
    part.name = name;
    if let Some(x) = named("shortName") {
        part.short = x;
    }
    part.transpose = Interval::default();
    if let Some(i) = ins {
        let n = |t| num(i, t).unwrap_or(0).clamp(-48, 48) as i32;
        part.transpose = Interval {
            steps: n("transposeDiatonic"),
            semis: n("transposeChromatic"),
        };
        if let Some((a, b)) = num(i, "minPitchP").zip(num(i, "maxPitchP")) {
            let (a, b) = (a.clamp(0, 127) as i32, b.clamp(0, 127) as i32);
            if a < b {
                part.range = (a, b);
            }
        }
        let program = i
            .descendants()
            .find(|n| n.has_tag_name("program"))
            .and_then(|n| n.attribute("value")?.parse::<u8>().ok());
        if let Some(g) = program {
            part.program = g.min(127);
        }
    }
    part.clefs = p
        .children()
        .filter(|n| n.has_tag_name("Staff"))
        .map(|st| {
            let drums =
                kid(st, "StaffType").and_then(|t| t.attribute("group")) == Some("percussion");
            if drums {
                return Clef::Percussion;
            }
            val(st, "defaultTransposingClef")
                .or_else(|| val(st, "defaultClef"))
                .and_then(clef)
                .unwrap_or(Clef::Treble)
        })
        .collect();
    if part.clefs.is_empty() {
        part.clefs.push(Clef::Treble);
    }
    let same = instruments::ALL
        .iter()
        .find(|r| r.3 == part.program && !part.unpitched());
    if part.family.is_empty() {
        part.family = same.map_or("Other", |r| r.2).into();
    }
    part
}
/// Where each drum is written: its key, and the place on the staff.
fn drum_map(p: El) -> BTreeMap<i64, Pitch> {
    p.descendants()
        .filter(|n| n.has_tag_name("Drum"))
        .filter_map(|d| {
            let key = d.attribute("pitch")?.parse().ok()?;
            // Lines and spaces are counted down from the top line.
            let dia = 38 - num(d, "line")?.clamp(-20, 20);
            Some((key, Pitch::new((dia % 7) as u8, 0, (dia / 7) as i8)))
        })
        .collect()
}
fn signs_of(
    s: &mut Score,
    jumps: &mut Vec<(T, Sign)>,
    b: El,
    bar: &Bar1,
    skip: &mut impl FnMut(&str),
) {
    let mut line = |t: T, x: Barline| {
        let x = match s.barlines.get(&t) {
            Some(o) if o.ends() && x.starts() || o.starts() && x.ends() => Barline::RepeatBoth,
            Some(o) if *o != Barline::Double && x == Barline::Double => *o,
            _ => x,
        };
        s.barlines.insert(t, x);
    };
    let end = bar.start + bar.len;
    for n in b.children().filter(|n| n.is_element()) {
        match n.tag_name().name() {
            "startRepeat" => line(bar.start, Barline::RepeatStart),
            "endRepeat" => line(end, Barline::RepeatEnd),
            "Marker" => {
                let k = val(n, "markerType")
                    .or(val(n, "label"))
                    .unwrap_or("")
                    .to_lowercase();
                match k.as_str() {
                    "segno" | "varsegno" => jumps.push((bar.start, Sign::Segno)),
                    "coda" if text_of(n).to_lowercase().contains("to") => {
                        jumps.push((end, Sign::ToCoda))
                    }
                    "tocoda" | "tocodasym" | "dacoda" | "dadblcoda" => {
                        jumps.push((end, Sign::ToCoda))
                    }
                    // Labels name what a jump looks for: the first sign is "coda" and the place to go on "codab".
                    "coda" if kid(n, "label").is_some_and(|l| l.text() == Some("coda")) => {
                        jumps.push((bar.start, Sign::Coda))
                    }
                    "codab" | "varcoda" | "coda" => jumps.push((bar.start, Sign::Coda)),
                    "fine" => jumps.push((end, Sign::Fine)),
                    _ => match Sign::read(&text_of(n)) {
                        Some(k) => jumps.push((if k.at_start() { bar.start } else { end }, k)),
                        None => skip("unusual sign for jumping"),
                    },
                }
            }
            "Jump" => {
                let until = match val(n, "playUntil") {
                    Some("fine") => Until::Fine,
                    Some(x) if x.contains("coda") => Until::Coda,
                    _ if val(n, "continueAt").is_some_and(|x| !x.is_empty()) => Until::Coda,
                    _ => Until::End,
                };
                match val(n, "jumpTo") {
                    Some("start") => jumps.push((end, Sign::DaCapo(until))),
                    Some(x) if x.to_lowercase().contains("segno") => {
                        jumps.push((end, Sign::DalSegno(until)))
                    }
                    _ => skip("unusual jump"),
                }
            }
            _ => {}
        }
    }
}
type Key2 = (u8, bool, u8, u8);
/// A place in the file's own terms: staff, voice, time, and which grace note if one.
type Place2 = (u8, u8, T, Option<usize>);
/// A sign that belongs to whatever note is at that place: staff, voice, time, and whether it is the note before.
type Art1 = (u8, u8, T, bool, Art);

/// Version 2 only: lines and slurs are numbered, and a later element with the same number ends them.
#[derive(Default)]
struct Numbered<'a, 'i> {
    /// Ratio and unit of each tuplet; its notes name it.
    tuplets: BTreeMap<String, (T, T, T)>,
    slurs: BTreeMap<String, Place2>,
    lines: BTreeMap<String, (T, El<'a, 'i>)>,
    /// The tuplet that is open.
    now: Option<String>,
}
struct Walk<'x, 'a, 'i, F: FnMut(&str)> {
    s: &'x mut Score,
    part: &'x mut Part,
    found: &'x mut BTreeMap<Key2, Voice>,
    slurs: &'x mut Vec<(Place2, Place2)>,
    held: &'x mut Vec<Art1>,
    pedals: &'x mut Vec<(T, bool)>,
    /// How many fifths off the staff was that the keys were read from.
    keyed: &'x mut Option<i32>,
    jumps: &'x mut Vec<(T, Sign)>,
    skip: &'x mut F,
    starts: &'x [T],
    drums: &'x BTreeMap<i64, Pitch>,
    first: bool,
    no: u8,
    global: usize,
    voice: u8,
    ratio: (T, T),
    mi: usize,
    at: T,
    /// Where each open tuplet began, its ratio, its length and how much of it has been written, unscaled.
    tuplets: Vec<(T, T, T, T, T)>,
    /// Small notes waiting for their main note, and whether they are played after it.
    grace: Vec<(bool, Grace)>,
    old: Option<&'x mut Numbered<'a, 'i>>,
}
impl<'a, 'i, F: FnMut(&str)> Walk<'_, 'a, 'i, F> {
    fn mark(&mut self, t: T, m: Mark) {
        self.part.marks.entry(t).or_default().push(m);
    }
    fn say(&mut self, t: T, w: String) {
        if !w.is_empty() {
            self.mark(t, Mark::Text(w));
        }
    }
    /// Move on by a written length.
    fn step(&mut self, len: T) {
        if let Some(t) = self.tuplets.last_mut() {
            t.4 += len;
            let (from, normal, actual, _, done) = *t;
            self.at = from + done * normal / actual;
        } else {
            self.at += len * self.ratio.0 / self.ratio.1;
        }
    }
    fn len(&self, n: El) -> T {
        let named = val(n, "durationType").unwrap_or("quarter");
        if let Some(d) = val(n, "duration").and_then(fraction) {
            return d.clamp(0, LONGEST_BAR);
        }
        if named == "measure" {
            let len = self.starts[self.mi + 1] - self.starts[self.mi];
            return len * self.ratio.1 / self.ratio.0;
        }
        let base = value(named).map_or(Q, |x| x.0);
        let dots = num(n, "dots").unwrap_or(0).clamp(0, 4);
        2 * base - (base >> dots)
    }
    /// Where a line that starts here ends.
    fn target(&self, sp: El) -> Option<(T, Option<usize>, i64, i64)> {
        let next = kid(sp, "next")?;
        let l = kid(next, "location").unwrap_or(next);
        let m = num(l, "measures").unwrap_or(0);
        let bar = usize::try_from(self.mi as i64 + m).ok()?;
        let base = *self.starts.get(bar)?;
        let f = val(l, "fractions").and_then(fraction).unwrap_or(0);
        let t = base + (self.at - self.starts[self.mi]) + f;
        let end = *self.starts.last().unwrap();
        let grace = num(l, "grace").and_then(|g| usize::try_from(g).ok());
        Some((
            t.clamp(0, end),
            grace,
            num(l, "staves").unwrap_or(0),
            num(l, "voices").unwrap_or(0),
        ))
    }
    fn voice(&mut self, v: El<'a, 'i>) {
        for n in v.children().filter(|n| n.is_element()) {
            let t = self.at;
            if self.old.is_some() && matches!(n.tag_name().name(), "Chord" | "Rest") {
                // The track counts four voices to a staff through the whole score.
                let k = num(n, "track").map_or(0, |k| k - self.global as i64 * 4);
                self.voice = k.clamp(0, 3) as u8;
                self.enter(n);
            }
            match n.tag_name().name() {
                "location" => {
                    let f = val(n, "fractions").and_then(fraction).unwrap_or(0);
                    self.at = (self.at + f).max(0);
                }
                "tick" => {
                    if let Some(k) = n.text().and_then(|x| x.trim().parse::<i64>().ok()) {
                        self.at = k.clamp(0, 1 << 32) * Q / 480;
                        self.tuplets.clear();
                    }
                }
                "Chord" => self.chord(n),
                "Rest" => {
                    for sp in n.children().filter(|c| c.has_tag_name("Spanner")) {
                        if kid(sp, "next").is_some() {
                            (self.skip)("slur from a rest");
                        }
                    }
                    for _ in std::mem::take(&mut self.grace) {
                        (self.skip)("grace note before a rest");
                    }
                    let d = self.len(n);
                    self.step(d);
                }
                "Tuplet" => self.tuplet(n),
                "endTuplet" => {
                    if let Some((from, _, _, len, _)) = self.tuplets.pop() {
                        // Its whole length counts for whatever is around it.
                        match self.tuplets.last() {
                            Some(u) => self.step(len * u.2 / u.1),
                            None => self.at = from + len,
                        }
                    }
                }
                "Clef" => {
                    let name = val(n, "transposingClefType")
                        .or(val(n, "concertClefType"))
                        .unwrap_or("G");
                    let c = clef(name).unwrap_or_else(|| {
                        (self.skip)("unusual clef");
                        if name.starts_with('F') {
                            Clef::Bass
                        } else {
                            Clef::Treble
                        }
                    });
                    if t == 0 {
                        if self.part.clefs[0] != Clef::Percussion {
                            self.part.clefs[self.no as usize] = c;
                        }
                    } else {
                        let no = self.no;
                        let v = self.part.clef_changes.entry(t).or_default();
                        v.retain(|c| c.0 != no);
                        v.push((no, c));
                    }
                }
                "KeySig" => {
                    let off = self.part.transpose.fifths();
                    let k = num(n, "concertKey")
                        .map(|k| k as i32)
                        .or_else(|| num(n, "accidental").map(|k| k as i32 + off));
                    let Some(k) = k.filter(|_| !self.part.unpitched()) else {
                        if kid(n, "custom").is_some() {
                            (self.skip)("unusual key");
                        }
                        continue;
                    };
                    // One staff speaks for all: the first that has a key.
                    let me = self.global as i32;
                    if *self.keyed.get_or_insert(me) == me {
                        let k = if k > 7 {
                            k - 12
                        } else if k < -7 {
                            k + 12
                        } else {
                            k
                        };
                        self.s.keys.insert(t, k.clamp(-7, 7) as i8);
                    }
                }
                "Tempo" => {
                    if let Some(q) = val(n, "tempo").and_then(|x| x.parse::<f64>().ok()) {
                        let q = (q * 60.0).round().clamp(10.0, 400.0);
                        self.s.tempos.insert(t, q as u32);
                    }
                    if !hidden(n) {
                        let w = text_of(n);
                        let w = w.split('=').next().unwrap_or("").trim().to_string();
                        self.say(t, w.trim_end_matches(['♩', ' ', '(']).to_string());
                    }
                }
                "RehearsalMark" => {
                    self.s.rehearsal.entry(t).or_insert_with(|| text_of(n));
                }
                "StaffText" | "SystemText" | "Expression" | "PlayTechAnnotation" => {
                    let (w, sign) = kid(n, "text").map(parts_of).unwrap_or_default();
                    if hidden(n) {
                        (self.skip)("hidden words");
                    } else if let Some(k) = Sign::read(&w) {
                        self.jumps.push((t, k));
                    } else {
                        if !sign.is_empty() {
                            self.mark(t, Mark::Dynamic(sign));
                        }
                        self.say(t, w);
                    }
                }
                "Dynamic" => {
                    if hidden(n) {
                        (self.skip)("hidden dynamic");
                        continue;
                    }
                    let sub = val(n, "subtype").unwrap_or("");
                    let plain = |x: &str| !x.is_empty() && x.chars().all(|c| "pmfsrzn".contains(c));
                    if plain(sub) {
                        self.mark(t, Mark::Dynamic(sub.into()));
                    } else {
                        // A sign with words around it.
                        let (w, sign) = kid(n, "text").map(parts_of).unwrap_or_default();
                        if !sign.is_empty() {
                            self.mark(t, Mark::Dynamic(sign));
                        }
                        self.say(t, w);
                    }
                }
                "Harmony" => {
                    let get = |k: &str| {
                        n.descendants()
                            .find(|c| c.has_tag_name(k))
                            .and_then(|c| c.text())
                            .map(|x| x.trim().to_string())
                    };
                    let note = |k: &str| {
                        let f = get(k)?.parse::<i64>().ok()?;
                        let x = spelled(f, 60).name();
                        Some(x.trim_end_matches(|c: char| c.is_ascii_digit()).to_string())
                    };
                    let Some(r) = note("root") else {
                        (self.skip)("unusual chord name");
                        continue;
                    };
                    let b = note("base")
                        .or(note("bass"))
                        .map_or(String::new(), |b| format!("/{b}"));
                    self.s
                        .chords
                        .insert(t, format!("{r}{}{b}", get("name").unwrap_or_default()));
                }
                "Fermata" => self
                    .held
                    .push((self.no, self.voice, t, false, Art::Fermata)),
                "Breath" => {
                    let k = val(n, "symbol").or(val(n, "subtype")).unwrap_or("");
                    let a = if k.to_lowercase().contains("caesura") || matches!(k, "3" | "4") {
                        Art::Caesura
                    } else {
                        Art::Breath
                    };
                    self.held.push((self.no, self.voice, t, true, a));
                }
                "BarLine" => {
                    let k = val(n, "subtype").unwrap_or("");
                    let edge = self.starts.binary_search(&t).is_ok();
                    match k {
                        "double" if edge => {
                            self.s.barlines.entry(t).or_insert(Barline::Double);
                        }
                        "dashed" | "dotted" if self.first => (self.skip)("dashed barline"),
                        "double" if self.first => (self.skip)("barline inside a bar"),
                        _ => {}
                    }
                }
                "Spanner" => self.line(n),
                "FiguredBass" => (self.skip)("figured bass"),
                "FretDiagram" => (self.skip)("chord diagram"),
                "Image" => (self.skip)("picture"),
                "TremoloBar" => (self.skip)("tremolo bar"),
                "HairPin" | "Volta" | "Ottava" | "Pedal" | "TextLine" | "Trill" => {
                    if let Some((o, id)) = self.old.as_mut().zip(n.attribute("id")) {
                        o.lines.insert(id.into(), (t, n));
                    }
                }
                "endSpanner" => {
                    let line = self
                        .old
                        .as_mut()
                        .zip(n.attribute("id"))
                        .and_then(|(o, id)| o.lines.remove(id));
                    if let Some((from, d)) = line {
                        self.line_to(d.tag_name().name(), d, from, t);
                    }
                }
                _ => {}
            }
        }
    }
    fn tuplet(&mut self, n: El) {
        let (a, b) = (
            num(n, "actualNotes").unwrap_or(3).clamp(1, 255),
            num(n, "normalNotes").unwrap_or(2).clamp(1, 255),
        );
        let base = val(n, "baseNote").and_then(value).map_or(Q / 2, |x| x.0);
        let dots = num(n, "baseDots").unwrap_or(0).clamp(0, 4);
        let base = 2 * base - (base >> dots);
        if let Some(o) = &mut self.old {
            // Its notes come later and name it.
            if let Some(id) = n.attribute("id") {
                o.tuplets.insert(id.into(), (a, b, base));
            }
            return;
        }
        let (num, den) = match self.tuplets.last() {
            Some(t) => (t.1, t.2),
            None => self.ratio,
        };
        // Written length, then real length.
        let len = b * base * num / den;
        if self.tuplets.is_empty() {
            self.group(a, b, len);
        } else {
            (self.skip)("tuplet inside a tuplet");
        }
        self.tuplets.push((self.at, b * num, a * den, len, 0));
    }
    fn group(&mut self, a: i64, b: i64, len: T) {
        // On the staff its first note is seen on; settled when the lines are.
        let key = (self.no, false, self.no, self.voice);
        self.found.entry(key).or_default().tuplets.insert(
            self.at,
            Tuplet {
                actual: a as u8,
                normal: b as u8,
                dur: len,
            },
        );
    }
    /// Version 2: the note names the tuplet it is in, if any.
    fn enter(&mut self, n: El) {
        let Some(o) = &mut self.old else { return };
        let id = val(n, "Tuplet").map(String::from);
        if id == o.now && !self.tuplets.is_empty() {
            return;
        }
        if let Some((from, _, _, len, _)) = self.tuplets.pop() {
            self.at = self.at.max(from + len);
        }
        o.now = id;
        let found = o.now.as_ref().and_then(|i| o.tuplets.get(i)).copied();
        if let Some((a, b, base)) = found {
            let len = b * base * self.ratio.0 / self.ratio.1;
            self.group(a, b, len);
            let (num, den) = self.ratio;
            self.tuplets.push((self.at, b * num, a * den, len, 0));
        }
    }
    fn chord(&mut self, n: El) {
        let t = self.at;
        const SMALL: [&str; 9] = [
            "acciaccatura",
            "appoggiatura",
            "grace4",
            "grace16",
            "grace32",
            "grace8after",
            "grace16after",
            "grace32after",
            "grace8",
        ];
        let small = n
            .children()
            .find(|c| SMALL.contains(&c.tag_name().name()))
            .map(|c| c.tag_name().name());
        let up = num(n, "staffMove").or(num(n, "move")).unwrap_or(0);
        let seen = (self.no as i64 + up).clamp(0, self.part.clefs.len() as i64 - 1) as u8;
        let key = (seen, seen != self.no, self.no, self.voice);
        let mut notes: Vec<Note> = vec![];
        let mut silent = true;
        for x in n.children().filter(|c| c.has_tag_name("Note")) {
            let Some(k) = num(x, "pitch").filter(|k| (0..128).contains(k)) else {
                continue;
            };
            silent &= val(x, "play") == Some("0");
            let struck = self.part.unpitched();
            let pitch = if struck {
                let usual = || instruments::drum_place(k as u8);
                self.drums.get(&k).copied().unwrap_or_else(usual)
            } else {
                match num(x, "tpc") {
                    Some(f) => spelled(f, k),
                    None => crate::midi_in::spell(self.s.key_at(t), k as i32),
                }
            };
            let mut tie = self.old.is_some() && kid(x, "Tie").is_some();
            for c in x.children().filter(|c| c.is_element()) {
                match (c.tag_name().name(), c.attribute("type")) {
                    ("Spanner", Some("Tie")) => {
                        tie |= kid(c, "next").is_some();
                    }
                    ("Spanner", Some(k)) if kid(c, "next").is_some() => (self.skip)(match k {
                        "Glissando" => "glissando",
                        _ => "line between notes",
                    }),
                    ("Fingering", _) => (self.skip)("fingering"),
                    ("Bend", _) => (self.skip)("bend"),
                    ("head", _) if !struck => (self.skip)("unusual notehead"),
                    ("Symbol", _) => (self.skip)("extra symbol"),
                    _ => {}
                }
            }
            if !notes.iter().any(|y| y.pitch == pitch) {
                notes.push(Note {
                    pitch,
                    tie,
                    drum: if struck { k as u8 } else { 0 },
                });
            }
        }
        notes.sort_by_key(|n| (n.pitch.dia(), n.pitch.alter));
        // Slurs, from each to the place it ends.
        let me = small.map(|_| self.grace.len());
        for sp in n.children().filter(|c| c.has_tag_name("Spanner")) {
            if sp.attribute("type") != Some("Slur") {
                if kid(sp, "next").is_some() {
                    (self.skip)("line between notes");
                }
                continue;
            }
            if let Some((z, g, st, v)) = self.target(sp) {
                let to = (self.no as i64 + st, self.voice as i64 + v);
                if let (Ok(a), Ok(b)) = (u8::try_from(to.0), u8::try_from(to.1)) {
                    self.slurs
                        .push(((self.no, self.voice, t, me), (a, b, z, g)));
                }
            }
        }
        if let Some(o) = &mut self.old {
            for sl in n.children().filter(|c| c.has_tag_name("Slur")) {
                let here = (self.no, self.voice, t, me);
                let Some(id) = sl.attribute("id") else {
                    continue;
                };
                if sl.attribute("type") == Some("start") {
                    o.slurs.insert(id.into(), here);
                } else if let Some(a) = o.slurs.remove(id) {
                    self.slurs.push((a, here));
                }
            }
        }
        if small.is_some() {
            if notes.is_empty() {
                return;
            }
            let value = val(n, "durationType").and_then(value).map_or(8, |x| x.1);
            self.grace.push((
                small.is_some_and(|x| x.ends_with("after")),
                Grace {
                    notes: notes.iter().map(|n| n.pitch).collect(),
                    value: value.max(4),
                    slash: small == Some("acciaccatura"),
                    slur: false,
                    slur_end: false,
                    slur_on: false,
                },
            ));
            return;
        }
        let len = self.len(n);
        let lyrics = self.lyrics(n);
        self.step(len);
        let dur = self.at - t;
        if notes.is_empty() || dur <= 0 {
            return;
        }
        let mut e = Event {
            dur,
            notes,
            lyrics,
            cue: silent && num(n, "small") == Some(1),
            ..Default::default()
        };
        for c in n.children().filter(|c| c.is_element()) {
            match c.tag_name().name() {
                "Articulation" | "Ornament" => {
                    let k = val(c, "subtype").unwrap_or("");
                    match arts(k) {
                        Some(v) => {
                            for a in v {
                                if !e.arts.contains(&a) {
                                    e.arts.push(a);
                                }
                            }
                        }
                        None if k.starts_with("strings") => (self.skip)("bowing"),
                        None => (self.skip)("unusual articulation"),
                    }
                }
                "Arpeggio" => e.arts.push(Art::Arpeggio),
                "Tremolo" | "TremoloSingleChord" | "TremoloTwoChord" => {
                    let k = val(c, "subtype").unwrap_or("r8");
                    let strokes = match k.trim_start_matches(['r', 'c']) {
                        "8" => 1,
                        "16" => 2,
                        "64" => 4,
                        _ => 3,
                    };
                    if k.starts_with('c') {
                        e.pair = strokes;
                    } else {
                        e.tremolo = strokes;
                    }
                }
                "ChordLine" => (self.skip)("fall or slide"),
                _ => {}
            }
        }
        let grace = std::mem::take(&mut self.grace);
        let v = self.found.entry(key).or_default();
        if v.events
            .range(..t)
            .next_back()
            .is_some_and(|(a, e)| a + e.dur > t)
            || v.events.contains_key(&t)
        {
            (self.skip)("overlapping note in one voice");
            return;
        }
        e.grace = grace
            .into_iter()
            .map(|(after, mut g)| {
                if after {
                    g.value += LATER;
                }
                g
            })
            .collect();
        v.events.insert(t, e);
    }
    fn lyrics(&mut self, n: El) -> Vec<Lyric> {
        n.children()
            .filter(|c| c.has_tag_name("Lyrics"))
            .filter_map(|l| {
                let text = text_of(l).trim().to_string();
                (!text.is_empty()).then(|| Lyric {
                    verse: num(l, "no").unwrap_or(0).clamp(0, 98) as u8 + 1,
                    text,
                    hyphen: matches!(val(l, "syllabic"), Some("begin" | "middle")),
                })
            })
            .collect()
    }
    fn line(&mut self, n: El) {
        let Some(k) = n.attribute("type") else { return };
        if kid(n, "next").is_none() {
            return;
        }
        if let Some(((z, ..), d)) = self.target(n).zip(kid(n, k)) {
            self.line_to(k, d, self.at, z);
        }
    }
    fn line_to(&mut self, k: &str, d: El, t: T, z: T) {
        if hidden(d) && k != "HairPin" {
            (self.skip)("hidden line");
            return;
        }
        let begin = kid(d, "beginText").map(words).unwrap_or_default();
        match k {
            "HairPin" => {
                let sub = num(d, "subtype").unwrap_or(0);
                let grow = sub % 2 == 0;
                if sub >= 2 && val(d, "lineVisible") == Some("0") {
                    let w = if grow { "cresc." } else { "dim." };
                    self.say(t, if begin.is_empty() { w.into() } else { begin });
                } else if z > t {
                    if sub < 2 || crate::signs::swell(&begin).is_none() {
                        self.say(t, begin);
                    }
                    self.mark(
                        t,
                        Mark::Hairpin {
                            grow,
                            end: z,
                            words: sub >= 2,
                        },
                    );
                }
            }
            "Pedal" => {
                self.pedals.push((t, true));
                self.pedals.push((z, false));
            }
            "Ottava" => {
                let shift = match val(d, "subtype").unwrap_or("8va") {
                    "8va" | "0" => 1,
                    "8vb" | "1" => -1,
                    "15ma" | "2" => 2,
                    "15mb" | "3" => -2,
                    "22ma" | "4" => 3,
                    "22mb" | "5" => -3,
                    _ => {
                        (self.skip)("unusual octave line");
                        return;
                    }
                };
                if z > t {
                    let staff = self.no;
                    self.mark(
                        t,
                        Mark::Octave {
                            staff,
                            shift,
                            end: z,
                        },
                    );
                }
            }
            "Volta" if self.first => {
                let numbers: Vec<u8> = val(d, "endings")
                    .unwrap_or("1")
                    .split(|c: char| !c.is_ascii_digit())
                    .filter_map(|x| x.parse().ok())
                    .filter(|x| *x > 0)
                    .collect();
                if z > t && !numbers.is_empty() {
                    let open = num(d, "endHookType").unwrap_or(0) == 0;
                    self.s.endings.insert(
                        t,
                        Ending {
                            end: z,
                            numbers,
                            open,
                        },
                    );
                }
            }
            "Volta" => {}
            "Trill" => {
                let a = match val(d, "subtype") {
                    None | Some("trill") => Art::Trill,
                    _ => Art::ShortTrill,
                };
                self.held.push((self.no, self.voice, t, false, a));
            }
            "TextLine" | "GradualTempoChange" => {
                if val(d, "lineVisible") != Some("0") {
                    (self.skip)("line after words");
                }
                self.say(t, begin);
            }
            _ => (self.skip)("unusual line"),
        }
    }
}
/// Added to the value of small notes played after their main note, until they are moved to the next one.
const LATER: u16 = 1 << 12;

/// Settle which line of its staff every voice becomes, and with that the slurs, grace notes and signs on it.
fn lines(
    part: &mut Part,
    found: BTreeMap<Key2, Voice>,
    slurs: Vec<(Place2, Place2)>,
    held: Vec<Art1>,
    skip: &mut impl FnMut(&str),
) {
    let mut groups: Vec<(u8, u8, T, Tuplet)> = vec![];
    let mut lane: BTreeMap<Key2, Lane> = BTreeMap::new();
    let mut voices: BTreeMap<Lane, Voice> = BTreeMap::new();
    let mut next = [0u8; 256];
    for (key, mut v) in found {
        let tuplets = std::mem::take(&mut v.tuplets);
        groups.extend(tuplets.into_iter().map(|(t, u)| (key.2, key.3, t, u)));
        if v.events.is_empty() {
            continue;
        }
        let l = (key.0, next[key.0 as usize]);
        next[key.0 as usize] += 1;
        lane.insert(key, l);
        voices.insert(l, v);
    }
    // All the lines one of the file's voices is spread over.
    let of = |st: u8, vo: u8| -> Vec<Lane> {
        lane.iter()
            .filter(|(k, _)| k.2 == st && k.3 == vo)
            .map(|(_, l)| *l)
            .collect()
    };
    for (st, vo, t, u) in groups {
        for l in of(st, vo) {
            let v = voices.get_mut(&l).unwrap();
            if v.events.range(t..t + u.dur).next().is_some() {
                v.tuplets.insert(t, u);
            }
        }
    }
    let at = |voices: &BTreeMap<Lane, Voice>, st: u8, vo: u8, t: T| {
        of(st, vo)
            .into_iter()
            .find(|l| voices[l].events.contains_key(&t))
    };
    for (st, vo, t, before, a) in held {
        let spot = if before {
            of(st, vo)
                .into_iter()
                .filter_map(|l| voices[&l].events.range(..t).next_back().map(|x| (*x.0, l)))
                .max()
                .map(|(t, l)| (l, t))
        } else {
            // Any voice will do for a sign over a rest in this one.
            at(&voices, st, vo, t)
                .or_else(|| (0..4).find_map(|v| at(&voices, st, v, t)))
                .map(|l| (l, t))
        };
        match spot {
            Some((l, t)) => {
                let e = voices.get_mut(&l).unwrap().events.get_mut(&t).unwrap();
                if !e.arts.contains(&a) {
                    e.arts.push(a);
                }
            }
            None => skip("sign over a rest"),
        }
    }
    // Small notes written after a note come before the one that follows. Remember where each went.
    let mut moved: BTreeMap<(Lane, T, usize), (T, usize)> = BTreeMap::new();
    for (l, v) in &mut voices {
        let times: Vec<T> = v.events.keys().copied().collect();
        let mut carried: Vec<(T, usize, Grace)> = vec![];
        for t in times {
            let e = v.events.get_mut(&t).unwrap();
            let own = std::mem::take(&mut e.grace);
            for (from, k, g) in carried.drain(..) {
                moved.insert((*l, from, k), (t, e.grace.len()));
                e.grace.push(g);
            }
            for (k, mut g) in own.into_iter().enumerate() {
                if g.value >= LATER {
                    g.value -= LATER;
                    carried.push((t, k, g));
                } else {
                    moved.insert((*l, t, k), (t, e.grace.len()));
                    e.grace.push(g);
                }
            }
        }
        carried.iter().for_each(|_| skip("grace note at the end"));
    }
    for ((s1, v1, t1, g1), (s2, v2, t2, g2)) in slurs {
        let place = |st: u8, vo: u8, t: T, g: Option<usize>| -> Option<Place> {
            let l = at(&voices, st, vo, t)?;
            match g {
                None => Some((l, t, None)),
                Some(g) => moved.get(&(l, t, g)).map(|(t, g)| (l, *t, Some(*g))),
            }
        };
        let (Some(a), Some(z)) = (place(s1, v1, t1, g1), place(s2, v2, t2, g2)) else {
            skip("slur to a rest");
            continue;
        };
        if a.0 != z.0 {
            skip("slur to another voice");
            continue;
        }
        if (a.1, a.2.unwrap_or(usize::MAX)) >= (z.1, z.2.unwrap_or(usize::MAX)) {
            continue;
        }
        let v = voices.get_mut(&a.0).unwrap();
        let near = a.1 == z.1;
        let e = v.events.get_mut(&a.1).unwrap();
        match a.2 {
            Some(g) if e.grace[g].slur || e.grace[g].slur_on => {
                skip("second slur on a small note");
                continue;
            }
            Some(g) if near => e.grace[g].slur = true,
            Some(g) => {
                e.grace[g].slur_on = true;
                e.slur_start += 1;
            }
            None => e.slur_start += 1,
        }
        let e = v.events.get_mut(&z.1).unwrap();
        match z.2 {
            Some(g) => e.grace[g].slur_end = true,
            None if near => {}
            None => e.slur_stop += 1,
        }
    }
    part.voices = voices;
}
/// Whether a file's first bytes look like one of these.
pub fn looks_like(b: &[u8]) -> bool {
    let start = &b[..b.len().min(1024)];
    start.windows(10).any(|w| w == b"<museScore")
}
