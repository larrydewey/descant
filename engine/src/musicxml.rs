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
        Clef::Treble8Up => ("G", 2, 1),
        Clef::Bass => ("F", 4, 0),
        Clef::Bass8 => ("F", 4, -1),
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
        Art::Staccatissimo => "staccatissimo",
        Art::Turn => "turn",
        Art::InvertedTurn => "inverted-turn",
        Art::Mordent => "mordent",
        Art::ShortTrill => "inverted-mordent",
        Art::Arpeggio => "arpeggiate",
        Art::Breath => "breath-mark",
        Art::Caesura => "caesura",
    }
}
fn art_of(tag: &str) -> Option<Art> {
    const ALL: [Art; 14] = [
        Art::Staccato,
        Art::Tenuto,
        Art::Accent,
        Art::Marcato,
        Art::Fermata,
        Art::Trill,
        Art::Staccatissimo,
        Art::Turn,
        Art::InvertedTurn,
        Art::Mordent,
        Art::ShortTrill,
        Art::Arpeggio,
        Art::Breath,
        Art::Caesura,
    ];
    ALL.into_iter().find(|a| art_xml(*a) == tag)
}
fn is_ornament(a: Art) -> bool {
    matches!(
        a,
        Art::Trill | Art::Turn | Art::InvertedTurn | Art::Mordent | Art::ShortTrill
    )
}
fn clef_tag(staves: usize, no: usize, c: Clef) -> String {
    let (sg, l, oc) = clef_xml(c);
    format!(
        "<clef{}><sign>{sg}</sign><line>{l}</line>{}</clef>",
        if staves > 1 {
            format!(" number=\"{}\"", no + 1)
        } else {
            String::new()
        },
        if oc != 0 {
            format!("<clef-octave-change>{oc}</clef-octave-change>")
        } else {
            String::new()
        }
    )
}
fn accidental_xml(a: i8) -> &'static str {
    match a {
        2 => "double-sharp",
        1 => "sharp",
        0 => "natural",
        -1 => "flat",
        _ => "flat-flat",
    }
}
/// The key under which a grace note's accidental is kept, next to those of the main notes.
pub fn grace_key(group: usize, note: usize) -> usize {
    1000 * (group + 1) + note
}
const SHIFT: [&str; 4] = ["", "8", "15", "22"];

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
        if p.unpitched() {
            let _ = write!(o, "<score-part id=\"P{0}\"><part-name>{1}</part-name><part-abbreviation>{2}</part-abbreviation>", i + 1, esc(&p.name), esc(&p.short));
            let used = drums_used(p);
            for d in &used {
                let _ = write!(o, "<score-instrument id=\"P{0}-I{d}\"><instrument-name>{1}</instrument-name></score-instrument>", i + 1, crate::instruments::drum_name(*d));
            }
            for d in &used {
                let _ = write!(o, "<midi-instrument id=\"P{0}-I{d}\"><midi-channel>10</midi-channel><midi-unpitched>{1}</midi-unpitched></midi-instrument>", i + 1, d + 1);
            }
            o.push_str("</score-part>\n");
            continue;
        }
        let _ = writeln!(o, "<score-part id=\"P{0}\"><part-name>{1}</part-name>{2}<score-instrument id=\"P{0}-I1\"><instrument-name>{1}</instrument-name></score-instrument><midi-instrument id=\"P{0}-I1\"><midi-channel>{3}</midi-channel><midi-program>{4}</midi-program></midi-instrument></score-part>", i + 1, esc(&p.name), if p.short.is_empty() { String::new() } else { format!("<part-abbreviation>{}</part-abbreviation>", esc(&p.short)) }, ch, p.program + 1);
    }
    o.push_str("</part-list>\n");
    for (i, p) in s.parts.iter().enumerate() {
        let _ = writeln!(o, "<part id=\"P{}\">", i + 1);
        part(&mut o, s, p, i, &p.bars(&bars));
        o.push_str("</part>\n");
    }
    o.push_str("</score-partwise>\n");
    o
}
fn drums_used(p: &Part) -> std::collections::BTreeSet<u8> {
    p.voices
        .values()
        .flat_map(|v| v.events.values())
        .flat_map(|e| &e.notes)
        .map(|n| p.drum(n))
        .collect()
}
/// A lane, its voice if it has one, and the written items of each bar.
type Notated<'a> = (Lane, Option<&'a Voice>, Vec<Vec<Item>>);
fn part(o: &mut String, s: &Score, p: &Part, no: usize, bars: &[Bar]) {
    let first_part = no == 0;
    let written = p.transpose.inverse();
    let lanes: Vec<(Lane, &Voice)> = p.voices.iter().map(|(l, v)| (*l, v)).collect();
    let mut notated: Vec<Notated> = lanes
        .iter()
        .map(|(l, v)| (*l, Some(*v), notate::voice(bars, v, l.1 == 0)))
        .collect();
    let line_no = line_numbers(p);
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
                        if x.first {
                            for (g, gr) in v.events[&ev].grace.iter().enumerate() {
                                refs.push((li, ii, grace_key(g, 0)));
                                list.push((x, grace_pitches(gr, written)));
                            }
                        }
                        refs.push((li, ii, 0));
                        list.push((x, pitches(v, ev, x, written)));
                    }
                }
            }
            let key = written_key(b.key, p);
            for (r, a) in refs.iter().zip(notate::accidentals(key, &list)) {
                for (k, a) in a.into_iter().enumerate() {
                    if let Some(a) = a {
                        m.insert((r.0, r.1, r.2 + k), a);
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
            if b.counted { "" } else { " implicit=\"yes\"" }
        );
        let numbers = |e: &Ending| {
            let v: Vec<String> = e.numbers.iter().map(u8::to_string).collect();
            v.join(", ")
        };
        let opening = s.endings.get(&b.start);
        if s.starts_repeat(b.start) || opening.is_some() {
            o.push_str("<barline location=\"left\">");
            if s.starts_repeat(b.start) {
                o.push_str("<bar-style>heavy-light</bar-style>");
            }
            if let Some(e) = opening {
                let _ = write!(o, "<ending number=\"{}\" type=\"start\"/>", numbers(e));
            }
            if s.starts_repeat(b.start) {
                o.push_str("<repeat direction=\"forward\"/>");
            }
            o.push_str("</barline>");
        }
        let prev = bi.checked_sub(1).map(|i| &bars[i]);
        let (nk, nm) = (
            prev.is_none_or(|x| x.key != b.key),
            prev.is_none_or(|x| x.meter != b.meter),
        );
        let turn = p.clef_changes.get(&b.start);
        if nk || nm || turn.is_some() {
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
                    o.push_str(&clef_tag(p.clefs.len(), n, *c));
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
            for (n, c) in turn.into_iter().flatten() {
                o.push_str(&clef_tag(p.clefs.len(), *n as usize, *c));
            }
            o.push_str("</attributes>\n");
        }
        // Directions sit at their own positions, before the notes.
        let mut at = b.start;
        let mut go = |o: &mut String, t: T| {
            let t = b.written(t);
            if t > at {
                let _ = write!(o, "<forward><duration>{}</duration></forward>", t - at);
            } else if t < at {
                let _ = write!(o, "<backup><duration>{}</duration></backup>", at - t);
            }
            at = t;
        };
        for (&t, v) in p.clef_changes.range(b.start + 1..b.end) {
            go(o, t);
            o.push_str("<attributes>");
            for (n, c) in v {
                o.push_str(&clef_tag(p.clefs.len(), *n as usize, *c));
            }
            o.push_str("</attributes>");
        }
        for (&t, k) in s.keys.range(b.start + 1..b.end) {
            go(o, t);
            let k = written_key(*k, p);
            let _ = write!(
                o,
                "<attributes><key><fifths>{k}</fifths></key></attributes>"
            );
        }
        for (&t, k) in s.barlines.range(b.start + 1..b.end) {
            go(o, t);
            o.push_str("<barline location=\"middle\">");
            o.push_str(match k {
                Barline::Double => "<bar-style>light-light</bar-style>",
                Barline::RepeatStart => {
                    "<bar-style>heavy-light</bar-style><repeat direction=\"forward\"/>"
                }
                _ => "<bar-style>light-heavy</bar-style><repeat direction=\"backward\"/>",
            });
            o.push_str("</barline>");
            if *k == Barline::RepeatBoth {
                o.push_str("<barline location=\"middle\"><bar-style>heavy-light</bar-style><repeat direction=\"forward\"/></barline>");
            }
        }
        if first_part {
            let here = s.signs.get(&b.start).into_iter().flatten();
            for x in here.filter(|x| x.at_start()) {
                let k = if *x == Sign::Segno { "segno" } else { "coda" };
                let _ = write!(o, "<direction placement=\"above\"><direction-type><{k}/></direction-type><sound {k}=\"{k}\"/></direction>");
            }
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
        let mut marks: Vec<(T, u8, String, u8)> = vec![];
        for (&t, ms) in &p.marks {
            for (mi, m) in ms.iter().enumerate() {
                let no = line_no.get(&(t, mi)).copied().unwrap_or(1);
                // A mark at the very end, such as "Fine", belongs to the last bar.
                let here = t >= b.start && (t < b.end || (t == b.end && b.end >= s.end));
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
                        marks.push((t, 1, format!("<dynamics>{x}</dynamics>"), 1));
                    }
                    Mark::Text(x) if here => {
                        marks.push((t, 1, format!("<words>{}</words>", esc(x)), 1))
                    }
                    Mark::Hairpin {
                        grow,
                        end,
                        words: true,
                    } => {
                        if here {
                            let w = if *grow { "cresc." } else { "dim." };
                            marks.push((t, 2, format!("<words>{w}</words></direction-type><direction-type><dashes type=\"start\" number=\"{no}\"/>"), 1));
                        }
                        if *end > b.start && *end <= b.end {
                            let x = format!("<dashes type=\"stop\" number=\"{no}\"/>");
                            marks.push((*end, 0, x, 1));
                        }
                    }
                    Mark::Hairpin { grow, end, .. } => {
                        if here {
                            marks.push((
                                t,
                                2,
                                format!(
                                    "<wedge type=\"{}\" number=\"{no}\"/>",
                                    if *grow { "crescendo" } else { "diminuendo" }
                                ),
                                1,
                            ));
                        }
                        if *end > b.start && *end <= b.end {
                            let x = format!("<wedge type=\"stop\" number=\"{no}\"/>");
                            marks.push((*end, 0, x, 1));
                        }
                    }
                    Mark::Pedal { end } => {
                        let last = p.clefs.len() as u8;
                        let tag = |k: &str| format!("<pedal type=\"{k}\" line=\"yes\"/>");
                        if here {
                            marks.push((t, 2, tag("start"), last));
                        }
                        if *end > b.start && *end <= b.end {
                            marks.push((*end, 0, tag("stop"), last));
                        }
                    }
                    Mark::Octave { staff, shift, end } => {
                        let size = SHIFT[shift.unsigned_abs().min(3) as usize];
                        let tag = |k: &str| {
                            format!("<octave-shift type=\"{k}\" number=\"{no}\" size=\"{size}\"/>")
                        };
                        if here {
                            let k = if *shift > 0 { "down" } else { "up" };
                            marks.push((t, 2, tag(k), staff + 1));
                        }
                        if *end > b.start && *end <= b.end {
                            marks.push((*end, 0, tag("stop"), staff + 1));
                        }
                    }
                    _ => {}
                }
            }
        }
        marks.sort();
        for (t, _, x, staff) in marks {
            go(o, t);
            let _ = write!(o, "<direction placement=\"below\"><direction-type>{x}</direction-type><staff>{staff}</staff></direction>");
        }
        for (li, (lane, v, items)) in notated.iter().enumerate() {
            let its = &items[bi];
            for (ii, it) in its.iter().enumerate() {
                go(o, it.t);
                note(o, p, no, b, *lane, *v, its, ii, written, &last_acc[bi], li);
                at_set(&mut go, it);
            }
        }
        go(o, b.end);
        if first_part {
            let here = s.signs.get(&b.end).into_iter().flatten();
            for x in here.filter(|x| !x.at_start()) {
                let k = match x {
                    Sign::ToCoda => "tocoda=\"coda\"",
                    Sign::Fine => "fine=\"yes\"",
                    Sign::DaCapo(_) => "dacapo=\"yes\"",
                    _ => "dalsegno=\"segno\"",
                };
                let _ = write!(o, "<direction placement=\"above\"><direction-type><words>{}</words></direction-type><sound {k}/></direction>", x.words());
            }
        }
        let right = match s.barlines.get(&b.end) {
            Some(Barline::RepeatEnd | Barline::RepeatBoth) => {
                Some(("light-heavy", "<repeat direction=\"backward\"/>"))
            }
            Some(Barline::Double) => Some(("light-light", "")),
            _ if b.end >= s.end => Some(("light-heavy", "")),
            _ => None,
        };
        let closing = s.endings.values().find(|e| e.end == b.end);
        if right.is_some() || closing.is_some() {
            o.push_str("<barline location=\"right\">");
            if let Some((st, _)) = right {
                let _ = write!(o, "<bar-style>{st}</bar-style>");
            }
            if let Some(e) = closing {
                let k = if e.open { "discontinue" } else { "stop" };
                let _ = write!(o, "<ending number=\"{}\" type=\"{k}\"/>", numbers(e));
            }
            if let Some((_, r)) = right {
                o.push_str(r);
            }
            o.push_str("</barline>");
        }
        o.push_str("\n</measure>\n");
    }
}
/// Lines that overlap need different numbers, or their ends cannot be told apart.
fn line_numbers(p: &Part) -> BTreeMap<(T, usize), usize> {
    let mut out = BTreeMap::new();
    let mut busy: [Vec<T>; 2] = [vec![], vec![]];
    for (&t, ms) in &p.marks {
        for (i, m) in ms.iter().enumerate() {
            let (kind, end) = match m {
                Mark::Hairpin { end, .. } => (0, *end),
                Mark::Octave { end, .. } => (1, *end),
                _ => continue,
            };
            let ends = &mut busy[kind];
            let n = ends.iter().position(|e| *e <= t).unwrap_or_else(|| {
                ends.push(0);
                ends.len() - 1
            });
            ends[n] = end;
            out.insert((t, i), n + 1);
        }
    }
    out
}
/// After a note the cursor has moved on by itself; record that without writing anything.
fn at_set(go: &mut impl FnMut(&mut String, T), it: &Item) {
    let mut sink = String::new();
    go(&mut sink, it.t + it.dur);
}
pub fn written_key(k: i8, p: &Part) -> i8 {
    if p.unpitched() {
        return 0;
    }
    let mut f = k as i32 - p.transpose.fifths();
    while f > 7 {
        f -= 12
    }
    while f < -7 {
        f += 12
    }
    f as i8
}
/// Written pitches of a grace note or chord, in the form accidentals are worked out from.
pub fn grace_pitches(g: &Grace, written: Interval) -> Vec<(Pitch, bool)> {
    g.notes
        .iter()
        .map(|p| (p.transpose(written), false))
        .collect()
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
    no: usize,
    b: &Bar,
    lane: Lane,
    v: Option<&Voice>,
    its: &[Item],
    ii: usize,
    written: Interval,
    acc: &BTreeMap<(usize, usize, usize), i8>,
    li: usize,
) {
    let it = &its[ii];
    let dur = b.written(it.t + it.dur) - b.written(it.t);
    let voice = li + 1;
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
    let ratio = it
        .tuplet
        .map(|(_, t)| (t.actual, t.normal))
        .or(it.pair.map(|_| (2, 1)));
    let tm = ratio.map_or(String::new(), |t| format!("<time-modification><actual-notes>{}</actual-notes><normal-notes>{}</normal-notes></time-modification>", t.0, t.1));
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
            dur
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
    let drums = p.unpitched();
    let pitch_tag = |pt: Pitch| {
        if drums {
            return format!("<unpitched><display-step>{}</display-step><display-octave>{}</display-octave></unpitched>", STEPS[pt.step as usize], pt.oct);
        }
        format!(
            "<pitch><step>{}</step>{}<octave>{}</octave></pitch>",
            STEPS[pt.step as usize],
            if pt.alter != 0 {
                format!("<alter>{}</alter>", pt.alter)
            } else {
                String::new()
            },
            pt.oct
        )
    };
    let acc_tag = |k: usize| {
        acc.get(&(li, ii, k)).map_or(String::new(), |a| {
            format!("<accidental>{}</accidental>", accidental_xml(*a))
        })
    };
    // Slurs that begin on a grace note are number 6 until the main note, and 1 when they carry on.
    let mut open = false;
    let mut grace_slurs = vec![];
    for g in &e.grace {
        let mut x = String::new();
        if g.slur_end {
            x += &format!(
                "<slur number=\"{}\" type=\"stop\"/>",
                if open { 6 } else { 1 }
            );
            open = false;
        }
        if g.slur {
            x += "<slur number=\"6\" type=\"start\"/>";
            open = true;
        } else if g.slur_on {
            x += "<slur number=\"1\" type=\"start\"/>";
        }
        grace_slurs.push(x);
    }
    let carried = e.grace.iter().any(|g| g.slur_on) as u8;
    for (gi, g) in e.grace.iter().enumerate().filter(|_| it.first) {
        for (k, (pt, _)) in grace_pitches(g, written).into_iter().enumerate() {
            let _ = write!(
                o,
                "<note><grace{}/>{}{}<voice>{voice}</voice><type>{}</type>{}{staff}{}</note>",
                if g.slash { " slash=\"yes\"" } else { "" },
                if k > 0 { "<chord/>" } else { "" },
                pitch_tag(pt),
                TYPES[g.value.trailing_zeros().min(7) as usize],
                acc_tag(grace_key(gi, k)),
                if k == 0 && !grace_slurs[gi].is_empty() {
                    format!("<notations>{}</notations>", grace_slurs[gi])
                } else {
                    String::new()
                }
            );
        }
    }
    for (k, (pt, tied)) in pitches(v, ev, it, written).into_iter().enumerate() {
        let on = it.cont || (e.notes[k].tie);
        o.push_str("<note>");
        if e.cue {
            o.push_str("<cue/>");
        }
        if k > 0 {
            o.push_str("<chord/>");
        }
        let _ = write!(o, "{}<duration>{}</duration>", pitch_tag(pt), dur);
        if tied {
            o.push_str("<tie type=\"stop\"/>");
        }
        if on {
            o.push_str("<tie type=\"start\"/>");
        }
        if drums {
            let d = p.drum(&e.notes[k]);
            let _ = write!(o, "<instrument id=\"P{}-I{d}\"/>", no + 1);
        }
        let _ = write!(o, "<voice>{voice}</voice>");
        tail(o);
        o.push_str(&acc_tag(k));
        o.push_str(&tm);
        if drums && crate::instruments::drum_cross(p.drum(&e.notes[k])) {
            o.push_str("<notehead>x</notehead>");
        }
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
                for n in carried..e.slur_start.max(carried) {
                    let _ = write!(nt, "<slur number=\"{}\" type=\"start\"/>", n + 1);
                }
            }
            nt += &tup;
            if it.first && open {
                nt += "<slur number=\"6\" type=\"stop\"/>";
            }
            // Marks sit on the first or the last written piece of a long note.
            let here = |a: &&Art| if a.at_end() { !it.cont } else { it.first };
            let tags = |keep: &dyn Fn(Art) -> bool| -> String {
                e.arts
                    .iter()
                    .filter(|a| here(a) && keep(**a))
                    .map(|a| format!("<{}/>", art_xml(*a)))
                    .collect()
            };
            let mut orn = tags(&is_ornament);
            if let Some((first, n)) = it.pair {
                let k = if first { "start" } else { "stop" };
                let _ = write!(orn, "<tremolo type=\"{k}\">{n}</tremolo>");
            } else if e.tremolo > 0 {
                let _ = write!(orn, "<tremolo type=\"single\">{}</tremolo>", e.tremolo);
            }
            if !orn.is_empty() {
                let _ = write!(nt, "<ornaments>{orn}</ornaments>");
            }
            let a = tags(&|a| !is_ornament(a) && !matches!(a, Art::Fermata | Art::Arpeggio));
            if !a.is_empty() {
                let _ = write!(nt, "<articulations>{a}</articulations>");
            }
            if !it.cont && e.arts.contains(&Art::Fermata) {
                nt += "<fermata/>";
            }
        }
        if it.first && e.arts.contains(&Art::Arpeggio) {
            nt += "<arpeggiate/>";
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
            .as_chunks::<2>()
            .0
            .iter()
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
/// No real file has numbers beyond this; damaged ones do.
const LARGE: i64 = 1 << 30;
/// The longest bar that will be opened, in whole notes. Unmeasured cadenzas fit many times over.
const LONGEST_BAR: T = 64 * WHOLE;
/// Up to sixteen times as many notes as normal, either way.
pub(crate) fn sane_tuplet(actual: u8, normal: u8) -> bool {
    let (a, b) = (actual as u32, normal as u32);
    a > 0 && b > 0 && a <= 16 * b && b <= 16 * a
}
fn ticks(n: i64, div: i64) -> T {
    n.clamp(-LARGE, LARGE) * Q / div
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
    // How much longer or shorter each part's bars are written than they last, for instruments in other meters.
    let mut ratios: Vec<BTreeMap<usize, (T, T)>> = vec![];
    {
        let mut lens: Vec<T> = vec![];
        let mut lead: Vec<(T, T)> = vec![];
        for (pi, p) in parts.iter().enumerate() {
            let mut div = 1i64;
            let mut meter = WHOLE;
            let mut own = BTreeMap::new();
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
                                div = d.clamp(1, LARGE);
                            }
                            if let Some(t) = n.children().find(|c| c.has_tag_name("time")) {
                                if let Some(m) = meter_of(&t) {
                                    meter = m.bar();
                                }
                            }
                        }
                        "note"
                            if !n
                                .children()
                                .any(|c| c.has_tag_name("chord") || c.has_tag_name("grace")) =>
                        {
                            at += ticks(int(kid(n, "duration")).unwrap_or(0), div)
                        }
                        "backup" => {
                            at = (at - ticks(int(kid(n, "duration")).unwrap_or(0), div)).max(0)
                        }
                        "forward" => at += ticks(int(kid(n, "duration")).unwrap_or(0), div),
                        _ => {}
                    }
                    max = max.max(at);
                }
                if lens.len() <= i {
                    lens.push(0);
                }
                if pi == 0 {
                    lead.push((meter, max));
                } else if let Some(&(m, l)) = lead.get(i) {
                    // Both bars are full, each in its own meter, so they are the same bar.
                    if m != meter && max == meter && (l == m || l == 0) {
                        own.insert(i, (m, meter));
                        max = m;
                    }
                }
                lens[i] = lens[i].max(max);
            }
            ratios.push(own);
        }
        for l in lens {
            if l > LONGEST_BAR {
                return Err("a bar in this file is impossibly long".into());
            }
            starts.push(starts.last().unwrap() + l.max(0));
        }
    }
    let mut ending: Option<(T, Vec<u8>)> = None;
    let mut jumps: Vec<(T, Sign)> = vec![];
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
            clef_changes: BTreeMap::new(),
            meters: BTreeMap::new(),
        });
        let mut drums: BTreeMap<String, u8> = BTreeMap::new();
        let (mut struck, mut pitched) = (false, false);
        if let Some(i) = info {
            for x in i.children().filter(|c| c.has_tag_name("score-instrument")) {
                let name = kid(x, "instrument-name").unwrap_or_default();
                if let Some((id, d)) = x.attribute("id").zip(crate::instruments::drum_named(&name))
                {
                    drums.insert(id.into(), d);
                }
            }
            for x in i.children().filter(|c| c.has_tag_name("midi-instrument")) {
                let d = int(kid(x, "midi-unpitched")).filter(|d| (28..=110).contains(d));
                if let Some((id, d)) = x.attribute("id").zip(d) {
                    drums.insert(id.into(), d as u8 - 1);
                }
            }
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
        let mut wedge: BTreeMap<String, (T, bool)> = BTreeMap::new();
        let mut dashes: BTreeMap<String, (T, String)> = BTreeMap::new();
        let mut pedals: Vec<(T, bool)> = vec![];
        let mut octave: BTreeMap<(u8, String), (T, i8)> = BTreeMap::new();
        // Grace notes waiting for the note they lead to, and slurs that began on one of them.
        let mut grace: BTreeMap<Lane, Vec<Grace>> = BTreeMap::new();
        let mut grace_slur: BTreeMap<Lane, String> = BTreeMap::new();
        let lane_of = lanes_of(p);
        for (mi, m) in p
            .children()
            .filter(|n| n.has_tag_name("measure"))
            .enumerate()
        {
            let start = starts[mi];
            let (num, den) = ratios[pi].get(&mi).copied().unwrap_or((1, 1));
            let ticks = |n: i64, div: i64| ticks(n, div) * num / den;
            let (mut at, mut last) = (start, start);
            for n in m.children().filter(|n| n.is_element()) {
                match n.tag_name().name() {
                    "attributes" => {
                        if let Some(d) = int(kid(n, "divisions")) {
                            div = d.clamp(1, LARGE);
                        }
                        for c in n.children().filter(|c| c.is_element()) {
                            match c.tag_name().name() {
                                "transpose" => {
                                    let g = |t| int(kid(c, t)).unwrap_or(0).clamp(-48, 48) as i32;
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
                                        ("G", 2, 1) => Clef::Treble8Up,
                                        ("F", 4, -1) => Clef::Bass8,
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
                                    } else if at == 0 {
                                        part.clefs[no - 1] = cl;
                                    } else {
                                        let v = part.clef_changes.entry(at).or_default();
                                        v.retain(|c| c.0 as usize != no - 1);
                                        v.push((no as u8 - 1, cl));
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
                                        let k = int(kid(c, "fifths")).unwrap_or(0).clamp(-7, 7)
                                            as i32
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
                                "time" if pi > 0 => {
                                    let beats = int(kid(c, "beats"));
                                    let unit = int(kid(c, "beat-type"));
                                    if let (Some(b), Some(u @ 1..)) = (beats, unit) {
                                        let own = meter_of(&c);
                                        let same =
                                            ticks(b.clamp(0, LARGE) * 4, u) == s.meter_at(at).bar();
                                        match own {
                                            Some(m) if same => {
                                                let now = p_meter(&part, &s, at);
                                                if m != now {
                                                    part.meters.insert(at, m);
                                                }
                                            }
                                            _ => skip("instrument with barlines of its own"),
                                        }
                                    }
                                }
                                "time" if pi == 0 => {
                                    let (b, d) = (
                                        kid(c, "beats").unwrap_or_default(),
                                        int(kid(c, "beat-type")).unwrap_or(4),
                                    );
                                    let num: u32 = b
                                        .split('+')
                                        .filter_map(|x| {
                                            x.trim().parse::<u32>().ok().map(|x| x.min(99))
                                        })
                                        .sum();
                                    if num > 0 && num < 65 && [1, 2, 4, 8, 16, 32].contains(&d) {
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
                                _ => {}
                            }
                        }
                    }
                    // Some files back up past the barline to mean "the start of the bar".
                    "backup" => {
                        at = (at - ticks(int(kid(n, "duration")).unwrap_or(0), div)).max(start)
                    }
                    "forward" => at += ticks(int(kid(n, "duration")).unwrap_or(0), div),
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
                            let off = ticks(int(kid(n, "offset")).unwrap_or(0), div);
                            s.chords.insert(at + off, format!("{}{}{}", l(r), q, b));
                            if g("degree").is_some() {
                                skip("altered chord degree");
                            }
                        }
                    }
                    "direction" | "sound" => {
                        let off = ticks(int(kid(n, "offset")).unwrap_or(0), div);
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
                        let told = if n.has_tag_name("sound") {
                            Some(n)
                        } else {
                            n.children().find(|c| c.has_tag_name("sound"))
                        };
                        let told = |k: &str| told.is_some_and(|x| x.attribute(k).is_some());
                        let mut seen: Vec<Sign> = vec![];
                        let mut said = String::new();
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
                                    if let Some(k) = Sign::read(w) {
                                        seen.push(k);
                                    } else if !w.is_empty()
                                        && ["dacapo", "dalsegno", "tocoda", "fine"]
                                            .iter()
                                            .any(|k| told(k))
                                    {
                                        said = w.to_lowercase();
                                    } else if !w.is_empty() {
                                        part.marks.entry(t).or_default().push(Mark::Text(w.into()));
                                    }
                                }
                                "segno" => seen.push(Sign::Segno),
                                "coda" if told("tocoda") || t > start => seen.push(Sign::ToCoda),
                                "coda" => seen.push(Sign::Coda),
                                "dashes" => {
                                    let no = d.attribute("number").unwrap_or("1").to_string();
                                    if d.attribute("type") == Some("stop") {
                                        if let Some((a, w)) = dashes.remove(&no).filter(|x| x.0 < t) {
                                            let ms = part.marks.entry(a).or_default();
                                            ms.retain(|m| *m != Mark::Text(w.clone()));
                                            ms.push(Mark::Hairpin {
                                                grow: crate::signs::swell(&w) == Some(true),
                                                end: t,
                                                words: true,
                                            });
                                        }
                                    } else if let Some(Mark::Text(w)) =
                                        part.marks.get(&t).and_then(|m| {
                                            m.iter().rfind(|m| {
                                                matches!(m, Mark::Text(w) if crate::signs::swell(w).is_some())
                                            })
                                        })
                                    {
                                        dashes.insert(no, (t, w.clone()));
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
                                "pedal" => {
                                    let k = d.attribute("type").unwrap_or("");
                                    match k {
                                        "start" => pedals.push((t, true)),
                                        "stop" | "discontinue" => pedals.push((t, false)),
                                        "change" => {
                                            pedals.push((t, false));
                                            pedals.push((t, true));
                                        }
                                        "continue" | "resume" => {}
                                        _ => skip("unusual pedal"),
                                    }
                                }
                                "octave-shift" => {
                                    let st = int(kid(n, "staff")).unwrap_or(1).clamp(1, 8) as u8;
                                    let no = d.attribute("number").unwrap_or("1").to_string();
                                    let by = match d.attribute("size").unwrap_or("8") {
                                        "8" => 1,
                                        "15" => 2,
                                        "22" => 3,
                                        _ => 0,
                                    };
                                    let k = d.attribute("type").unwrap_or("");
                                    if by == 0 && k != "stop" {
                                        skip("unusual octave line");
                                        continue;
                                    }
                                    let old = match k {
                                        "down" => octave.insert((st - 1, no), (t, by)),
                                        "up" => octave.insert((st - 1, no), (t, -by)),
                                        "stop" => octave.remove(&(st - 1, no)),
                                        _ => None,
                                    };
                                    if let Some((a, shift)) = old.filter(|o| o.0 < t) {
                                        part.marks.entry(a).or_default().push(Mark::Octave {
                                            staff: st - 1,
                                            shift,
                                            end: t,
                                        });
                                    }
                                }
                                "wedge" => match d.attribute("type") {
                                    Some("stop") => {
                                        let no = d.attribute("number").unwrap_or("1");
                                        if let Some((a, grow)) = wedge.remove(no) {
                                            if t > a {
                                                part.marks.entry(a).or_default().push(
                                                    Mark::Hairpin {
                                                        grow,
                                                        end: t,
                                                        words: false,
                                                    },
                                                );
                                            }
                                        }
                                    }
                                    Some(x @ ("crescendo" | "diminuendo")) => {
                                        let no = d.attribute("number").unwrap_or("1").to_string();
                                        if wedge.insert(no, (t, x == "crescendo")).is_some() {
                                            skip("hairpin with no end");
                                        }
                                    }
                                    _ => {}
                                },
                                x => skip(x),
                            }
                        }
                        // What the file says for playing, when its words were not understood.
                        let until = if said.contains("fine") {
                            Until::Fine
                        } else if said.contains("coda") {
                            Until::Coda
                        } else {
                            Until::End
                        };
                        let same = |a: &Sign, b: &Sign| {
                            std::mem::discriminant(a) == std::mem::discriminant(b)
                        };
                        for (k, x) in [
                            ("dacapo", Sign::DaCapo(until)),
                            ("dalsegno", Sign::DalSegno(until)),
                            ("tocoda", Sign::ToCoda),
                            ("fine", Sign::Fine),
                            ("segno", Sign::Segno),
                            ("coda", Sign::Coda),
                        ] {
                            if told(k) && !seen.iter().any(|y| same(&x, y)) {
                                seen.push(x);
                            }
                        }
                        if seen.contains(&Sign::ToCoda) {
                            seen.retain(|x| *x != Sign::Coda);
                        }
                        jumps.extend(seen.into_iter().map(|x| (t, x)));
                    }
                    "barline" => {
                        let t = match n.attribute("location") {
                            Some("left") => start,
                            Some("middle") => at,
                            _ => starts[mi + 1],
                        };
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
                            for c in n.children().filter(|c| c.is_element()) {
                                match c.tag_name().name() {
                                    "segno" => jumps.push((t, Sign::Segno)),
                                    "coda" => jumps.push((t, Sign::Coda)),
                                    _ => {}
                                }
                            }
                            if let Some(b) = b {
                                let old = s.barlines.get(&t).copied();
                                let b = match old {
                                    Some(x) if x.ends() && b.starts() => Barline::RepeatBoth,
                                    Some(x) if x.starts() && b.ends() => Barline::RepeatBoth,
                                    Some(x) if x != Barline::Double && b == Barline::Double => x,
                                    _ => b,
                                };
                                s.barlines.insert(t, b);
                            }
                            for e in n.children().filter(|c| c.has_tag_name("ending")) {
                                let numbers: Vec<u8> = e
                                    .attribute("number")
                                    .unwrap_or("1")
                                    .split(|c: char| !c.is_ascii_digit())
                                    .filter_map(|x| x.parse().ok())
                                    .filter(|x| *x > 0)
                                    .collect();
                                if e.attribute("type") == Some("start") {
                                    ending = Some((t, numbers));
                                } else if let Some((a, numbers)) = ending.take() {
                                    if a < t && !numbers.is_empty() {
                                        let open = e.attribute("type") == Some("discontinue");
                                        s.endings.insert(
                                            a,
                                            Ending {
                                                end: t,
                                                numbers,
                                                open,
                                            },
                                        );
                                    } else {
                                        skip("unusual ending");
                                    }
                                }
                            }
                        }
                    }
                    "note" => {
                        let has = |t: &str| n.children().any(|c| c.has_tag_name(t));
                        // The sounding pitch of this note, if it has one.
                        let transpose = part.transpose;
                        let pitch = |skip: &mut dyn FnMut(&str)| -> Option<Pitch> {
                            if let Some(p) = n.children().find(|c| c.has_tag_name("pitch")) {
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
                                Some(
                                    Pitch::new(
                                        step,
                                        (al as i8).clamp(-2, 2),
                                        int(kid(p, "octave")).unwrap_or(4).clamp(-1, 9) as i8,
                                    )
                                    .transpose(transpose),
                                )
                            } else {
                                n.children().find(|c| c.has_tag_name("unpitched")).map(|u| {
                                    Pitch::new(
                                        STEPS
                                            .iter()
                                            .position(|x| {
                                                Some(x.to_string()) == kid(u, "display-step")
                                            })
                                            .unwrap_or(4)
                                            as u8,
                                        0,
                                        int(kid(u, "display-octave")).unwrap_or(4) as i8,
                                    )
                                })
                            }
                        };
                        let unpitched = has("unpitched");
                        struck |= unpitched;
                        pitched |= has("pitch");
                        let drum = n
                            .children()
                            .find(|c| c.has_tag_name("instrument"))
                            .and_then(|c| c.attribute("id"))
                            .and_then(|i| drums.get(i))
                            .or_else(|| drums.values().next().filter(|_| drums.len() == 1))
                            .copied()
                            .filter(|_| unpitched)
                            .unwrap_or(0);
                        let nts = |t: &str| {
                            n.children()
                                .filter(|c| c.has_tag_name("notations"))
                                .flat_map(|c| c.children())
                                .filter(|c| c.has_tag_name(t))
                                .collect::<Vec<_>>()
                        };
                        let raw = int(kid(n, "duration")).unwrap_or(0);
                        if raw.clamp(-LARGE, LARGE) * Q % div != 0 {
                            skip("rhythm rounded slightly");
                        }
                        let dur = ticks(raw, div);
                        let staff = int(kid(n, "staff")).unwrap_or(1).clamp(1, 8) as u8 - 1;
                        let vname = kid(n, "voice").unwrap_or_else(|| "1".into());
                        let lane = (staff, lane_of.get(&(staff, vname)).copied().unwrap_or(0));
                        if let Some(g) = n.children().find(|c| c.has_tag_name("grace")) {
                            let Some(pitch) = pitch(&mut skip) else {
                                continue;
                            };
                            let list = grace.entry(lane).or_default();
                            if let Some(l) = list.last_mut().filter(|_| has("chord")) {
                                if !l.notes.contains(&pitch) {
                                    l.notes.push(pitch);
                                    l.notes.sort_by_key(|p| (p.dia(), p.alter));
                                }
                                continue;
                            }
                            let (mut slur, mut slur_end) = (false, false);
                            let mut all = nts("slur");
                            all.sort_by_key(|x| x.attribute("type") != Some("stop"));
                            for x in all {
                                let no = x.attribute("number").unwrap_or("1").to_string();
                                match x.attribute("type") {
                                    Some("start") if !grace_slur.contains_key(&lane) => {
                                        grace_slur.insert(lane, no);
                                        slur = true;
                                    }
                                    Some("stop") if grace_slur.get(&lane) == Some(&no) => {
                                        grace_slur.remove(&lane);
                                        slur_end = true;
                                    }
                                    Some("stop")
                                        if !slur_end && !grace_slur.contains_key(&lane) =>
                                    {
                                        slur_end = true;
                                    }
                                    Some("start" | "stop") => skip("second slur on a grace note"),
                                    _ => {}
                                }
                            }
                            for x in ["articulations", "ornaments", "technical", "fermata"] {
                                if !nts(x).is_empty() {
                                    skip("mark on a grace note");
                                }
                            }
                            let value = kid(n, "type")
                                .and_then(|x| TYPES.iter().position(|y| *y == x))
                                .map_or(8, |i| 1 << i);
                            list.push(Grace {
                                notes: vec![pitch],
                                value,
                                slash: g.attribute("slash") == Some("yes"),
                                slur,
                                slur_end,
                                slur_on: false,
                            });
                            continue;
                        }
                        let t = if has("chord") { last } else { at };
                        if !has("chord") {
                            last = at;
                            at += dur;
                        }
                        if dur <= 0 {
                            continue;
                        }
                        let pair = nts("ornaments")
                            .iter()
                            .flat_map(|c| c.children())
                            .find(|c| {
                                c.has_tag_name("tremolo")
                                    && matches!(c.attribute("type"), Some("start" | "stop"))
                            })
                            .map(|c| {
                                let n = c.text().and_then(|x| x.trim().parse::<u8>().ok());
                                (
                                    c.attribute("type") == Some("start"),
                                    n.unwrap_or(3).clamp(1, 4),
                                )
                            });
                        if !has("chord") && pair.is_none() {
                            if let Some(tm) =
                                n.children().find(|c| c.has_tag_name("time-modification"))
                            {
                                let (a, b) = (
                                    int(kid(tm, "actual-notes")).unwrap_or(1).clamp(0, 255) as u8,
                                    int(kid(tm, "normal-notes")).unwrap_or(1).clamp(0, 255) as u8,
                                );
                                if !sane_tuplet(a, b) {
                                    skip("unusual tuplet");
                                } else if a != b {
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
                            if let Some(g) = grace.remove(&lane) {
                                g.iter().for_each(|_| skip("grace note before a rest"));
                                grace_slur.remove(&lane);
                            }
                            tie_from.remove(&lane);
                            continue;
                        }
                        let Some(pitch) = pitch(&mut skip) else {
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
                            drum,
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
                                grace: grace.remove(&lane).unwrap_or_default(),
                                cue: has("cue"),
                                ..Default::default()
                            };
                            for c in nts("articulations")
                                .into_iter()
                                .chain(nts("ornaments"))
                                .flat_map(|x| x.children().collect::<Vec<_>>())
                                .filter(|c| c.is_element())
                            {
                                let name = c.tag_name().name();
                                if let Some(a) = art_of(name) {
                                    if !e.arts.contains(&a) {
                                        e.arts.push(a);
                                    }
                                } else if name == "tremolo" {
                                    let n = c.text().and_then(|x| x.trim().parse::<u8>().ok());
                                    match (c.attribute("type").unwrap_or("single"), n) {
                                        ("single", Some(n @ 1..=4)) => e.tremolo = n,
                                        ("start", _) => e.pair = pair.map_or(3, |p| p.1),
                                        ("stop", _) => {}
                                        _ => skip("unusual tremolo"),
                                    }
                                } else {
                                    skip(name);
                                }
                            }
                            if !nts("fermata").is_empty() {
                                e.arts.push(Art::Fermata);
                            }
                            if !nts("arpeggiate").is_empty() {
                                e.arts.push(Art::Arpeggio);
                            }
                            let mut from_grace = grace_slur.remove(&lane);
                            for x in nts("slur") {
                                let no = x.attribute("number").unwrap_or("1");
                                match x.attribute("type") {
                                    Some("start") => e.slur_start += 1,
                                    Some("stop") if from_grace.as_deref() == Some(no) => {
                                        from_grace = None;
                                    }
                                    Some("stop") => e.slur_stop += 1,
                                    _ => {}
                                }
                            }
                            // The slur carries on past the main note, so it belongs to that note.
                            if from_grace.is_some() {
                                if let Some(g) = e.grace.iter_mut().rfind(|g| g.slur) {
                                    g.slur = false;
                                    g.slur_on = true;
                                }
                                e.slur_start += 1;
                            }
                            for x in ["technical", "glissando", "slide"] {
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
        for _ in &wedge {
            skip("hairpin with no end");
        }
        for _ in &octave {
            skip("octave line with no end");
        }
        for _ in grace.values().flatten() {
            skip("grace note at the end");
        }
        // A part that also has real pitches keeps them all.
        finish_part(&mut part, struck && !pitched, pedals, s.end, &mut skip);
        s.parts.push(part);
    }
    let uncounted: Vec<bool> = parts.first().map_or(vec![], |p| {
        p.children()
            .filter(|n| n.has_tag_name("measure"))
            .map(|m| m.attribute("implicit") == Some("yes"))
            .collect()
    });
    finish_score(&mut s, &starts, &uncounted, jumps);
    only_real_pairs(&mut s, &mut rep);
    crate::file::validate(&s)?;
    Ok((s, rep))
}
/// Put a part that was just read in order: clefs, drums, pedals, doubled signs and joined ties.
pub(crate) fn finish_part(
    part: &mut Part,
    struck: bool,
    mut pedals: Vec<(T, bool)>,
    end: T,
    skip: &mut impl FnMut(&str),
) {
    if part.clefs.is_empty() {
        part.clefs.push(Clef::Treble);
    }
    if struck {
        part.clefs[0] = Clef::Percussion;
        part.family = "Percussion".into();
        // One sort of drum throughout is what the whole part plays.
        let used = drums_used(part);
        let all = part.voices.values().flat_map(|v| v.events.values());
        let told = all.flat_map(|e| &e.notes).all(|n| n.drum > 0);
        part.program = match used.iter().next() {
            Some(d) if used.len() == 1 && told => *d,
            _ => 0,
        };
        let main = part.program;
        for e in part.voices.values_mut().flat_map(|v| v.events.values_mut()) {
            for n in &mut e.notes {
                let usual = if main > 0 {
                    main
                } else {
                    crate::instruments::drum_at(n.pitch)
                };
                if n.drum == usual {
                    n.drum = 0;
                }
            }
        }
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
    // Keep only clefs that really differ from the one before.
    for st in 0..part.clefs.len() as u8 {
        let mut now = part.clefs[st as usize];
        for v in part.clef_changes.values_mut() {
            v.retain(|c| c.0 != st || c.1 != std::mem::replace(&mut now, c.1));
        }
    }
    part.clef_changes.retain(|t, v| !v.is_empty() && *t < end);
    part.clef_changes
        .values_mut()
        .for_each(|v| v.sort_by_key(|c| c.0));
    let staves = part.clefs.len() as u8;
    for ms in part.marks.values_mut() {
        ms.retain(|m| !matches!(m, Mark::Octave { staff, .. } if *staff >= staves));
    }
    // The same sign written on both staves of a piano is one sign.
    for ms in part.marks.values_mut() {
        let all = std::mem::take(ms);
        for m in all {
            if !ms.contains(&m) {
                ms.push(m);
            }
        }
    }
    part.marks.retain(|_, m| !m.is_empty());
    for v in part.voices.values_mut() {
        let odd: Vec<T> = v
            .events
            .iter()
            .filter(|(t, e)| e.pair > 0 && v.pair(**t).is_none_or(|p| p.0 != **t))
            .map(|x| *x.0)
            .collect();
        for t in odd {
            skip("unusual tremolo");
            v.events.get_mut(&t).unwrap().pair = 0;
        }
    }
    // Pedal signs can be written out of order; sorted, each one lasts until the next sign.
    pedals.sort_unstable();
    let mut down: Option<T> = None;
    for (t, press) in pedals.into_iter().chain([(end, false)]) {
        if let Some(a) = down.take().filter(|a| *a < t) {
            let m = part.marks.entry(a).or_default();
            m.push(Mark::Pedal { end: t });
        }
        if press {
            down = Some(t);
        }
    }
    for v in part.voices.values_mut() {
        join_ties(v);
    }
    part.voices.retain(|_, v| !v.is_empty());
}
/// The same for the whole score: signatures, bars of odd lengths and jumps. `starts` has every barline.
/// A tremolo between two notes needs two of one length in one bar, that together make a single written length.
pub(crate) fn only_real_pairs(s: &mut Score, rep: &mut Report) {
    let bars = s.bars();
    let mut lost = 0;
    for v in s.parts.iter_mut().flat_map(|p| p.voices.values_mut()) {
        let shown = |t: T, e: &Event| {
            let b = &bars[bars.partition_point(|b| b.start <= t).max(1) - 1];
            crate::notate::single(2 * e.dur).is_some()
                && v.pair(t)
                    .is_some_and(|(a, _)| a >= b.start && a + 2 * e.dur <= b.end)
        };
        let lone: Vec<T> = v
            .events
            .iter()
            .filter(|(t, e)| e.pair > 0 && !shown(**t, e))
            .map(|x| *x.0)
            .collect();
        lost += lone.len() as u32;
        for t in lone {
            v.events.get_mut(&t).expect("just seen").pair = 0;
        }
    }
    if lost > 0 {
        *rep.skipped
            .entry("tremolo between two notes of an unusual length".into())
            .or_default() += lost;
    }
}
pub(crate) fn finish_score(s: &mut Score, starts: &[T], uncounted: &[bool], jumps: Vec<(T, Sign)>) {
    s.meters.entry(0).or_insert(Meter { num: 4, den: 4 });
    s.keys.entry(0).or_insert(0);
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
    // Bars that do not match their meter keep their own length.
    for (i, w) in starts.windows(2).enumerate() {
        let len = w[1] - w[0];
        let hidden = uncounted.get(i).copied().unwrap_or(false);
        if len <= 0 || (i == 0 && s.pickup > 0) {
            continue;
        }
        if len != s.meter_at(w[0]).bar() || hidden {
            s.odd_bars.insert(
                w[0],
                OddBar {
                    len,
                    counted: !hidden,
                },
            );
        }
    }
    for (t, k) in jumps {
        let v = s.signs.entry(crate::signs::settle(s, k, t)).or_default();
        if !v.contains(&k) {
            v.push(k);
        }
    }
}
fn meter_of(time: &Node) -> Option<Meter> {
    let get = |t: &str| {
        time.children()
            .find(|c| c.has_tag_name(t))
            .and_then(|c| c.text())
    };
    let num: u32 = get("beats")?
        .split('+')
        .filter_map(|x| x.trim().parse::<u32>().ok().map(|x| x.min(99)))
        .sum();
    let den: u8 = get("beat-type")?.trim().parse().ok()?;
    ((1..65).contains(&num) && den.is_power_of_two() && den <= 32).then_some(Meter {
        num: num as u8,
        den,
    })
}
/// The meter a player reads at a moment, so far.
fn p_meter(p: &Part, s: &Score, t: T) -> Meter {
    let shared = s.meters.range(..=t).next_back().map_or(0, |m| *m.0);
    p.meters
        .range(shared..=t)
        .next_back()
        .map_or(s.meter_at(t), |m| m.1.clone())
}
/// Which line of its staff each voice becomes. Voices that mostly live on the staff come first, in
/// number order; ones that only visit from another staff come after them.
fn lanes_of(p: &Node) -> BTreeMap<(u8, String), u8> {
    let mut count: BTreeMap<(u8, String), u32> = BTreeMap::new();
    for n in p.descendants().filter(|n| n.has_tag_name("note")) {
        let kid = |t: &str| {
            n.children()
                .find(|c| c.has_tag_name(t))
                .and_then(|c| c.text())
                .map(str::trim)
        };
        if n.children().any(|c| c.has_tag_name("rest")) {
            continue;
        }
        let staff = kid("staff").and_then(|x| x.parse::<u8>().ok()).unwrap_or(1);
        let voice = kid("voice").unwrap_or("1").to_string();
        *count.entry((staff.clamp(1, 8) - 1, voice)).or_default() += 1;
    }
    let mut order: Vec<_> = count
        .iter()
        .map(|((s, v), n)| {
            let most = count.iter().filter(|x| x.0 .1 == *v).map(|x| *x.1).max();
            let visiting = Some(*n) < most;
            (*s, visiting, v.parse::<u32>().unwrap_or(u32::MAX), v)
        })
        .collect();
    order.sort();
    let mut out: BTreeMap<(u8, String), u8> = BTreeMap::new();
    for (s, _, _, v) in order {
        let n = out.keys().filter(|k| k.0 == s).count();
        out.insert((s, v.clone()), n.min(255) as u8);
    }
    out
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
                && b.arts.iter().all(|x| x.at_end())
                && !a.arts.iter().any(|x| x.at_end())
                && b.grace.is_empty()
                && a.tremolo == b.tremolo
                && a.pair == 0
                && b.pair == 0
                && a.cue == b.cue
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
