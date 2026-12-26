//! MusicXML 4 in and out. Import reports anything it could not keep, instead of dropping it quietly.
use crate::model::*;
use crate::notate::{self, Item};
use std::collections::BTreeMap;
use std::fmt::Write;

const TYPES: [&str; 8] = [
    "whole", "half", "quarter", "eighth", "16th", "32nd", "64th", "128th",
];
const STEPS: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn clef_xml(c: Clef) -> (&'static str, u8, i8) {
    match c {
        Clef::Treble => ("G", 2, 0),
        Clef::Treble8 => ("G", 2, -1),
        Clef::Bass => ("F", 4, 0),
        Clef::Alto => ("C", 3, 0),
        Clef::Tenor => ("C", 4, 0),
        Clef::Percussion => ("percussion", 3, 0),
    }
}
fn art_xml(a: Art) -> &'static str {
    match a {
        Art::Staccato => "staccato",
        Art::Tenuto => "tenuto",
        Art::Accent => "accent",
        Art::Marcato => "strong-accent",
        Art::Fermata => "fermata",
        Art::Trill => "trill-mark",
    }
}

pub fn export(s: &Score) -> String {
    let bars = s.bars();
    let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \"http://www.musicxml.org/dtds/partwise.dtd\">\n<score-partwise version=\"4.0\">\n");
    if !s.title.is_empty() {
        let _ = writeln!(o, "<work><work-title>{}</work-title></work>", esc(&s.title));
    }
    let _ = writeln!(o, "<identification>{}<encoding><software>Descant</software></encoding></identification>\n<part-list>", if s.composer.is_empty() { String::new() } else { format!("<creator type=\"composer\">{}</creator>", esc(&s.composer)) });
    for (i, p) in s.parts.iter().enumerate() {
        let ch = {
            let c = i % 15;
            if c >= 9 {
                c + 2
            } else {
                c + 1
            }
        };
        let _ = writeln!(o, "<score-part id=\"P{0}\"><part-name>{1}</part-name>{2}<score-instrument id=\"P{0}-I1\"><instrument-name>{1}</instrument-name></score-instrument><midi-instrument id=\"P{0}-I1\"><midi-channel>{3}</midi-channel><midi-program>{4}</midi-program></midi-instrument></score-part>", i + 1, esc(&p.name), if p.short.is_empty() { String::new() } else { format!("<part-abbreviation>{}</part-abbreviation>", esc(&p.short)) }, ch, p.program + 1);
    }
    o.push_str("</part-list>\n");
    for (i, p) in s.parts.iter().enumerate() {
        let _ = writeln!(o, "<part id=\"P{}\">", i + 1);
        part(&mut o, s, p, i == 0, &bars);
        o.push_str("</part>\n");
    }
    o.push_str("</score-partwise>\n");
    o
}
fn part(o: &mut String, s: &Score, p: &Part, first_part: bool, bars: &[Bar]) {
    let written = p.transpose.inverse();
    let lanes: Vec<(Lane, &Voice)> = p.voices.iter().map(|(l, v)| (*l, v)).collect();
    let mut notated: Vec<(Lane, Option<&Voice>, Vec<Vec<Item>>)> = lanes
        .iter()
        .map(|(l, v)| (*l, Some(*v), notate::voice(bars, v, l.1 == 0)))
        .collect();
    let empty = Voice::default();
    for st in 0..p.clefs.len() as u8 {
        if !notated.iter().any(|n| n.0 == (st, 0)) {
            notated.push(((st, 0), None, notate::voice(bars, &empty, true)));
        }
    }
    notated.sort_by_key(|n| n.0);
    let mut last_acc: Vec<BTreeMap<(usize, usize, usize), i8>> = Vec::with_capacity(bars.len());
    for (bi, b) in bars.iter().enumerate() {
        let mut m = BTreeMap::new();
        for st in 0..p.clefs.len() as u8 {
            let mut refs = vec![];
            let mut list = vec![];
            for (li, (l, v, it)) in notated.iter().enumerate() {
                if l.0 != st {
                    continue;
                }
                for (ii, x) in it[bi].iter().enumerate() {
                    if let (Some(ev), Some(v)) = (x.event, v) {
                        refs.push((li, ii));
                        list.push((x, pitches(v, ev, x, written)));
                    }
                }
            }
            let key = written_key(b.key, p);
            for (r, a) in refs.iter().zip(notate::accidentals(key, &list)) {
                for (k, a) in a.into_iter().enumerate() {
                    if let Some(a) = a {
                        m.insert((r.0, r.1, k), a);
                    }
                }
            }
        }
        last_acc.push(m);
    }
    for (bi, b) in bars.iter().enumerate() {
        let _ = writeln!(
            o,
            "<measure number=\"{}\"{}>",
            b.number,
            if b.pickup { " implicit=\"yes\"" } else { "" }
        );
        if s.barlines.get(&b.start) == Some(&Barline::RepeatStart) {
            o.push_str("<barline location=\"left\"><bar-style>heavy-light</bar-style><repeat direction=\"forward\"/></barline>");
        }
        let prev = bi.checked_sub(1).map(|i| &bars[i]);
        let (nk, nm) = (
            prev.map_or(true, |x| x.key != b.key),
            prev.map_or(true, |x| x.meter != b.meter),
        );
        if nk || nm {
            o.push_str("<attributes>");
            if bi == 0 {
                let _ = write!(o, "<divisions>{Q}</divisions>");
            }
            if nk {
                let _ = write!(o, "<key><fifths>{}</fifths></key>", written_key(b.key, p));
            }
            if nm {
                let _ = write!(
                    o,
                    "<time><beats>{}</beats><beat-type>{}</beat-type></time>",
                    b.meter.num, b.meter.den
                );
            }
            if bi == 0 {
                if p.clefs.len() > 1 {
                    let _ = write!(o, "<staves>{}</staves>", p.clefs.len());
                }
                for (n, c) in p.clefs.iter().enumerate() {
                    let (sg, l, oc) = clef_xml(*c);
                    let _ = write!(
                        o,
                        "<clef{}><sign>{sg}</sign><line>{l}</line>{}</clef>",
                        if p.clefs.len() > 1 {
                            format!(" number=\"{}\"", n + 1)
                        } else {
                            String::new()
                        },
                        if oc != 0 {
                            format!("<clef-octave-change>{oc}</clef-octave-change>")
                        } else {
                            String::new()
                        }
                    );
                }
                if p.transpose != Interval::default() {
                    let (oct, steps, semis) = (
                        p.transpose.steps / 7,
                        p.transpose.steps % 7,
                        p.transpose.semis - 12 * (p.transpose.steps / 7),
                    );
                    let _ = write!(o, "<transpose><diatonic>{steps}</diatonic><chromatic>{semis}</chromatic>{}</transpose>", if oct != 0 { format!("<octave-change>{oct}</octave-change>") } else { String::new() });
                }
            }
            o.push_str("</attributes>\n");
        }
        // Directions sit at their own positions, before the notes.
        let mut at = b.start;
        let mut go = |o: &mut String, t: T| {
            if t > at {
                let _ = write!(o, "<forward><duration>{}</duration></forward>", t - at);
            } else if t < at {
                let _ = write!(o, "<backup><duration>{}</duration></backup>", at - t);
            }
            at = t;
        };
        if first_part {
            for (&t, r) in s.rehearsal.range(b.start..b.end) {
                go(o, t);
                let _ = write!(o, "<direction placement=\"above\"><direction-type><rehearsal>{}</rehearsal></direction-type></direction>", esc(r));
            }
            for (&t, q) in s.tempos.range(b.start..b.end) {
                go(o, t);
                let _ = write!(o, "<direction placement=\"above\"><direction-type><metronome><beat-unit>quarter</beat-unit><per-minute>{q}</per-minute></metronome></direction-type><sound tempo=\"{q}\"/></direction>");
            }
            for (&t, c) in s.chords.range(b.start..b.end) {
                if let Some((r, q, bs)) = crate::harmony::parse(c) {
                    go(o, t);
                    let tag = |n: &str, p: Pitch| {
                        format!(
                            "<{n}><{n}-step>{}</{n}-step>{}</{n}>",
                            STEPS[p.step as usize],
                            if p.alter != 0 {
                                format!("<{n}-alter>{}</{n}-alter>", p.alter)
                            } else {
                                String::new()
                            }
                        )
                    };
                    let (r, bs) = (r.transpose(written), bs.map(|x| x.transpose(written)));
                    let _ = write!(
                        o,
                        "<harmony>{}<kind text=\"{}\">{}</kind>{}</harmony>",
                        tag("root", r),
                        esc(&q),
                        crate::harmony::kind(&q).0,
                        bs.map_or(String::new(), |x| tag("bass", x))
                    );
                }
            }
        }
        // Hairpin ends belong to the bar they fall in; an end on the barline closes in the bar before.
        let mut marks: Vec<(T, u8, String)> = vec![];
        for (&t, ms) in &p.marks {
            for m in ms {
                let here = t >= b.start && t < b.end;
                match m {
                    Mark::Dynamic(d) if here => {
                        const STD: [&str; 14] = [
                            "ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "fp", "sf", "sfz",
                            "fz", "rf", "rfz",
                        ];
                        let x = if STD.contains(&d.as_str()) {
                            format!("<{d}/>")
                        } else {
                            format!("<other-dynamics>{}</other-dynamics>", esc(d))
                        };
                        marks.push((t, 1, format!("<dynamics>{x}</dynamics>")));
                    }
                    Mark::Text(x) if here => {
                        marks.push((t, 1, format!("<words>{}</words>", esc(x))))
                    }
                    Mark::Hairpin { grow, end } => {
                        if here {
                            marks.push((
                                t,
                                2,
                                format!(
                                    "<wedge type=\"{}\"/>",
                                    if *grow { "crescendo" } else { "diminuendo" }
                                ),
                            ));
                        }
                        if *end > b.start && *end <= b.end {
                            marks.push((*end, 0, "<wedge type=\"stop\"/>".into()));
                        }
                    }
                    _ => {}
                }
            }
        }
        marks.sort();
        for (t, _, x) in marks {
            go(o, t);
            let _ = write!(o, "<direction placement=\"below\"><direction-type>{x}</direction-type><staff>1</staff></direction>");
        }
        for (li, (lane, v, items)) in notated.iter().enumerate() {
            let its = &items[bi];
            for (ii, it) in its.iter().enumerate() {
                go(o, it.t);
                note(o, p, *lane, *v, its, ii, written, &last_acc[bi], li);
                at_set(&mut go, it);
            }
        }
        go(o, b.end);
        let right = match s.barlines.get(&b.end) {
            Some(Barline::RepeatEnd) => Some(("light-heavy", "<repeat direction=\"backward\"/>")),
            Some(Barline::Double) => Some(("light-light", "")),
            _ if b.end >= s.end => Some(("light-heavy", "")),
            _ => None,
        };
        if let Some((st, r)) = right {
            let _ = write!(
                o,
                "<barline location=\"right\"><bar-style>{st}</bar-style>{r}</barline>"
            );
        }
        o.push_str("\n</measure>\n");
    }
}
/// After a note the cursor has moved on by itself; record that without writing anything.
fn at_set(go: &mut impl FnMut(&mut String, T), it: &Item) {
    let mut sink = String::new();
    go(&mut sink, it.t + it.dur);
}
pub fn written_key(k: i8, p: &Part) -> i8 {
    let mut f = k as i32 - p.transpose.fifths();
    while f > 7 {
        f -= 12
    }
    while f < -7 {
        f += 12
    }
    f as i8
}
/// Written pitches of an item, and whether each is tied from before.
pub fn pitches(v: &Voice, ev: T, it: &Item, written: Interval) -> Vec<(Pitch, bool)> {
    let prev = v
        .events
        .range(..ev)
        .next_back()
        .filter(|(t, e)| *t + e.dur == ev)
        .map(|x| x.1);
    v.events[&ev]
        .notes
        .iter()
        .map(|n| {
            (
                n.pitch.transpose(written),
                !it.first
                    || prev.is_some_and(|e| e.notes.iter().any(|x| x.tie && x.pitch == n.pitch)),
            )
        })
        .collect()
}
#[allow(clippy::too_many_arguments)]
fn note(
    o: &mut String,
    p: &Part,
    lane: Lane,
    v: Option<&Voice>,
    its: &[Item],
    ii: usize,
    written: Interval,
    acc: &BTreeMap<(usize, usize, usize), i8>,
    li: usize,
) {
    let it = &its[ii];
    let voice = lane.0 * 4 + lane.1 + 1;
    let ty = if it.base == 0 {
        "breve"
    } else {
        TYPES[it.base.trailing_zeros().min(7) as usize]
    };
    let tail = |o: &mut String| {
        if !it.full_bar {
            let _ = write!(o, "<type>{ty}</type>{}", "<dot/>".repeat(it.dots as usize));
        }
    };
    let tm = it.tuplet.map_or(String::new(), |(_, t)| format!("<time-modification><actual-notes>{}</actual-notes><normal-notes>{}</normal-notes></time-modification>", t.actual, t.normal));
    let staff = if p.clefs.len() > 1 {
        format!("<staff>{}</staff>", lane.0 + 1)
    } else {
        String::new()
    };
    let mut tup = String::new();
    if let Some((ts, t)) = it.tuplet {
        if it.t == ts {
            tup += "<tuplet type=\"start\"/>";
        }
        if it.t + it.dur >= ts + t.dur {
            tup += "<tuplet type=\"stop\"/>";
        }
    }
    let Some(ev) = it.event else {
        let _ = write!(
            o,
            "<note><rest{}/><duration>{}</duration><voice>{voice}</voice>",
            if it.full_bar { " measure=\"yes\"" } else { "" },
            it.dur
        );
        tail(o);
        let _ = write!(
            o,
            "{tm}{staff}{}</note>",
            if tup.is_empty() {
                String::new()
            } else {
                format!("<notations>{tup}</notations>")
            }
        );
        return;
    };
    let v = v.unwrap();
    let e = &v.events[&ev];
    for (k, (pt, tied)) in pitches(v, ev, it, written).into_iter().enumerate() {
        let on = it.cont || (e.notes[k].tie);
        o.push_str("<note>");
        if k > 0 {
            o.push_str("<chord/>");
        }
        let _ = write!(
            o,
            "<pitch><step>{}</step>{}<octave>{}</octave></pitch><duration>{}</duration>",
            STEPS[pt.step as usize],
            if pt.alter != 0 {
                format!("<alter>{}</alter>", pt.alter)
            } else {
                String::new()
            },
            pt.oct,
            it.dur
        );
        if tied {
            o.push_str("<tie type=\"stop\"/>");
        }
        if on {
            o.push_str("<tie type=\"start\"/>");
        }
        let _ = write!(o, "<voice>{voice}</voice>");
        tail(o);
        if let Some(a) = acc.get(&(li, ii, k)) {
            let _ = write!(
                o,
                "<accidental>{}</accidental>",
                match a {
                    2 => "double-sharp",
                    1 => "sharp",
                    0 => "natural",
                    -1 => "flat",
                    _ => "flat-flat",
                }
            );
        }
        o.push_str(&tm);
        o.push_str(&staff);
        if k == 0 {
            if let Some(g) = it.beam {
                let n = |x: &Item| {
                    if x.beam == Some(g) {
                        x.base.trailing_zeros() as i32 - 2
                    } else {
                        0
                    }
                };
                let (pv, nx) = (
                    if ii > 0 { n(&its[ii - 1]) } else { 0 },
                    its.get(ii + 1).map_or(0, n),
                );
                for l in 1..=n(it) {
                    let _ = write!(
                        o,
                        "<beam number=\"{l}\">{}</beam>",
                        match (pv >= l, nx >= l) {
                            (true, true) => "continue",
                            (false, true) => "begin",
                            (true, false) => "end",
                            _ =>
                                if pv > 0 {
                                    "backward hook"
                                } else {
                                    "forward hook"
                                },
                        }
                    );
                }
            }
        }
        let mut nt = String::new();
        if tied {
            nt += "<tied type=\"stop\"/>";
        }
        if on {
            nt += "<tied type=\"start\"/>";
        }
        if k == 0 {
            if !it.cont {
                for n in 0..e.slur_stop {
                    let _ = write!(nt, "<slur number=\"{}\" type=\"stop\"/>", n + 1);
                }
            }
            if it.first {
                for n in 0..e.slur_start {
                    let _ = write!(nt, "<slur number=\"{}\" type=\"start\"/>", n + 1);
                }
            }
            nt += &tup;
            if it.first {
                if e.arts.contains(&Art::Trill) {
                    nt += "<ornaments><trill-mark/></ornaments>";
                }
                let a: String = e
                    .arts
                    .iter()
                    .filter(|a| !matches!(a, Art::Fermata | Art::Trill))
                    .map(|a| format!("<{}/>", art_xml(*a)))
                    .collect();
                if !a.is_empty() {
                    let _ = write!(nt, "<articulations>{a}</articulations>");
                }
            }
            if !it.cont && e.arts.contains(&Art::Fermata) {
                nt += "<fermata/>";
            }
        }
        if !nt.is_empty() {
            let _ = write!(o, "<notations>{nt}</notations>");
        }
        if k == 0 && it.first {
            for (i, l) in e.lyrics.iter().enumerate() {
                let before = v
                    .events
                    .range(..ev)
                    .rev()
                    .find_map(|(_, x)| x.lyrics.iter().find(|y| y.verse == l.verse))
                    .is_some_and(|y| y.hyphen);
                let _ = write!(
                    o,
                    "<lyric number=\"{}\"><syllabic>{}</syllabic><text>{}</text></lyric>",
                    if l.verse > 0 { l.verse as usize } else { i + 1 },
                    match (before, l.hyphen) {
                        (false, false) => "single",
                        (false, true) => "begin",
                        (true, true) => "middle",
                        (true, false) => "end",
                    },
                    esc(&l.text)
                );
            }
        }
        o.push_str("</note>");
    }
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    /// What was not kept, and how many times it appeared.
    pub skipped: BTreeMap<String, u32>,
}
/// Reads .musicxml text or a compressed .mxl.
pub fn import(bytes: &[u8]) -> Result<(Score, Report), String> {
    if bytes.starts_with(b"PK") {
        use std::io::Read;
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let mut read = |n: &str| -> Result<String, String> {
            let mut s = String::new();
            z.by_name(n)
                .map_err(|e| e.to_string())?
                .take(256 << 20)
                .read_to_string(&mut s)
                .map_err(|e| e.to_string())?;
            Ok(s)
        };
        let c = read("META-INF/container.xml")?;
        let d = roxmltree::Document::parse(&c).map_err(|e| e.to_string())?;
        let path = d
            .descendants()
            .find(|n| n.has_tag_name("rootfile"))
            .and_then(|n| n.attribute("full-path"))
            .ok_or("the package has no score")?
            .to_string();
        return text(&read(&path)?);
    }
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let le = bytes[0] == 0xff;
        let u: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| {
                if le {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        return text(&String::from_utf16_lossy(&u));
    }
    text(std::str::from_utf8(bytes).map_err(|_| "the file is not readable text")?)
}
type Node<'a, 'b> = roxmltree::Node<'a, 'b>;
fn text(src: &str) -> Result<(Score, Report), String> {
    let doc = roxmltree::Document::parse_with_options(
        src,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .map_err(|e| format!("the file is damaged: {e}"))?;
    let root = doc.root_element();
    if root.tag_name().name() != "score-partwise" {
        return Err("only part-by-part MusicXML can be opened".into());
    }
    let kid = |n: Node<'_, '_>, t: &str| -> Option<String> {
        n.children()
            .find(|c| c.has_tag_name(t))
            .and_then(|c| c.text())
            .map(|s| s.trim().to_string())
    };
    let find = |t: &str| {
        root.descendants()
            .find(|n| n.has_tag_name(t))
            .and_then(|n| n.text())
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let mut rep = Report::default();
    let mut skip = |w: &str| *rep.skipped.entry(w.to_string()).or_default() += 1;
    let mut s = Score {
        title: find("work-title"),
        meters: BTreeMap::new(),
        keys: BTreeMap::new(),
        tempos: BTreeMap::new(),
        ..Default::default()
    };
    if s.title.is_empty() {
        s.title = find("movement-title");
    }
    s.composer = root
        .descendants()
        .find(|n| n.has_tag_name("creator") && n.attribute("type") == Some("composer"))
        .and_then(|n| n.text())
        .unwrap_or("")
        .trim()
        .into();
    let infos: Vec<Node> = root
        .descendants()
        .filter(|n| n.has_tag_name("score-part"))
        .collect();
    // Bar lengths come from the longest part, so positions agree everywhere.
    let parts: Vec<Node> = root.children().filter(|n| n.has_tag_name("part")).collect();
    let int = |s: Option<String>| s.and_then(|x| x.parse::<f64>().ok()).map(|x| x as i64);
    let mut starts: Vec<T> = vec![0];
    {
        let mut lens: Vec<T> = vec![];
        for p in &parts {
            let mut div = 1i64;
            for (i, m) in p
                .children()
                .filter(|n| n.has_tag_name("measure"))
                .enumerate()
            {
                let (mut at, mut max) = (0, 0);
                for n in m.children() {
                    match n.tag_name().name() {
                        "attributes" => {
                            if let Some(d) = int(kid(n, "divisions")) {
                                div = d.max(1);
                            }
                        }
                        "note"
                            if !n
                                .children()
                                .any(|c| c.has_tag_name("chord") || c.has_tag_name("grace")) =>
                        {
                            at += int(kid(n, "duration")).unwrap_or(0) * Q / div
                        }
                        "backup" => at -= int(kid(n, "duration")).unwrap_or(0) * Q / div,
                        "forward" => at += int(kid(n, "duration")).unwrap_or(0) * Q / div,
                        _ => {}
                    }
                    max = max.max(at);
                }
                if lens.len() <= i {
                    lens.push(0);
                }
                lens[i] = lens[i].max(max);
            }
        }
        for l in lens {
            starts.push(starts.last().unwrap() + l.max(0));
        }
    }
    s.end = *starts.last().unwrap();
    for (pi, p) in parts.iter().enumerate() {
        let info = infos
            .iter()
            .find(|i| i.attribute("id") == p.attribute("id"));
        let name = info.and_then(|i| kid(*i, "part-name")).unwrap_or_default();
        let known = crate::instruments::make(pi as u32 + 1, &name);
        let mut part = known.clone().unwrap_or(Part {
            id: pi as u32 + 1,
            name: name.clone(),
            short: String::new(),
            family: "Other".into(),
            program: 0,
            clefs: vec![Clef::Treble],
            transpose: Interval::default(),
            range: (0, 127),
            voices: BTreeMap::new(),
            marks: BTreeMap::new(),
        });
        if let Some(i) = info {
            if let Some(a) = kid(*i, "part-abbreviation") {
                part.short = a;
            }
            if let Some(g) = i
                .descendants()
                .find(|n| n.has_tag_name("midi-program"))
                .and_then(|n| n.text())
                .and_then(|t| t.trim().parse::<u8>().ok())
            {
                part.program = g.saturating_sub(1).min(127);
            }
        }
        part.clefs = vec![];
        part.transpose = Interval::default();
        let mut div = 1i64;
        let mut tie_from: BTreeMap<Lane, Vec<Pitch>> = BTreeMap::new();
        let mut open_tup: BTreeMap<Lane, (T, T, u8, u8)> = BTreeMap::new();
        let mut wedge: Option<(T, bool)> = None;
        let mut lane_of: BTreeMap<(u8, String), u8> = BTreeMap::new();
        for (mi, m) in p
            .children()
            .filter(|n| n.has_tag_name("measure"))
            .enumerate()
        {
            let start = starts[mi];
            let (mut at, mut last) = (start, start);
            for n in m.children().filter(|n| n.is_element()) {
                match n.tag_name().name() {
                    "attributes" => {
                        if let Some(d) = int(kid(n, "divisions")) {
                            div = d.max(1);
                        }
                        for c in n.children().filter(|c| c.is_element()) {
                            match c.tag_name().name() {
                                "transpose" => {
                                    let g = |t| int(kid(c, t)).unwrap_or(0) as i32;
                                    let semis = g("chromatic") + 12 * g("octave-change");
                                    let mut steps = g("diatonic") + 7 * g("octave-change");
                                    if steps == 0 && semis != 0 {
                                        steps = (semis as f64 * 7. / 12.).round() as i32;
                                    }
                                    part.transpose = Interval { steps, semis };
                                }
                                "clef" => {
                                    let no = c
                                        .attribute("number")
                                        .and_then(|x| x.parse::<usize>().ok())
                                        .unwrap_or(1)
                                        .clamp(1, 8);
                                    let (sg, ln, oc) = (
                                        kid(c, "sign").unwrap_or_default(),
                                        int(kid(c, "line")).unwrap_or(0),
                                        int(kid(c, "clef-octave-change")).unwrap_or(0),
                                    );
                                    let cl = match (sg.as_str(), ln, oc) {
                                        ("G", 2, 0) => Clef::Treble,
                                        ("G", 2, -1) => Clef::Treble8,
                                        ("F", 4, 0) => Clef::Bass,
                                        ("C", 3, 0) => Clef::Alto,
                                        ("C", 4, 0) => Clef::Tenor,
                                        ("percussion", ..) => Clef::Percussion,
                                        _ => {
                                            skip("unusual clef");
                                            if sg == "F" {
                                                Clef::Bass
                                            } else {
                                                Clef::Treble
                                            }
                                        }
                                    };
                                    if part.clefs.len() < no {
                                        while part.clefs.len() < no {
                                            part.clefs.push(cl);
                                        }
                                    } else if part.clefs[no - 1] != cl {
                                        skip("clef change");
                                    }
                                }
                                "staff-details" => skip("staff detail"),
                                "measure-style" => skip("bar style"),
                                _ => {}
                            }
                        }
                        for c in n.children().filter(|c| c.is_element()) {
                            match c.tag_name().name() {
                                "key" => {
                                    if pi == 0 || !s.keys.contains_key(&0) {
                                        let k = int(kid(c, "fifths")).unwrap_or(0) as i32
                                            + part.transpose.fifths();
                                        let k = if k > 7 {
                                            k - 12
                                        } else if k < -7 {
                                            k + 12
                                        } else {
                                            k
                                        };
                                        s.keys.insert(at, k as i8);
                                    }
                                }
                                "time" => {
                                    if pi == 0 {
                                        let (b, d) = (
                                            kid(c, "beats").unwrap_or_default(),
                                            int(kid(c, "beat-type")).unwrap_or(4),
                                        );
                                        let num: u32 = b
                                            .split('+')
                                            .filter_map(|x| x.trim().parse::<u32>().ok())
                                            .sum();
                                        if num > 0 && num < 65 && [1, 2, 4, 8, 16, 32].contains(&d)
                                        {
                                            s.meters.insert(
                                                at,
                                                Meter {
                                                    num: num as u8,
                                                    den: d as u8,
                                                },
                                            );
                                        } else {
                                            skip("unusual meter");
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    "backup" => at -= int(kid(n, "duration")).unwrap_or(0) * Q / div,
                    "forward" => at += int(kid(n, "duration")).unwrap_or(0) * Q / div,
                    "harmony" => {
                        let g = |t: &str| n.children().find(|c| c.has_tag_name(t));
                        let read = |x: Node, t: &str| -> Option<Pitch> {
                            Some(Pitch::new(
                                STEPS.iter().position(|y| {
                                    Some(y.to_string()) == kid(x, &format!("{t}-step"))
                                })? as u8,
                                int(kid(x, &format!("{t}-alter"))).unwrap_or(0) as i8,
                                4,
                            ))
                        };
                        if let Some(r) = g("root").and_then(|r| read(r, "root")) {
                            let k = g("kind");
                            let name = k
                                .and_then(|k| k.text())
                                .unwrap_or("major")
                                .trim()
                                .to_string();
                            const Q2: [&str; 19] = [
                                "", "m", "7", "maj7", "m7", "dim", "dim7", "m7b5", "aug", "sus4",
                                "sus2", "6", "m6", "9", "maj9", "m9", "11", "13", "5",
                            ];
                            let q = k
                                .and_then(|k| k.attribute("text"))
                                .map(String::from)
                                .or_else(|| {
                                    Q2.iter()
                                        .find(|q| crate::harmony::kind(q).0 == name)
                                        .map(|q| q.to_string())
                                })
                                .unwrap_or_else(|| "".into());
                            let l = |p: Pitch| {
                                let x = p.transpose(part.transpose).name();
                                x.trim_end_matches(|c: char| c.is_ascii_digit()).to_string()
                            };
                            let b = g("bass")
                                .and_then(|b| read(b, "bass"))
                                .map_or(String::new(), |b| format!("/{}", l(b)));
                            let off = int(kid(n, "offset")).unwrap_or(0) * Q / div;
                            s.chords.insert(at + off, format!("{}{}{}", l(r), q, b));
                            if g("degree").is_some() {
                                skip("altered chord degree");
                            }
                        }
                    }
                    "direction" | "sound" => {
                        let off = int(kid(n, "offset")).unwrap_or(0) * Q / div;
                        let t = (at + off).max(0);
                        let tempo = if n.has_tag_name("sound") {
                            n.attribute("tempo")
                        } else {
                            n.children()
                                .find(|c| c.has_tag_name("sound"))
                                .and_then(|c| c.attribute("tempo"))
                        };
                        if let Some(q) = tempo.and_then(|x| x.parse::<f64>().ok()) {
                            s.tempos.insert(t, q.round().clamp(10., 400.) as u32);
                        }
                        for d in n
                            .children()
                            .filter(|c| c.has_tag_name("direction-type"))
                            .flat_map(|c| c.children())
                            .filter(|c| c.is_element())
                        {
                            match d.tag_name().name() {
                                "dynamics" => {
                                    for x in d.children().filter(|c| c.is_element()) {
                                        let nm = x.tag_name().name();
                                        part.marks.entry(t).or_default().push(Mark::Dynamic(
                                            if nm == "other-dynamics" {
                                                x.text().unwrap_or("").into()
                                            } else {
                                                nm.into()
                                            },
                                        ));
                                    }
                                }
                                "words" => {
                                    let w = d.text().unwrap_or("").trim();
                                    if !w.is_empty() {
                                        part.marks.entry(t).or_default().push(Mark::Text(w.into()));
                                    }
                                }
                                "rehearsal" => {
                                    s.rehearsal.insert(t, d.text().unwrap_or("").trim().into());
                                }
                                "metronome" => {
                                    if tempo.is_none() {
                                        if let Some(q) =
                                            kid(d, "per-minute").and_then(|x| x.parse::<f64>().ok())
                                        {
                                            let f = match kid(d, "beat-unit").as_deref() {
                                                Some("half") => 2.,
                                                Some("eighth") => 0.5,
                                                Some("whole") => 4.,
                                                _ => 1.,
                                            } * if d
                                                .children()
                                                .any(|c| c.has_tag_name("beat-unit-dot"))
                                            {
                                                1.5
                                            } else {
                                                1.
                                            };
                                            s.tempos
                                                .insert(t, (q * f).round().clamp(10., 400.) as u32);
                                        }
                                    }
                                }
                                "wedge" => match d.attribute("type") {
                                    Some("stop") => {
                                        if let Some((a, grow)) = wedge.take() {
                                            if t > a {
                                                part.marks
                                                    .entry(a)
                                                    .or_default()
                                                    .push(Mark::Hairpin { grow, end: t });
                                            }
                                        }
                                    }
                                    Some(x @ ("crescendo" | "diminuendo")) => {
                                        wedge = Some((t, x == "crescendo"))
                                    }
                                    _ => {}
                                },
                                x => skip(x),
                            }
                        }
                    }
                    "barline" => {
                        let right = n.attribute("location").unwrap_or("right") == "right";
                        let t = if right { starts[mi + 1] } else { start };
                        let r = n
                            .children()
                            .find(|c| c.has_tag_name("repeat"))
                            .and_then(|c| c.attribute("direction"));
                        let b = match r {
                            Some("forward") => Some(Barline::RepeatStart),
                            Some(_) => Some(Barline::RepeatEnd),
                            None if kid(n, "bar-style").as_deref() == Some("light-light") => {
                                Some(Barline::Double)
                            }
                            _ => None,
                        };
                        if pi == 0 {
                            if let Some(b) = b {
                                s.barlines.insert(t, b);
                            }
                            if n.children().any(|c| c.has_tag_name("ending")) {
                                skip("first and second endings");
                            }
                        }
                    }
                    "note" => {
                        let has = |t: &str| n.children().any(|c| c.has_tag_name(t));
                        if has("grace") {
                            skip("grace note");
                            continue;
                        }
                        if has("cue") {
                            skip("cue note");
                        }
                        let raw = int(kid(n, "duration")).unwrap_or(0);
                        if raw * Q % div != 0 {
                            skip("rhythm rounded slightly");
                        }
                        let dur = raw * Q / div;
                        let staff = int(kid(n, "staff")).unwrap_or(1).clamp(1, 8) as u8 - 1;
                        let vname = kid(n, "voice").unwrap_or_else(|| "1".into());
                        let lane = {
                            let used = lane_of.keys().filter(|k| k.0 == staff).count() as u8;
                            (staff, *lane_of.entry((staff, vname)).or_insert(used))
                        };
                        let t = if has("chord") { last } else { at };
                        if !has("chord") {
                            last = at;
                            at += dur;
                        }
                        if dur <= 0 {
                            continue;
                        }
                        let nts = |t: &str| {
                            n.children()
                                .filter(|c| c.has_tag_name("notations"))
                                .flat_map(|c| c.children())
                                .filter(|c| c.has_tag_name(t))
                                .collect::<Vec<_>>()
                        };
                        if !has("chord") {
                            if let Some(tm) =
                                n.children().find(|c| c.has_tag_name("time-modification"))
                            {
                                let (a, b) = (
                                    int(kid(tm, "actual-notes")).unwrap_or(1) as u8,
                                    int(kid(tm, "normal-notes")).unwrap_or(1) as u8,
                                );
                                if a > 0 && b > 0 && a != b {
                                    let o = open_tup.entry(lane).or_insert((t, 0, a, b));
                                    if o.0 + o.1 != t {
                                        *o = (t, 0, a, b);
                                    }
                                    o.1 += dur;
                                    let stop = nts("tuplet")
                                        .iter()
                                        .any(|x| x.attribute("type") == Some("stop"));
                                    let marked = m.descendants().any(|x| x.has_tag_name("tuplet"));
                                    let whole =
                                        notate::single(o.1 / b as T).is_some_and(|x| x.1 == 0);
                                    if stop || (!marked && whole) {
                                        let (ts, d, a, b) = *o;
                                        open_tup.remove(&lane);
                                        part.voices.entry(lane).or_default().tuplets.insert(
                                            ts,
                                            Tuplet {
                                                actual: a,
                                                normal: b,
                                                dur: d,
                                            },
                                        );
                                    }
                                }
                            }
                        }
                        if has("rest") {
                            tie_from.remove(&lane);
                            continue;
                        }
                        let pitch = if let Some(p) = n.children().find(|c| c.has_tag_name("pitch"))
                        {
                            let step = STEPS
                                .iter()
                                .position(|x| Some(x.to_string()) == kid(p, "step"))
                                .unwrap_or(0) as u8;
                            let al = kid(p, "alter")
                                .and_then(|x| x.parse::<f64>().ok())
                                .unwrap_or(0.);
                            if al.fract() != 0. {
                                skip("quarter tone");
                            }
                            Pitch::new(
                                step,
                                (al as i8).clamp(-2, 2),
                                int(kid(p, "octave")).unwrap_or(4).clamp(-1, 9) as i8,
                            )
                            .transpose(part.transpose)
                        } else if let Some(u) = n.children().find(|c| c.has_tag_name("unpitched")) {
                            skip("percussion sound mapping");
                            Pitch::new(
                                STEPS
                                    .iter()
                                    .position(|x| Some(x.to_string()) == kid(u, "display-step"))
                                    .unwrap_or(4) as u8,
                                0,
                                int(kid(u, "display-octave")).unwrap_or(4) as i8,
                            )
                        } else {
                            continue;
                        };
                        let ties: Vec<&str> = n
                            .children()
                            .filter(|c| c.has_tag_name("tie"))
                            .filter_map(|c| c.attribute("type"))
                            .collect();
                        let v = part.voices.entry(lane).or_default();
                        let nt = Note {
                            pitch,
                            tie: ties.contains(&"start"),
                        };
                        if has("chord") {
                            if let Some(e) = v.events.get_mut(&t) {
                                if !e.notes.iter().any(|x| x.pitch == pitch) {
                                    e.notes.push(nt);
                                    e.notes.sort_by_key(|n| (n.pitch.dia(), n.pitch.alter));
                                }
                            }
                        } else {
                            // A voice that overlaps itself is not something one line can hold.
                            if v.events
                                .range(..t)
                                .next_back()
                                .is_some_and(|(a, e)| *a + e.dur > t)
                                || v.events.contains_key(&t)
                            {
                                skip("overlapping note in one voice");
                                continue;
                            }
                            let mut e = Event {
                                dur,
                                notes: vec![nt],
                                ..Default::default()
                            };
                            for c in nts("articulations")
                                .into_iter()
                                .chain(nts("ornaments"))
                                .flat_map(|x| x.children().collect::<Vec<_>>())
                                .filter(|c| c.is_element())
                            {
                                match c.tag_name().name() {
                                    "staccato" => e.arts.push(Art::Staccato),
                                    "tenuto" => e.arts.push(Art::Tenuto),
                                    "accent" => e.arts.push(Art::Accent),
                                    "strong-accent" => e.arts.push(Art::Marcato),
                                    "trill-mark" => e.arts.push(Art::Trill),
                                    x => skip(x),
                                }
                            }
                            if !nts("fermata").is_empty() {
                                e.arts.push(Art::Fermata);
                            }
                            for x in nts("slur") {
                                match x.attribute("type") {
                                    Some("start") => e.slur_start += 1,
                                    Some("stop") => e.slur_stop += 1,
                                    _ => {}
                                }
                            }
                            for x in ["technical", "arpeggiate", "glissando", "slide"] {
                                if !nts(x).is_empty() {
                                    skip(x);
                                }
                            }
                            for l in n.children().filter(|c| c.has_tag_name("lyric")) {
                                let tx = kid(l, "text").unwrap_or_default();
                                if !tx.is_empty() {
                                    e.lyrics.push(Lyric {
                                        verse: l
                                            .attribute("number")
                                            .and_then(|x| x.parse().ok())
                                            .unwrap_or(1),
                                        text: tx,
                                        hyphen: matches!(
                                            kid(l, "syllabic").as_deref(),
                                            Some("begin" | "middle")
                                        ),
                                    });
                                }
                            }
                            v.events.insert(t, e);
                        }
                    }
                    "print" => {}
                    x => skip(x),
                }
            }
        }
        if part.clefs.is_empty() {
            part.clefs.push(Clef::Treble);
        }
        let need = part
            .voices
            .keys()
            .map(|k| k.0 as usize + 1)
            .max()
            .unwrap_or(1);
        while part.clefs.len() < need {
            part.clefs.push(Clef::Bass);
        }
        for v in part.voices.values_mut() {
            join_ties(v);
        }
        part.voices.retain(|_, v| !v.is_empty());
        s.parts.push(part);
    }
    s.meters.entry(0).or_insert(Meter { num: 4, den: 4 });
    s.keys.entry(0).or_insert(0);
    s.tempos.entry(0).or_insert(96);
    // Repeated identical signatures are not changes.
    let mut p: Option<i8> = None;
    s.keys.retain(|_, k| {
        let keep = p != Some(*k);
        p = Some(*k);
        keep
    });
    let mut p: Option<Meter> = None;
    s.meters.retain(|_, k| {
        let keep = p.as_ref() != Some(k);
        p = Some(k.clone());
        keep
    });
    let full = s.meters[&0].bar();
    if starts.len() > 2 && starts[1] < full && starts[1] > 0 {
        s.pickup = starts[1];
    }
    crate::file::validate(&s)?;
    Ok((s, rep))
}
/// Notes that are fully tied are one note; the writing-out step will split them again where needed.
pub fn join_ties(v: &mut Voice) {
    let keys: Vec<T> = v.events.keys().copied().collect();
    let mut head: Option<T> = None;
    for t in keys {
        if let Some(h) = head {
            let a = &v.events[&h];
            let b = &v.events[&t];
            let same = h + a.dur == t
                && a.notes.iter().all(|n| n.tie)
                && a.notes.len() == b.notes.len()
                && a.notes
                    .iter()
                    .zip(&b.notes)
                    .all(|(x, y)| x.pitch == y.pitch)
                && b.lyrics.is_empty()
                && b.arts.iter().all(|x| *x == Art::Fermata)
                && b.slur_start == 0;
            if same {
                let b = v.events.remove(&t).unwrap();
                let a = v.events.get_mut(&h).unwrap();
                a.dur += b.dur;
                a.notes = b.notes;
                a.arts.extend(b.arts);
                a.slur_stop += b.slur_stop;
                continue;
            }
        }
        head = Some(t);
    }
}
