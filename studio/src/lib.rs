//! Everything the Descant apps do, without the screens.
//!
//! A screen sends commands as JSON to `Studio::run` and gets the new state back; it asks for drawings
//! with `Studio::picture`. So the computer and the phone behave the same, and all of it can be tested.
#![recursion_limit = "256"]
pub mod demo;
#[cfg(feature = "device")]
pub mod device;
pub mod hear;
pub mod near;
pub mod pdf;
pub mod songs;
pub mod sound;
pub mod view;

use descant_engine::{
    edit::{shift, slice, Edit, Editor},
    engrave::{self, Layout, Options},
    entry, file, harmony, import, instruments, midi,
    model::*,
    musicxml, notate, proof,
};
use rustysynth::SoundFont;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sound::{Desk, Msg, Plan, Status};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{atomic::Ordering, mpsc, Arc, Mutex};

type Res<T> = Result<T, String>;
fn say(e: impl ToString) -> String {
    e.to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Caret {
    pub part: u32,
    pub staff: u8,
    pub voice: u8,
    pub t: T,
}
impl Caret {
    fn lane(&self) -> Lane {
        (self.staff, self.voice)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Selection {
    pub from: T,
    pub to: T,
    pub staves: Vec<(u32, u8)>,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct New {
    pub title: String,
    pub composer: String,
    pub instruments: Vec<String>,
    pub key: i8,
    pub num: u8,
    pub den: u8,
    pub tempo: u32,
    pub bars: u32,
    pub pickup: T,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Paper {
    pub part: Option<u32>,
    /// "letter", "a4" or "tabloid"
    pub paper: String,
    /// Staff height in millimetres; 0 chooses one that suits the score.
    pub staff: f64,
    pub concert: bool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Cmd {
    /// Nothing but the current state.
    Look,
    // Songs
    Folder {
        path: String,
    },
    Songs,
    New(New),
    Sample {
        name: String,
    },
    Open {
        path: String,
    },
    Save,
    Export {
        path: String,
        #[serde(default)]
        page: Paper,
    },
    Parts {
        folder: String,
        #[serde(default)]
        page: Paper,
    },
    DeleteSong {
        path: String,
    },
    Title {
        title: String,
        composer: String,
    },
    // Getting around
    Click {
        view: String,
        page: usize,
        x: f64,
        y: f64,
        #[serde(default)]
        extend: bool,
        #[serde(default)]
        write: bool,
    },
    Sweep {
        view: String,
        page: usize,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
    },
    Move {
        by: i32,
        #[serde(default)]
        unit: String,
        #[serde(default)]
        extend: bool,
    },
    Staff {
        by: i32,
    },
    Voice {
        n: u8,
    },
    Goto {
        t: T,
        #[serde(default)]
        part: Option<u32>,
    },
    All,
    Clear,
    // Notes
    Note {
        step: u8,
        #[serde(default)]
        chord: bool,
        /// Exactly this one, counted in steps from the C below the lowest, instead of the nearest.
        #[serde(default)]
        exact: Option<i32>,
    },
    Rest,
    Digit {
        n: u8,
    },
    Length {
        base: u32,
    },
    Dot,
    Triplet,
    Alter {
        by: i8,
    },
    Shift {
        steps: i32,
        #[serde(default)]
        semis: i32,
        #[serde(default)]
        merge: bool,
    },
    Delete {
        #[serde(default)]
        back: bool,
    },
    Tie,
    Slur,
    Art {
        name: String,
    },
    Tremolo {
        n: u8,
    },
    /// Back and forth between this note and the next.
    Pair {
        n: u8,
    },
    /// Strike this percussion instrument, by its General MIDI key.
    Drum {
        key: u8,
        #[serde(default)]
        chord: bool,
    },
    Grace,
    Transpose {
        steps: i32,
        semis: i32,
        #[serde(default)]
        with_key: bool,
    },
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
    // Words and signs
    Lyric {
        verse: u8,
        text: String,
        #[serde(default)]
        hyphen: bool,
        #[serde(default)]
        go: i32,
    },
    Chord {
        text: String,
        #[serde(default)]
        go: i32,
    },
    Suggest,
    Accept {
        chords: Vec<(T, String)>,
    },
    Dynamic {
        text: String,
    },
    Hairpin {
        grow: bool,
        /// Written "cresc." or "dim." instead of drawn.
        #[serde(default)]
        words: bool,
    },
    /// "Segno", "Coda", "To Coda", "Fine", "D.S. al Coda" and so on; nothing takes them away.
    Jump {
        text: String,
    },
    Text {
        text: String,
    },
    Pedal,
    Octave {
        shift: i8,
    },
    Rehearsal {
        text: String,
    },
    Tempo {
        bpm: u32,
    },
    Meter {
        num: u8,
        den: u8,
        /// Only for the instrument with the caret. No beats: back to the meter of the others.
        #[serde(default)]
        own: bool,
    },
    Key {
        fifths: i8,
    },
    Clef {
        name: String,
    },
    Barline {
        kind: String,
    },
    Ending {
        numbers: Vec<u8>,
    },
    // Bars and players
    AddBars {
        n: u32,
        #[serde(default)]
        before: bool,
    },
    DeleteBars,
    Instruments,
    AddPart {
        name: String,
    },
    DropPart {
        part: u32,
    },
    MovePart {
        part: u32,
        by: i32,
    },
    RenamePart {
        part: u32,
        name: String,
        short: String,
    },
    Concert {
        on: bool,
    },
    Proofread,
    // Takes
    NewTake,
    Take {
        id: u32,
        n: usize,
        #[serde(default)]
        play: bool,
    },
    NameTake {
        id: u32,
        n: usize,
        name: String,
    },
    DropTake {
        id: u32,
        n: usize,
    },
    KeepTake {
        id: u32,
    },
    Typed {
        text: String,
    },
    // Sound
    Sounds {
        path: String,
    },
    Play {
        #[serde(default)]
        again: bool,
        #[serde(default)]
        from_start: bool,
    },
    Stop,
    Speed {
        percent: u32,
    },
    Metronome {
        on: bool,
    },
    Room {
        kind: u8,
    },
    Place {
        player: usize,
        x: i16,
        y: i16,
        #[serde(default)]
        done: bool,
    },
    Solo {
        player: Option<usize>,
    },
    Listen {
        on: bool,
    },
    Record {
        on: bool,
    },
    Hum {
        on: bool,
    },
    // Sending songs to another device
    Near {
        on: bool,
        #[serde(default)]
        name: String,
    },
    NearCall {
        address: String,
    },
    NearAgree,
    NearSend {
        paths: Vec<String>,
    },
    NearLeave,
}

/// Keys arriving from MIDI keyboards: where the music was, and the message.
type Keys = Arc<Mutex<Vec<(T, [u8; 3])>>>;
/// Where recording began, and each key: when, which, and whether it went down.
type Recording = (T, Vec<(T, u8, bool)>);
/// Straight to the speakers, and the player that keyboards sound as.
type Live = Arc<Mutex<Option<(mpsc::Sender<Msg>, usize)>>>;
enum Copied {
    None,
    /// Length, then music by how many staves below the first, and voice.
    Music(T, Vec<(usize, u8, Voice)>),
}
pub struct Studio {
    ed: Editor,
    path: Option<PathBuf>,
    folder: Option<PathBuf>,
    dirty: bool,
    rev: u64,
    caret: Caret,
    /// The note that lengths, signs and arrows apply to.
    on: Option<T>,
    /// It was only just written, so the caret stands after it.
    fresh: bool,
    head: Option<usize>,
    sel: Option<Selection>,
    anchor: Option<Caret>,
    base: u32,
    dots: u8,
    triplet: bool,
    digits: u32,
    concert: bool,
    copied: Copied,
    typed: bool,
    merging: bool,
    views: HashMap<String, Arc<Layout>>,
    // Sound
    font: Option<Arc<SoundFont>>,
    out: Option<(mpsc::Sender<Msg>, u32)>,
    pub status: Arc<Status>,
    #[cfg(feature = "device")]
    speakers: Option<device::Speakers>,
    #[cfg(feature = "device")]
    mic: Option<device::Microphone>,
    #[cfg(feature = "device")]
    boards: device::Keyboards,
    loaded: u64,
    lineup: Vec<sound::Player>,
    solo: Option<usize>,
    speed: u32,
    click: bool,
    keys: Keys,
    /// Which keyboard keys are down, and who they are playing.
    down: Vec<u8>,
    listen: bool,
    record: Option<Recording>,
    humming: bool,
    live: Live,
    near_by: Option<near::Near>,
}
impl Default for Studio {
    fn default() -> Self {
        Self::new()
    }
}

fn mark_name(m: &Mark) -> &'static str {
    match m {
        Mark::Dynamic(_) => "dynamic",
        Mark::Text(_) => "text",
        Mark::Hairpin { .. } => "hairpin",
        Mark::Pedal { .. } => "pedal",
        Mark::Octave { .. } => "octave",
    }
}
/// The score without empty bars left over at the end, which are there to write in.
pub fn trimmed(s: &Score) -> Score {
    let mut last = 0;
    for p in &s.parts {
        for v in p.voices.values() {
            last = last.max(v.events.iter().next_back().map_or(0, |(t, e)| t + e.dur));
        }
        for (t, m) in &p.marks {
            last = last.max(*t + 1);
            for m in m {
                if let Mark::Hairpin { end, .. } | Mark::Pedal { end } | Mark::Octave { end, .. } =
                    m
                {
                    last = last.max(*end);
                }
            }
        }
    }
    let edge = |m: Option<(&T, &String)>| m.map_or(0, |x| *x.0 + 1);
    last = last
        .max(edge(s.chords.iter().next_back()))
        .max(edge(s.rehearsal.iter().next_back()))
        .max(s.barlines.keys().next_back().copied().unwrap_or(0))
        .max(s.endings.values().map(|e| e.end).max().unwrap_or(0));
    if last == 0 {
        return s.clone();
    }
    let end = s
        .bars()
        .iter()
        .find(|b| b.end >= last)
        .map_or(s.end, |b| b.end);
    let mut s = s.clone();
    s.end = end;
    s
}

impl Studio {
    pub fn new() -> Studio {
        Studio {
            ed: Editor::new(Score::default()),
            path: None,
            folder: None,
            dirty: false,
            rev: 1,
            caret: Caret {
                part: 0,
                staff: 0,
                voice: 0,
                t: 0,
            },
            on: None,
            fresh: false,
            head: None,
            sel: None,
            anchor: None,
            base: 4,
            dots: 0,
            triplet: false,
            digits: 0,
            concert: false,
            copied: Copied::None,
            typed: false,
            merging: false,
            views: HashMap::new(),
            font: None,
            out: None,
            status: Arc::default(),
            #[cfg(feature = "device")]
            speakers: None,
            #[cfg(feature = "device")]
            mic: None,
            #[cfg(feature = "device")]
            boards: Default::default(),
            loaded: 0,
            lineup: vec![],
            solo: None,
            speed: 100,
            click: false,
            keys: Default::default(),
            down: vec![],
            listen: true,
            record: None,
            humming: false,
            live: Default::default(),
            near_by: None,
        }
    }
    pub fn score(&self) -> &Score {
        self.ed.score()
    }
    pub fn caret(&self) -> Caret {
        self.caret
    }

    /// Do one command. The answer always holds the state, and `error` when it could not be done.
    pub fn run(&mut self, cmd: &str) -> String {
        let r = serde_json::from_str::<Cmd>(cmd)
            .map_err(|e| format!("command not understood: {e}"))
            .and_then(|c| self.act(c));
        self.settle();
        let mut v = self.state();
        match r {
            Ok(Value::Null) => {}
            Ok(x) => v["answer"] = x,
            Err(e) => v["error"] = json!(e),
        }
        v.to_string()
    }

    // ---- What the screen shows ----

    fn part(&self) -> Option<&Part> {
        self.score().part(self.caret.part)
    }
    /// Sounding pitch to the pitch on the page.
    fn shown(&self, p: &Part) -> Interval {
        if !self.concert || p.transpose.steps % 7 == 0 {
            p.transpose.inverse()
        } else {
            Interval::default()
        }
    }
    fn shown_key(&self, p: &Part, t: T) -> i8 {
        let k = self.score().key_at(t);
        if self.concert {
            k
        } else {
            musicxml::written_key(k, p)
        }
    }
    /// A chord name as the top player reads it.
    fn shown_chord(&self, c: &str) -> String {
        let iv = self.score().parts.first().map(|p| self.shown(p));
        harmony::transpose(c, iv.unwrap_or_default())
    }
    fn event(&self) -> Option<(T, &Event)> {
        let t = self.on?;
        let v = self.part()?.voices.get(&self.caret.lane())?;
        v.events.get(&t).map(|e| (t, e))
    }
    fn state(&self) -> Value {
        let s = self.score();
        let bars = s.bars();
        let bar = bars
            .partition_point(|b| b.start <= self.caret.t.min(s.end - 1))
            .max(1)
            - 1;
        let here = self.part();
        let note = self.event().zip(here).map(|((t, e), p)| {
            let iv = self.shown(p);
            json!({
                "t": t, "dur": e.dur,
                "names": e.notes.iter().map(|n| if p.unpitched() {
                    instruments::drum_name(p.drum(n)).to_string()
                } else {
                    n.pitch.transpose(iv).name()
                }).collect::<Vec<_>>(),
                "pair": e.pair,
                "drums": e.notes.iter().filter(|_| p.unpitched()).map(|n| p.drum(n)).collect::<Vec<_>>(),
                "arts": e.arts, "tie": e.notes.iter().any(|n| n.tie), "tremolo": e.tremolo,
                "grace": !e.grace.is_empty(), "slur": e.slur_start > 0,
                "lyrics": e.lyrics,
            })
        });
        let at = self.on.unwrap_or(self.caret.t);
        let marks: Vec<Value> = here
            .and_then(|p| p.marks.get(&at))
            .map(|m| {
                m.iter()
                    .map(|m| {
                        let text = match m {
                            Mark::Dynamic(x) | Mark::Text(x) => x.as_str(),
                            _ => "",
                        };
                        json!({"kind": mark_name(m), "text": text})
                    })
                    .collect()
            })
            .unwrap_or_default();
        let focus = self.focus();
        json!({
            "rev": self.rev,
            "title": s.title, "composer": s.composer,
            "path": self.path.as_ref().map(|p| p.to_string_lossy()),
            "dirty": self.dirty,
            "undo": self.ed.undo_label(), "redo": self.ed.redo_label(),
            "caret": self.caret, "on": self.on, "fresh": self.fresh,
            "sel": self.sel,
            "bar": bars.get(bar).map_or(0, |b| b.number), "bars": bars.len(), "end": s.end,
            "beat": bars.get(bar).map_or(1.0, |b| {
                let unit = WHOLE / b.meter.den as T;
                (self.caret.t - b.start + b.shift) as f64 / unit as f64 + 1.0
            }),
            "drums": here.is_some_and(|p| p.unpitched() && p.program == 0),
            "near_by": self.near_by.as_ref().map(|n| n.state()),
            "key": s.key_at(self.caret.t),
            "meter": [s.meter_at(self.caret.t).num, s.meter_at(self.caret.t).den],
            "tempo": s.tempos.range(..=self.caret.t).next_back().map_or(96, |x| *x.1),
            "base": self.base, "dots": self.dots, "triplet": self.triplet,
            "note": note, "marks": marks,
            "chord": s.chords.get(&at).map(|c| self.shown_chord(c)),
            "rehearsal": s.rehearsal.get(&bars.get(bar).map_or(0, |b| b.start)),
            "parts": s.parts.iter().map(|p| json!({
                "id": p.id, "name": p.name, "short": p.short, "staves": p.clefs.len(),
                "voices": self.voices(p).iter()
                    .map(|l| json!({"lane": l, "name": sound::voice_name(p, *l)})).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "takes": s.takes.iter().map(|(id, t)| json!({
                "id": id, "from": t.from, "to": t.to, "names": t.names, "active": t.active, "parts": t.parts,
            })).collect::<Vec<_>>(),
            "focus": focus,
            "concert": self.concert,
            "transposes": s.parts.iter().any(|p| p.transpose.steps % 7 != 0),
            "players": sound::players(s).iter().map(|p| json!({
                "part": p.part, "name": p.name, "x": p.place.0, "y": p.place.1,
            })).collect::<Vec<_>>(),
            "room": if s.room.kind == 0 { 1 } else { s.room.kind - 1 },
            "near": self.near().dia(), "solo": self.solo, "speed": self.speed, "metronome": self.click,
            "sound": self.out.is_some() && self.font.is_some(),
            "keyboards": self.keyboards(), "listen": self.listen,
            "recording": self.record.is_some(), "humming": self.humming,
            "copied": !matches!(self.copied, Copied::None),
        })
    }
    fn keyboards(&self) -> Vec<String> {
        #[cfg(feature = "device")]
        return self.boards.names();
        #[cfg(not(feature = "device"))]
        vec![]
    }
    /// Voices in use, and the ones a choir always has.
    fn voices(&self, p: &Part) -> Vec<Lane> {
        let mut v: Vec<Lane> = p.voices.keys().copied().collect();
        v.extend((0..p.clefs.len() as u8).map(|s| (s, 0)));
        if p.name == "Choir" {
            v.extend([(0, 1), (1, 1)]);
        }
        if p.id == self.caret.part {
            v.push(self.caret.lane());
        }
        v.sort();
        v.dedup();
        v
    }
    fn focus(&self) -> Option<u32> {
        let near = |s: &TakeSet| {
            s.parts.contains(&self.caret.part) && self.caret.t >= s.from && self.caret.t <= s.to
        };
        let same = |s: &TakeSet| {
            s.parts.contains(&self.caret.part)
                && self
                    .sel
                    .as_ref()
                    .is_some_and(|x| x.from == s.from && x.to == s.to)
        };
        let sets = &self.score().takes;
        sets.iter()
            .find(|x| same(x.1))
            .or_else(|| {
                sets.iter()
                    .filter(|x| near(x.1))
                    .min_by_key(|x| (self.caret.t == x.1.to, x.1.to - x.1.from))
            })
            .map(|x| *x.0)
    }

    /// The score and page settings behind a view. `ribbon`, `page`, `page:PART` or `take:SET:N`.
    pub fn plan(&self, view: &str) -> (Score, Options) {
        let mut o = Options {
            concert: self.concert,
            ..Default::default()
        };
        let s = self.score();
        if let Some(rest) = view.strip_prefix("take:") {
            let mut n = rest.split(':').filter_map(|x| x.parse::<usize>().ok());
            let set = n.next().and_then(|id| s.takes.get(&(id as u32)));
            if let Some((set, n)) = set.zip(n.next()) {
                o.ribbon = true;
                return (self.preview(set, n), o);
            }
        }
        if view == "ribbon" {
            o.ribbon = true;
            return (s.clone(), o);
        }
        let mut page = Paper::default();
        if let Some(p) = view.strip_prefix("page:") {
            page.part = p.parse().ok();
        }
        page.concert = self.concert;
        let t = trimmed(s);
        let o = paper(&t, &page);
        (t, o)
    }
    /// Keep a finished layout so that clicks on it can be understood.
    pub fn keep(&mut self, view: &str, l: Arc<Layout>) {
        if !view.starts_with("take:") {
            self.views.insert(view.into(), l);
        }
    }
    pub fn picture(&mut self, view: &str) -> Vec<u8> {
        let (s, o) = self.plan(view);
        let l = Arc::new(engrave::layout(&s, &o));
        let b = view::encode(&l, &s);
        self.keep(view, l);
        b
    }
    fn preview(&self, set: &TakeSet, n: usize) -> Score {
        let s = self.score();
        let len = set.to - set.from;
        let mut o = Score {
            end: len,
            keys: BTreeMap::from([(0, s.key_at(set.from))]),
            meters: BTreeMap::from([(0, s.meter_at(set.from))]),
            tempos: BTreeMap::new(),
            ..Default::default()
        };
        let bars = s.bars();
        let first = &bars[bars.partition_point(|b| b.start <= set.from).max(1) - 1];
        if first.end - set.from != first.meter.bar() && first.end < set.to {
            o.pickup = first.end - set.from;
        }
        // What is in the score now is the active take, with every change made since.
        let now = n == set.active;
        for &id in set.parts.iter().take(2) {
            let Some(p) = s.part(id) else { continue };
            let mut p = p.clone();
            let mut voices = BTreeMap::new();
            if now {
                for (l, v) in &p.voices {
                    voices.insert(*l, shift(slice(v, set.from, set.to), -set.from));
                }
            } else if let Some(c) = set.clips.get(n) {
                for (_, l, v) in c.lanes.iter().filter(|l| l.0 == id) {
                    voices.insert(*l, v.clone());
                }
            }
            voices.retain(|_, v| !v.is_empty());
            for v in voices.values_mut() {
                for (t, e) in v.events.iter_mut() {
                    e.dur = e.dur.min((len - t).max(1));
                }
            }
            p.voices = voices;
            p.marks.clear();
            p.clef_changes.clear();
            o.parts.push(p);
        }
        o.chords = if now {
            s.chords
                .range(set.from..set.to)
                .map(|(t, c)| (t - set.from, c.clone()))
                .collect()
        } else {
            set.clips
                .get(n)
                .map(|c| c.chords.clone())
                .unwrap_or_default()
        };
        o
    }

    // ---- Doing things ----

    fn changed(&mut self) {
        self.rev += 1;
        self.dirty = true;
        self.settle();
        if self.status.playing.load(Ordering::Relaxed) {
            self.load();
        }
    }
    /// Keep the caret and the selection inside the score.
    fn settle(&mut self) {
        let s = self.ed.score();
        let end = s.end;
        if s.part(self.caret.part).is_none() {
            self.caret.part = s.parts.first().map_or(0, |p| p.id);
            self.caret.staff = 0;
            self.caret.voice = 0;
        }
        let staves = s.part(self.caret.part).map_or(1, |p| p.clefs.len() as u8);
        self.caret.staff = self.caret.staff.min(staves.saturating_sub(1));
        self.caret.t = self.caret.t.clamp(0, end);
        let lane = self.caret.lane();
        let v = s.part(self.caret.part).and_then(|p| p.voices.get(&lane));
        if !self
            .on
            .is_some_and(|t| v.is_some_and(|v| v.events.contains_key(&t)))
        {
            self.on = None;
            self.fresh = false;
        }
        if let Some(x) = &mut self.sel {
            x.to = x.to.min(end);
            x.staves.retain(|q| s.part(q.0).is_some());
            if x.from >= x.to || x.staves.is_empty() {
                self.sel = None;
            }
        }
    }
    fn commit(&mut self, label: &str, edits: Vec<Edit>) -> Res<()> {
        self.ed.commit(label, edits).map_err(say)?;
        self.changed();
        Ok(())
    }
    fn load_score(&mut self, s: Score, path: Option<PathBuf>) {
        let _ = self.send(Msg::Stop);
        let staff = s.parts.first();
        self.caret = Caret {
            part: staff.map_or(0, |p| p.id),
            staff: 0,
            voice: 0,
            t: 0,
        };
        self.ed = Editor::new(s);
        self.path = path;
        self.dirty = false;
        self.on = None;
        self.sel = None;
        self.anchor = None;
        self.solo = None;
        self.typed = false;
        self.record = None;
        self.triplet = false;
        self.base = 4;
        self.dots = 0;
        self.digits = 0;
        self.fresh = false;
        self.views.clear();
        self.lineup.clear();
        self.status.at.store(0, Ordering::Relaxed);
        self.rev += 1;
        self.at_caret();
    }
    fn len(&self) -> T {
        let d = WHOLE / self.base as T;
        let mut len = d;
        for i in 1..=self.dots {
            len += d >> i;
        }
        len
    }
    fn at_caret(&mut self) {
        let c = self.caret;
        let v = self.part().and_then(|p| p.voices.get(&c.lane()));
        self.on = v
            .and_then(|v| v.events.range(..=c.t).next_back())
            .filter(|(t, e)| **t + e.dur > c.t)
            .map(|x| *x.0);
        if let Some(t) = self.on {
            self.caret.t = t;
        }
        self.fresh = false;
        self.head = None;
    }
    /// The notes a command applies to: everything selected, or the current note.
    fn targets(&self) -> Vec<(u32, Lane, T)> {
        let Some(x) = &self.sel else {
            return self
                .event()
                .map(|(t, _)| vec![(self.caret.part, self.caret.lane(), t)])
                .unwrap_or_default();
        };
        let mut v = vec![];
        for &(id, staff) in &x.staves {
            if let Some(p) = self.score().part(id) {
                for (&l, m) in p.voices.iter().filter(|l| l.0 .0 == staff) {
                    v.extend(m.events.range(x.from..x.to).map(|e| (id, l, *e.0)));
                }
            }
        }
        v
    }
    /// Change notes in place as one undo step.
    fn change(&mut self, label: &str, mut f: impl FnMut(&Part, T, &mut Event)) -> Res<()> {
        let at = self.targets();
        if at.is_empty() {
            return Err("select a note first".into());
        }
        let mut edits = vec![];
        for (part, lane, t) in at {
            let p = self.score().part(part).ok_or("no such part")?;
            let mut music = slice(&p.voices[&lane], t, t + 1);
            f(p, t, music.events.get_mut(&t).ok_or("no such note")?);
            edits.push(Edit::Voice {
                part,
                lane,
                from: t,
                to: t + 1,
                music,
            });
        }
        self.commit(label, edits)
    }
    fn passage(&self) -> (T, T) {
        if let Some(x) = &self.sel {
            return (x.from, x.to);
        }
        match self.event() {
            Some((t, e)) => (t, t + e.dur),
            None => (self.caret.t, self.caret.t + self.len()),
        }
    }
    fn bar_at(&self, t: T) -> Bar {
        let b = self.score().bars();
        let i = b.partition_point(|b| b.start <= t).max(1) - 1;
        b[i.min(b.len() - 1)].clone()
    }
    /// Whole bars touched by the selection, or the bar with the caret.
    fn bars_touched(&self) -> (T, T) {
        let (a, b) = self
            .sel
            .as_ref()
            .map_or((self.caret.t, self.caret.t), |s| (s.from, s.to - 1));
        (
            self.bar_at(a.min(self.score().end - 1)).start,
            self.bar_at(b.min(self.score().end - 1))
                .end
                .min(self.score().end),
        )
    }

    // ---- Writing ----

    /// Where the next note goes, and how long it is there.
    fn slot(&self) -> (T, T, Option<Tuplet>) {
        let c = self.caret;
        let len = self.len();
        let v = self.part().and_then(|p| p.voices.get(&c.lane()));
        let inside = v
            .and_then(|v| v.tuplets.range(..=c.t).next_back())
            .filter(|(s, x)| c.t < **s + x.dur);
        if let Some((&s, x)) = inside {
            let d = len * x.normal as T / x.actual as T;
            return (c.t, d.min(s + x.dur - c.t), None);
        }
        if self.triplet {
            let t = Tuplet {
                actual: 3,
                normal: 2,
                dur: 2 * len,
            };
            return (c.t, len * 2 / 3, Some(t));
        }
        (c.t, len, None)
    }
    fn put(&mut self, pitches: &[Pitch]) -> Res<()> {
        if self.part().is_none() {
            return Err("add an instrument first".into());
        }
        let (t, dur, new) = self.slot();
        self.put_at(
            t,
            dur,
            new,
            (!pitches.is_empty()).then(|| Event::new(dur, pitches)),
        )?;
        self.caret.t = t + dur;
        self.fresh = !pitches.is_empty();
        self.on = self.fresh.then_some(t);
        self.head = None;
        self.sel = None;
        self.room_to_write()
    }
    /// What a key strikes for the player with the caret: a triangle player has only a triangle.
    fn struck(&self, key: u8) -> Option<u8> {
        let p = self.part().filter(|p| p.unpitched())?;
        Some(if p.program > 0 {
            p.program
        } else {
            key.clamp(27, 87)
        })
    }
    fn put_drum(&mut self, key: u8) -> Res<()> {
        self.put(&[instruments::drum_place(key)])?;
        // Two instruments can share a place on the staff, so the note says which it is.
        self.change("Write notes", |_, _, e| {
            for n in &mut e.notes {
                n.drum = key;
            }
        })?;
        self.ed.merge_last("Write notes");
        Ok(())
    }
    /// There is always an empty bar to go on in.
    fn room_to_write(&mut self) -> Res<()> {
        if self.caret.t >= self.score().end {
            let e = self.score().end;
            let more = self.score().meter_at(e).bar();
            let label = self.ed.undo_label().unwrap_or("Write notes").to_string();
            self.ed
                .commit(&label, vec![Edit::End(e + more)])
                .map_err(say)?;
            self.ed.merge_last(&label);
            self.changed();
        }
        Ok(())
    }
    fn put_at(&mut self, t: T, dur: T, new: Option<Tuplet>, e: Option<Event>) -> Res<()> {
        let (part, lane) = (self.caret.part, self.caret.lane());
        let empty = Voice::default();
        let v = self
            .part()
            .and_then(|p| p.voices.get(&lane))
            .unwrap_or(&empty);
        let inside = v
            .tuplets
            .range(..=t)
            .next_back()
            .is_some_and(|(s, x)| t < s + x.dur && t + dur <= s + x.dur);
        if inside && new.is_none() {
            // Within a tuplet everything else stays; what is written over goes.
            let from = v
                .events
                .range(..t)
                .next_back()
                .filter(|(s, x)| *s + x.dur > t)
                .map_or(t, |x| *x.0);
            let mut music = slice(v, from, t + dur);
            if let Some(h) = music.events.get_mut(&from).filter(|_| from < t) {
                h.dur = t - from;
            }
            music.events.retain(|x, _| *x < t);
            music.events.extend(e.map(|e| (t, e)));
            return self.commit(
                "Write notes",
                vec![Edit::Voice {
                    part,
                    lane,
                    from,
                    to: t + dur,
                    music,
                }],
            );
        }
        let mut music = Voice::default();
        music.events.extend(e.map(|e| (0, e)));
        music.tuplets.extend(new.map(|x| (0, x)));
        self.ed
            .write_over(part, lane, t, new.map_or(dur, |x| x.dur.max(dur)), music)
            .map_err(say)?;
        self.changed();
        Ok(())
    }
    /// The note before the caret, or the middle of the staff.
    fn near(&self) -> Pitch {
        let Some(p) = self.part() else {
            return Pitch::new(0, 0, 5);
        };
        let iv = self.shown(p);
        let last = p.voices.get(&self.caret.lane()).and_then(|v| {
            v.events
                .range(..self.caret.t)
                .next_back()
                .or(v.events.range(self.caret.t..).next())
                .map(|x| x.1.notes[x.1.notes.len() - 1].pitch.transpose(iv))
        });
        last.unwrap_or_else(|| {
            let d = p
                .clef_line(self.caret.staff)
                .range(..=self.caret.t)
                .next_back()
                .map_or(34, |c| c.1.bottom() + 4);
            Pitch::new(d.rem_euclid(7) as u8, 0, d.div_euclid(7) as i8)
        })
    }
    /// A letter on this staff, as the pitch it sounds.
    fn letter(&self, d: i32, t: T) -> Res<Pitch> {
        let p = self.part().ok_or("add an instrument first")?;
        if !(0..=70).contains(&d) {
            return Err("that note is out of range".into());
        }
        let step = d.rem_euclid(7) as u8;
        let key = self.shown_key(p, t);
        let w = Pitch::new(step, notate::key_alter(key, step), d.div_euclid(7) as i8);
        Ok(w.transpose(self.shown(p).inverse()))
    }
    fn tap(&mut self) {
        if self.status.playing.load(Ordering::Relaxed) {
            return;
        }
        let Some(keys) = self.event().map(|(_, e)| {
            let one = self.head.and_then(|h| e.notes.get(h));
            one.map_or_else(
                || {
                    e.notes
                        .iter()
                        .map(|n| n.pitch.midi().clamp(0, 127) as u8)
                        .collect()
                },
                |n| vec![n.pitch.midi().clamp(0, 127) as u8],
            )
        }) else {
            return;
        };
        if self.ready().is_ok() {
            let i = self.player();
            let _ = self.send(Msg::Tap(i, keys));
        }
    }
    /// Write `len` again from the note just written, as `e8` does.
    fn resize(&mut self) -> Res<()> {
        let Some((t, e)) = self.event().map(|(t, e)| (t, e.clone())) else {
            return Ok(());
        };
        if self.sel.is_some() {
            return Ok(());
        }
        let fresh = self.fresh;
        let back = std::mem::replace(&mut self.caret.t, t);
        let (_, dur, new) = self.slot();
        if dur == e.dur && new.is_none() {
            self.caret.t = back;
            return Ok(());
        }
        let mut n = e;
        // A shorter note leaves a rest where the rest of it was.
        let span = n.dur.max(dur);
        n.dur = dur;
        self.put_at(t, span, new, Some(n))?;
        self.on = Some(t);
        self.fresh = fresh;
        self.caret.t = if fresh { t + dur } else { t };
        if fresh {
            self.ed.merge_last("Write notes");
        }
        self.room_to_write()
    }
    fn delete(&mut self, back: bool) -> Res<()> {
        if let Some(x) = self.sel.clone() {
            let mut edits = vec![];
            for &(part, staff) in &x.staves {
                let p = self.score().part(part).ok_or("no such part")?;
                for (&lane, v) in p.voices.iter().filter(|l| l.0 .0 == staff) {
                    // A tuplet only partly selected keeps its frame.
                    let mut music = Voice::default();
                    for (&t, y) in v.tuplets.range(x.from..x.to) {
                        if t + y.dur > x.to {
                            music.tuplets.insert(t, *y);
                        }
                    }
                    edits.push(Edit::Voice {
                        part,
                        lane,
                        from: x.from,
                        to: x.to,
                        music,
                    });
                }
            }
            self.commit("Delete", edits)?;
            self.caret.t = x.from;
            self.on = None;
            return Ok(());
        }
        if back && !self.fresh && self.on.is_none() {
            // An empty place: step back over it.
            let t = self.caret.t;
            self.step(-1)?;
            if self.on.is_none() || self.caret.t == t {
                return Ok(());
            }
        }
        let Some((t, _)) = self.event() else {
            return Ok(());
        };
        let (part, lane) = (self.caret.part, self.caret.lane());
        let p = self.part().ok_or("no such part")?;
        let v = &p.voices[&lane];
        // One note of a chord, if that is what was clicked.
        let one = self
            .head
            .filter(|h| v.events[&t].notes.len() > 1 && *h < v.events[&t].notes.len());
        let mut music = slice(v, t, t + 1);
        if let Some(h) = one {
            music.events.get_mut(&t).unwrap().notes.remove(h);
        } else {
            music.events.clear();
            // The last note of a tuplet takes the bracket with it.
            if let Some((&s, x)) = v.tuplets.range(..=t).next_back() {
                if t < s + x.dur && v.events.range(s..s + x.dur).count() == 1 {
                    let from = s.min(t);
                    self.commit(
                        "Delete",
                        vec![Edit::Voice {
                            part,
                            lane,
                            from,
                            to: s + x.dur,
                            music: Voice::default(),
                        }],
                    )?;
                    self.caret.t = t;
                    self.on = None;
                    return Ok(());
                }
            }
        }
        self.commit(
            "Delete",
            vec![Edit::Voice {
                part,
                lane,
                from: t,
                to: t + 1,
                music,
            }],
        )?;
        self.caret.t = t;
        self.head = None;
        self.at_caret();
        Ok(())
    }

    // ---- Moving ----

    fn step(&mut self, by: i32) -> Res<()> {
        let c = self.caret;
        let len = self.len();
        let empty = Voice::default();
        let end = self.score().end;
        let bar = self.bar_at(c.t.min(end - 1));
        let before = self.bar_at((c.t - 1).max(0));
        let v = self
            .part()
            .and_then(|p| p.voices.get(&c.lane()))
            .unwrap_or(&empty);
        let to = if by > 0 {
            match v
                .events
                .range(..=c.t)
                .next_back()
                .filter(|(t, e)| **t + e.dur > c.t)
            {
                Some((t, e)) => t + e.dur,
                None => {
                    let next = v.events.range(c.t + 1..).next().map_or(end, |x| *x.0);
                    (c.t + len).min(next).min(bar.end)
                }
            }
        } else {
            match v.events.range(..c.t).next_back() {
                Some((t, e)) if t + e.dur >= c.t => *t,
                x => {
                    let stop = x.map_or(0, |(t, e)| t + e.dur).max(before.start);
                    // Keep to the beat: back to a multiple of the length within the bar.
                    let inside = c.t - before.start;
                    let grid = (inside - 1).div_euclid(len) * len + before.start;
                    grid.max(stop)
                }
            }
        };
        self.caret.t = to.clamp(0, end);
        self.at_caret();
        Ok(())
    }
    fn select_from(&mut self, a: Caret, z: Caret) {
        let reach = |c: Caret| -> T {
            self.score()
                .part(c.part)
                .and_then(|p| p.voices.get(&c.lane()))
                .and_then(|v| v.events.get(&c.t))
                .map_or(c.t, |e| c.t + e.dur)
        };
        let (from, to) = (
            a.t.min(z.t),
            if a.t <= z.t {
                reach(z).max(a.t)
            } else {
                reach(a)
            },
        );
        let all = self.all_staves();
        let place = |c: Caret| {
            all.iter()
                .position(|s| *s == (c.part, c.staff))
                .unwrap_or(0)
        };
        let (i, j) = (place(a).min(place(z)), place(a).max(place(z)));
        self.sel = (to > from).then(|| Selection {
            from,
            to,
            staves: all[i..=j].to_vec(),
        });
    }
    fn all_staves(&self) -> Vec<(u32, u8)> {
        self.score()
            .parts
            .iter()
            .flat_map(|p| (0..p.clefs.len() as u8).map(|s| (p.id, s)))
            .collect()
    }

    fn act(&mut self, c: Cmd) -> Res<Value> {
        // Typing over a take, and dragging a note, go on only while nothing else happens.
        if !matches!(
            c,
            Cmd::Typed { .. } | Cmd::Look | Cmd::Play { .. } | Cmd::Stop | Cmd::Speed { .. }
        ) {
            self.typed = false;
        }
        if !matches!(c, Cmd::Shift { merge: true, .. }) {
            self.merging = false;
        }
        if !matches!(c, Cmd::Digit { .. }) {
            self.digits = 0;
        }
        match c {
            Cmd::Look => {}
            Cmd::Folder { path } => {
                std::fs::create_dir_all(&path).map_err(say)?;
                self.folder = Some(path.into());
            }
            Cmd::Songs => return Ok(json!(songs::list(self.folder.as_deref()))),
            Cmd::New(n) => {
                self.save_if_needed()?;
                let s = songs::blank(&n)?;
                self.load_score(s, None);
                self.dirty = true;
                self.save_if_needed()?;
            }
            Cmd::Sample { name } => {
                self.save_if_needed()?;
                let s = songs::sample(&name).ok_or("no such sample")?;
                self.load_score(s, None);
                self.dirty = true;
                self.save_if_needed()?;
            }
            Cmd::Open { path } => {
                self.save_if_needed()?;
                let b = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
                let path = PathBuf::from(path);
                let own = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("descant"));
                if own {
                    self.load_score(file::from_bytes(&b).map_err(say)?, Some(path));
                } else {
                    let (mut s, r) = import::open(&b)?;
                    if s.title.is_empty() {
                        s.title = path.file_stem().map_or(String::new(), |x| x.to_string_lossy().into());
                    }
                    file::validate(&s)?;
                    self.load_score(s, None);
                    self.dirty = true;
                    self.save_if_needed()?;
                    let lost: Vec<Value> = r.skipped.iter().map(|(k, n)| json!([k, n])).collect();
                    return Ok(json!({ "lost": lost }));
                }
            }
            Cmd::Save => self.save_if_needed()?,
            Cmd::Export { path, page } => {
                let s = trimmed(self.score());
                self.export(&s, Path::new(&path), &page)?;
            }
            Cmd::Parts { folder, page } => {
                let s = trimmed(self.score());
                let mut made = vec![];
                for p in &s.parts {
                    let name = songs::file_name(&format!("{} - {}", s.title, p.name));
                    let mut to = Path::new(&folder).join(format!("{name}.pdf"));
                    if made.contains(&to) {
                        to = Path::new(&folder).join(format!("{name} {}.pdf", p.id));
                    }
                    let page = Paper {
                        part: Some(p.id),
                        paper: page.paper.clone(),
                        ..Default::default()
                    };
                    self.export(&s, &to, &page)?;
                    made.push(to);
                }
                return Ok(json!(made));
            }
            Cmd::DeleteSong { path } => {
                songs::remove(self.folder.as_deref(), Path::new(&path))?;
                if self.path.as_deref() == Some(Path::new(&path)) {
                    self.load_score(Score::default(), None);
                }
            }
            Cmd::Title { title, composer } => self.commit("Title", vec![Edit::Title(title, composer)])?,

            Cmd::Click { view, page, x, y, extend, write } => return self.clicked(&view, page, (x, y), extend, write),
            Cmd::Sweep { view, page, x0, y0, x1, y1 } => {
                let l = self.views.get(&view).ok_or("nothing is drawn yet")?.clone();
                let p = l.pages.get(page).ok_or("no such page")?;
                let staves = view::staves(p, y0, y1);
                if let Some((from, to)) = view::sweep(p, y0, x0, x1).filter(|_| !staves.is_empty()) {
                    (self.caret.part, self.caret.staff) = staves[0];
                    self.caret.voice = 0;
                    self.caret.t = from;
                    self.at_caret();
                    self.sel = Some(Selection { from, to, staves });
                    self.settle();
                }
            }
            Cmd::Move { by, unit, extend } => {
                let a = self.anchor.filter(|_| self.sel.is_some()).unwrap_or(self.caret);
                if !extend && self.sel.is_some() && unit.is_empty() {
                    let x = self.sel.take().unwrap();
                    self.caret.t = if by < 0 { x.from } else { x.to };
                    self.at_caret();
                    return Ok(Value::Null);
                }
                match unit.as_str() {
                    "bar" => {
                        let end = self.score().end;
                        let b = self.bar_at(self.caret.t.min(end - 1));
                        self.caret.t = if by > 0 {
                            b.end
                        } else if self.caret.t > b.start {
                            b.start
                        } else {
                            self.bar_at((b.start - 1).max(0)).start
                        };
                        self.at_caret();
                    }
                    "end" => {
                        self.caret.t = if by < 0 { 0 } else { trimmed(self.score()).end };
                        self.at_caret();
                    }
                    _ => {
                        if self.fresh && by < 0 {
                            // The note just written is the one before the caret.
                            self.caret.t = self.on.unwrap_or(self.caret.t);
                            self.at_caret();
                        } else {
                            self.step(by)?;
                        }
                    }
                }
                if extend {
                    self.anchor = Some(a);
                    self.select_from(a, self.caret);
                } else {
                    self.sel = None;
                    self.anchor = None;
                    self.tap();
                }
            }
            Cmd::Staff { by } => {
                let all = self.all_staves();
                let i = all.iter().position(|s| *s == (self.caret.part, self.caret.staff)).unwrap_or(0);
                let j = (i as i32 + by).clamp(0, all.len() as i32 - 1) as usize;
                if let Some(&(p, s)) = all.get(j) {
                    (self.caret.part, self.caret.staff, self.caret.voice) = (p, s, 0);
                    self.sel = None;
                    self.at_caret();
                }
            }
            Cmd::Voice { n } => {
                self.caret.voice = n.min(3);
                self.sel = None;
                self.at_caret();
            }
            Cmd::Goto { t, part } => {
                self.caret.t = t.clamp(0, self.score().end);
                if let Some(p) = part {
                    self.caret.part = p;
                    self.caret.staff = 0;
                    self.caret.voice = 0;
                }
                self.sel = None;
                self.settle();
                self.at_caret();
            }
            Cmd::All => {
                let staves = self.all_staves();
                let to = trimmed(self.score()).end;
                self.sel = (!staves.is_empty() && to > 0).then_some(Selection { from: 0, to, staves });
            }
            Cmd::Clear => {
                self.sel = None;
                self.anchor = None;
                self.head = None;
            }

            Cmd::Note { step, chord, exact } => {
                let step = step.min(6) as i32;
                if chord {
                    let (t, e) = self.event().ok_or("write a note first, then add to it")?;
                    let iv = self.shown(self.part().unwrap());
                    let top = e.notes[e.notes.len() - 1].pitch.transpose(iv).dia();
                    let d = top + 1 + (step - top - 1).rem_euclid(7);
                    let p = self.letter(d, t)?;
                    self.sel = None;
                    self.change("Add to chord", |_, _, e| add(e, p))?;
                } else {
                    let near = self.near().dia();
                    let d = exact.map_or((near - step + 3).div_euclid(7) * 7 + step, |d| d.clamp(0, 76));
                    if let Some(x) = self.sel.take() {
                        self.caret.t = x.from;
                    }
                    let p = self.letter(d, self.caret.t)?;
                    self.put(&[p])?;
                }
                self.tap();
            }
            Cmd::Rest => {
                if let Some(x) = self.sel.take() {
                    self.caret.t = x.from;
                }
                self.put(&[])?;
            }
            Cmd::Digit { n } => {
                self.digits = self.digits % 10 * 10 + n as u32;
                let base = match (self.digits, n) {
                    (16, _) => 16,
                    (32, _) => 32,
                    (64, _) => 64,
                    (_, 1 | 2 | 4 | 8) => n as u32,
                    // 3 and 6 begin 32 and 64; alone they do nothing.
                    _ => return Ok(Value::Null),
                };
                self.length(base)?;
            }
            Cmd::Length { base } => {
                if !matches!(base, 1 | 2 | 4 | 8 | 16 | 32 | 64) {
                    return Err("lengths are 1, 2, 4, 8, 16, 32 or 64".into());
                }
                self.length(base)?;
            }
            Cmd::Dot => {
                self.dots = if self.dots == 0 && self.base < 64 { 1 } else { 0 };
                self.resize()?;
            }
            Cmd::Triplet => self.triplet = !self.triplet,
            Cmd::Alter { by } => {
                let head = self.head.filter(|_| self.sel.is_none());
                self.change("Sharp or flat", |p, _, e| {
                    let _ = p;
                    for (i, n) in e.notes.iter_mut().enumerate() {
                        if head.is_none_or(|h| h == i) {
                            let a = if by == 0 { 0 } else { (n.pitch.alter + by).clamp(-2, 2) };
                            n.pitch.alter = a;
                        }
                    }
                    tidy(e);
                })?;
                self.tap();
            }
            Cmd::Shift { steps, semis, merge } => {
                let head = self.head.filter(|_| self.sel.is_none());
                let concert = self.concert;
                let keys = self.score().keys.clone();
                let at = self.targets();
                for (id, lane, t) in &at {
                    let e = &self.score().part(*id).unwrap().voices[lane].events[t];
                    for n in &e.notes {
                        let m = n.pitch.midi() + semis;
                        if !(0..=70).contains(&(n.pitch.dia() + steps)) || !(0..=127).contains(&m) {
                            return Err("that is as far as it goes".into());
                        }
                    }
                }
                let again = merge && self.merging;
                self.change("Move notes", |p, t, e| {
                    let k = keys.range(..=t).next_back().map_or(0, |k| *k.1);
                    let (iv, k) = if concert && p.transpose.steps % 7 != 0 {
                        (Interval::default(), k)
                    } else {
                        (p.transpose.inverse(), if concert { k } else { musicxml::written_key(k, p) })
                    };
                    for (i, n) in e.notes.iter_mut().enumerate() {
                        if head.is_some_and(|h| h != i) {
                            continue;
                        }
                        n.pitch = if semis != 0 && steps == 0 {
                            hear::spell(n.pitch.midi() + semis, k)
                        } else if steps % 7 == 0 {
                            Pitch { oct: n.pitch.oct + (steps / 7) as i8, ..n.pitch }
                        } else {
                            let d = n.pitch.transpose(iv).dia() + steps;
                            let s = d.rem_euclid(7) as u8;
                            Pitch::new(s, notate::key_alter(k, s), d.div_euclid(7) as i8).transpose(iv.inverse())
                        };
                    }
                    tidy(e);
                })?;
                if again {
                    self.ed.merge_last("Move notes");
                }
                self.merging = merge;
                self.tap();
            }
            Cmd::Delete { back } => self.delete(back)?,
            Cmd::Tie => {
                let on = self.targets().iter().any(|(p, l, t)| {
                    let e = &self.score().part(*p).unwrap().voices[l].events[t];
                    e.notes.iter().any(|n| !n.tie)
                });
                self.change("Tie", |_, _, e| e.notes.iter_mut().for_each(|n| n.tie = on))?;
            }
            Cmd::Slur => self.slur()?,
            Cmd::Art { name } => {
                let a: Art = serde_json::from_value(json!(name)).map_err(|_| "no such sign")?;
                let all = self.targets().iter().all(|(p, l, t)| {
                    self.score().part(*p).unwrap().voices[l].events[t].arts.contains(&a)
                });
                self.change("Sign", |_, _, e| {
                    e.arts.retain(|x| *x != a);
                    if !all {
                        e.arts.push(a);
                    }
                })?;
            }
            Cmd::Tremolo { n } => self.change("Tremolo", |_, _, e| {
                e.tremolo = if e.tremolo == n { 0 } else { n.min(4) };
                e.pair = 0;
            })?,
            Cmd::Pair { n } => {
                let (t, e) = self.event().ok_or("select the first of the two notes")?;
                let (dur, had) = (e.dur, e.pair);
                let v = &self.part().unwrap().voices[&self.caret.lane()];
                if had == 0 && v.events.get(&(t + dur)).is_none_or(|x| x.dur != dur) {
                    return Err("the next note must be just as long".into());
                }
                self.sel = None;
                self.change("Tremolo", |_, _, e| {
                    e.pair = if had == n { 0 } else { n.clamp(1, 4) };
                    e.tremolo = 0;
                })?;
            }
            Cmd::Drum { key, chord } => {
                let key = self.struck(key).ok_or("this is for unpitched percussion")?;
                if chord {
                    self.event().ok_or("write a note first, then add to it")?;
                    self.sel = None;
                    self.change("Add to chord", |_, _, e| strike(e, key))?;
                } else {
                    if let Some(x) = self.sel.take() {
                        self.caret.t = x.from;
                    }
                    self.put_drum(key)?;
                }
                self.tap();
            }
            Cmd::Grace => {
                let k = self.score().key_at(self.caret.t);
                self.change("Grace note", |_, _, e| {
                    if e.grace.is_empty() {
                        let d = e.notes[e.notes.len() - 1].pitch.dia() + 1;
                        let s = d.rem_euclid(7) as u8;
                        e.grace.push(Grace {
                            slur_end: false,
                            slur_on: false,
                            notes: vec![Pitch::new(s, notate::key_alter(k, s), d.div_euclid(7) as i8)],
                            value: 8,
                            slash: true,
                            slur: true,
                        });
                    } else {
                        e.grace.clear();
                    }
                })?;
            }
            Cmd::Transpose { steps, semis, with_key } => {
                let by = Interval { steps, semis };
                let (from, to) = self.sel.as_ref().map_or((0, self.score().end), |s| (s.from, s.to));
                let mut parts: Vec<u32> = match &self.sel {
                    Some(s) => s.staves.iter().map(|x| x.0).collect(),
                    None => self.score().parts.iter().map(|p| p.id).collect(),
                };
                parts.dedup();
                self.ed.transpose(&parts, from, to, by, with_key).map_err(say)?;
                self.changed();
            }
            Cmd::Copy => self.copy()?,
            Cmd::Cut => {
                self.copy()?;
                self.delete(false)?;
            }
            Cmd::Paste => self.paste()?,
            Cmd::Undo => {
                self.ed.undo();
                self.fresh = false;
                self.changed();
            }
            Cmd::Redo => {
                self.ed.redo();
                self.fresh = false;
                self.changed();
            }

            Cmd::Lyric { verse, text, hyphen, go } => {
                let verse = verse.clamp(1, 12);
                let old = self.event().ok_or("words go under a note; select one first")?.1;
                let old = old.lyrics.iter().find(|l| l.verse == verse);
                let text = text.trim().to_string();
                let same = old.map_or(text.is_empty(), |l| l.text == text && l.hyphen == hyphen);
                if !same {
                    self.sel = None;
                    self.change("Words", |_, _, e| {
                        e.lyrics.retain(|l| l.verse != verse);
                        if !text.is_empty() {
                            e.lyrics.push(Lyric { verse, text: text.clone(), hyphen });
                            e.lyrics.sort_by_key(|l| l.verse);
                        }
                    })?;
                }
                if go != 0 {
                    let (lane, t) = (self.caret.lane(), self.on.unwrap_or(self.caret.t));
                    let v = self.part().and_then(|p| p.voices.get(&lane));
                    // A tied note is still the same syllable.
                    let next = v.and_then(|v| {
                        if go < 0 {
                            return v.events.range(..t).next_back().map(|x| *x.0);
                        }
                        let mut held = v.events[&t].notes.iter().all(|n| n.tie);
                        v.events.range(t + 1..).find(|(_, e)| !std::mem::replace(&mut held, e.notes.iter().all(|n| n.tie))).map(|x| *x.0)
                    });
                    if let Some(n) = next {
                        self.caret.t = n;
                        self.at_caret();
                    }
                    return Ok(json!({ "moved": next.is_some() }));
                }
            }
            Cmd::Chord { text, go } => {
                let t = self.on.filter(|_| !self.fresh).unwrap_or(self.caret.t);
                let text = text.trim();
                let text = if text.is_empty() {
                    None
                } else {
                    harmony::parse(text).ok_or("a chord looks like G, Am7 or D/F#")?;
                    let iv = self.score().parts.first().map(|p| self.shown(p)).unwrap_or_default();
                    Some(harmony::transpose(text, iv.inverse()))
                };
                if self.score().chords.get(&t) != text.as_ref() {
                    self.commit("Chord", vec![Edit::Chord(t, text)])?;
                }
                if go != 0 {
                    // To the next beat, or back one.
                    let bar = self.bar_at(if go > 0 { t } else { (t - 1).max(0) });
                    let mut b = vec![bar.start - bar.shift];
                    for d in bar.meter.beats() {
                        b.push(b[b.len() - 1] + d);
                    }
                    let to = if go > 0 {
                        b.iter().copied().find(|x| *x > t).unwrap_or(bar.end).min(bar.end)
                    } else {
                        b.iter().rev().copied().find(|x| *x < t).unwrap_or(0)
                    };
                    self.caret.t = to.clamp(0, self.score().end);
                    self.on = None;
                    self.fresh = false;
                }
            }
            Cmd::Suggest => {
                let v = harmony::suggest(self.score(), self.caret.part, self.caret.lane());
                let (a, b) = self.sel.as_ref().map_or((0, self.score().end), |s| (s.from, s.to));
                let v: Vec<Value> = v
                    .into_iter()
                    .filter(|x| x.0 >= a && x.0 < b && !self.score().chords.contains_key(&x.0))
                    .map(|(t, c)| json!({"t": t, "bar": self.bar_at(t).number, "chord": c}))
                    .collect();
                if v.is_empty() {
                    return Err("there is no melody here without chords".into());
                }
                return Ok(json!(v));
            }
            Cmd::Accept { chords } => {
                let e = chords
                    .into_iter()
                    .filter(|c| harmony::parse(&c.1).is_some())
                    .map(|(t, c)| Edit::Chord(t, Some(c)))
                    .collect();
                self.commit("Chords", e)?;
            }
            Cmd::Dynamic { text } => {
                let (part, at) = (self.caret.part, self.place());
                let mut m = self.marks(part, at);
                let had = m.contains(&Mark::Dynamic(text.clone()));
                m.retain(|x| !matches!(x, Mark::Dynamic(_)));
                if !had && !text.is_empty() {
                    m.push(Mark::Dynamic(text));
                }
                self.commit("Dynamic", vec![Edit::Marks { part, at, marks: m }])?;
            }
            Cmd::Text { text } => {
                let (part, at) = (self.caret.part, self.place());
                let mut m = self.marks(part, at);
                m.retain(|x| !matches!(x, Mark::Text(_)));
                if !text.trim().is_empty() {
                    m.push(Mark::Text(text.trim().into()));
                }
                self.commit("Text", vec![Edit::Marks { part, at, marks: m }])?;
            }
            Cmd::Hairpin { grow, words } => {
                self.line("Hairpin", |end| Mark::Hairpin { grow, end, words }, |m| matches!(m, Mark::Hairpin { .. }))?
            }
            Cmd::Jump { text } => {
                let (a, z) = self.bars_touched();
                if text.trim().is_empty() {
                    let e = [a, z].map(|t| Edit::Signs(t, vec![])).to_vec();
                    return self.commit("Jump", e).map(|_| Value::Null);
                }
                let sign = Sign::read(&text).ok_or("no such sign")?;
                let t = if sign.at_start() { a } else { z };
                let mut v = self.score().signs.get(&t).cloned().unwrap_or_default();
                if v.contains(&sign) {
                    v.retain(|x| *x != sign);
                } else {
                    // At one barline there is one way to go on.
                    let jump = |s: &Sign| matches!(s, Sign::DaCapo(_) | Sign::DalSegno(_));
                    v.retain(|x| !(jump(x) && jump(&sign)));
                    v.push(sign);
                }
                self.commit("Jump", vec![Edit::Signs(t, v)])?;
            }
            Cmd::Pedal => self.line("Pedal", |end| Mark::Pedal { end }, |m| matches!(m, Mark::Pedal { .. }))?,
            Cmd::Octave { shift } => {
                let staff = self.sel.as_ref().map_or(self.caret.staff, |s| s.staves[0].1);
                let shift = shift.clamp(-2, 2);
                self.line(
                    "Octave line",
                    |end| Mark::Octave { staff, shift, end },
                    |m| matches!(m, Mark::Octave { staff: s, .. } if *s == staff),
                )?
            }
            Cmd::Rehearsal { text } => {
                let t = self.bar_at(self.caret.t.min(self.score().end - 1)).start;
                let v = (!text.trim().is_empty()).then(|| text.trim().to_string());
                self.commit("Rehearsal mark", vec![Edit::Rehearsal(t, v)])?;
            }
            Cmd::Tempo { bpm } => {
                let t = self.bars_touched().0;
                let v = (bpm > 0).then(|| bpm.clamp(10, 400));
                if v.is_none() && t == 0 {
                    return Err("the first bar needs a speed".into());
                }
                self.commit("Speed", vec![Edit::Tempo(t, v)])?;
            }
            Cmd::Meter { num, den, own: true } => {
                if num > 32 || num > 0 && !matches!(den, 1 | 2 | 4 | 8 | 16 | 32) {
                    return Err("that meter is not supported".into());
                }
                let part = self.caret.part;
                let (from, to) = self.bars_touched();
                let p = self.part().ok_or("add an instrument first")?;
                let old = p.meters.range(..=from).next_back().map(|x| x.1.clone());
                let mut e = vec![];
                if num == 0 {
                    e.extend(p.meters.keys().map(|t| Edit::OwnMeter(part, *t, None)));
                } else {
                    e.push(Edit::OwnMeter(part, from, Some(Meter { num, den })));
                    // With a passage selected, what was there before comes back after it.
                    if self.sel.is_some() && to < self.score().end && !p.meters.contains_key(&to) {
                        let back = old.unwrap_or_else(|| self.score().meter_at(to));
                        e.push(Edit::OwnMeter(part, to, Some(back)));
                    }
                }
                self.commit("Meter for one instrument", e)?;
            }
            Cmd::Meter { num, den, .. } => {
                if !(1..=32).contains(&num) || !matches!(den, 1 | 2 | 4 | 8 | 16 | 32) {
                    return Err("that meter is not supported".into());
                }
                let (from, _) = self.bars_touched();
                let to = self.sel.as_ref().map(|_| self.bars_touched().1);
                let old = self.score().meter_at(from);
                let mut e = vec![Edit::Meter(from, Some(Meter { num, den }))];
                // With a passage selected, the old meter comes back after it.
                let mut probe = self.score().clone_frame();
                if let Some(to) = to.filter(|t| *t < self.score().end && !self.score().meters.contains_key(t)) {
                    e.push(Edit::Meter(to, Some(old.clone())));
                    probe.meters.insert(to, old);
                }
                probe.meters.insert(from, Meter { num, den });
                let end = probe.bars().last().map_or(probe.end, |b| b.end);
                e.push(Edit::End(end));
                self.commit("Meter", e)?;
            }
            Cmd::Key { fifths } => {
                if fifths.abs() > 7 {
                    return Err("a key has at most seven sharps or flats".into());
                }
                let (from, to) = self.bars_touched();
                let old = self.score().key_at(from);
                let mut e = vec![Edit::Key(from, Some(fifths))];
                if self.sel.is_some() && to < self.score().end && !self.score().keys.contains_key(&to) {
                    e.push(Edit::Key(to, Some(old)));
                }
                self.commit("Key", e)?;
            }
            Cmd::Clef { name } => {
                let c: Clef = serde_json::from_value(json!(name)).map_err(|_| "no such clef")?;
                let (part, staff, t) = (self.caret.part, self.caret.staff, self.place());
                let p = self.part().ok_or("add an instrument first")?;
                if t == 0 {
                    let mut s = self.score().clone();
                    s.part_mut(part).unwrap().clefs[staff as usize] = c;
                    self.commit("Clef", vec![Edit::All(Box::new(s))])?;
                } else {
                    let mut v = p.clef_changes.get(&t).cloned().unwrap_or_default();
                    v.retain(|x| x.0 != staff);
                    let before = p.clef_line(staff).range(..t).next_back().map(|c| *c.1);
                    if before != Some(c) {
                        v.push((staff, c));
                    }
                    self.commit("Clef", vec![Edit::Clefs { part, at: t, clefs: v }])?;
                }
            }
            Cmd::Barline { kind } => {
                let (a, z) = self.bars_touched();
                let mut e = vec![];
                let old = |t: T| self.score().barlines.get(&t).copied();
                let end = |b: Option<Barline>| match b {
                    Some(Barline::RepeatStart | Barline::RepeatBoth) => Barline::RepeatBoth,
                    _ => Barline::RepeatEnd,
                };
                let start = |b: Option<Barline>| match b {
                    Some(Barline::RepeatEnd | Barline::RepeatBoth) => Barline::RepeatBoth,
                    _ => Barline::RepeatStart,
                };
                match kind.as_str() {
                    "repeat" => {
                        if a > 0 {
                            e.push(Edit::Barline(a, Some(start(old(a)))));
                        }
                        e.push(Edit::Barline(z, Some(end(old(z)))));
                    }
                    "double" => e.push(Edit::Barline(z, Some(Barline::Double))),
                    "none" => {
                        e.push(Edit::Barline(a, None));
                        e.push(Edit::Barline(z, None));
                    }
                    _ => return Err("no such barline".into()),
                }
                self.commit("Barline", e)?;
            }
            Cmd::Ending { numbers } => {
                let (a, z) = self.bars_touched();
                let v = (!numbers.is_empty()).then_some(Ending { end: z, numbers, open: false });
                self.commit("Ending", vec![Edit::Ending(a, v)])?;
            }

            Cmd::AddBars { n, before } => {
                let (a, z) = self.bars_touched();
                self.ed.insert_bars(if before { a } else { z }, n).map_err(say)?;
                self.sel = None;
                self.changed();
            }
            Cmd::DeleteBars => {
                let (a, z) = self.bars_touched();
                self.ed.delete_bars(a, z).map_err(say)?;
                self.sel = None;
                self.caret.t = a;
                self.changed();
                self.at_caret();
            }
            Cmd::Near { on, name } => {
                self.near_by = None;
                if on {
                    self.save_if_needed()?;
                    let folder = self.folder.as_deref().ok_or("there is no song folder")?;
                    self.near_by = Some(near::Near::open(&name, folder)?);
                }
            }
            Cmd::NearCall { address } => self.nearby()?.call(&address)?,
            Cmd::NearAgree => self.nearby()?.agree()?,
            Cmd::NearSend { paths } => {
                self.save_if_needed()?;
                self.nearby()?.send(paths.into_iter().map(PathBuf::from).collect())?;
            }
            Cmd::NearLeave => self.nearby()?.leave(),
            Cmd::Instruments => {
                return Ok(json!(instruments::ALL
                    .iter()
                    .map(|r| json!({"name": r.0, "family": r.2}))
                    .collect::<Vec<_>>()))
            }
            Cmd::AddPart { name } => {
                let id = self.score().parts.iter().map(|p| p.id).max().unwrap_or(0) + 1;
                let mut p = instruments::make(id, &name).ok_or("no such instrument")?;
                let order = |n: &str| instruments::ALL.iter().position(|r| r.0 == n);
                let same = self.score().parts.iter().filter(|q| q.name.starts_with(&p.name)).count();
                if same > 0 {
                    p.name = format!("{} {}", p.name, same + 1);
                    p.short = format!("{} {}", p.short, same + 1);
                }
                // In the usual order of a score, among instruments already in that order.
                let me = order(&name);
                let at = self
                    .score()
                    .parts
                    .iter()
                    .position(|q| {
                        let base = q.name.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
                        order(base).is_some_and(|o| Some(o) > me)
                    })
                    .unwrap_or(self.score().parts.len());
                let mut e = vec![Edit::AddPart(at, Box::new(p))];
                if self.score().end == 0 {
                    e.push(Edit::End(self.score().meter_at(0).bar() * 8));
                }
                self.commit("Add instrument", e)?;
                self.caret.part = id;
                self.caret.staff = 0;
                self.caret.voice = 0;
                self.at_caret();
            }
            Cmd::DropPart { part } => {
                if self.score().parts.len() < 2 {
                    return Err("a score needs at least one instrument".into());
                }
                let mut e = vec![];
                for (id, t) in &self.score().takes {
                    if t.parts.contains(&part) {
                        let mut t = t.clone();
                        t.parts.retain(|p| *p != part);
                        t.clips.iter_mut().for_each(|c| c.lanes.retain(|l| l.0 != part));
                        e.push(Edit::Take(*id, (!t.parts.is_empty()).then_some(t)));
                    }
                }
                e.push(Edit::DropPart(part));
                self.solo = None;
                self.commit("Remove instrument", e)?;
                self.at_caret();
            }
            Cmd::MovePart { part, by } => {
                let i = self.score().parts.iter().position(|p| p.id == part).ok_or("no such part")?;
                let j = (i as i32 + by).clamp(0, self.score().parts.len() as i32 - 1) as usize;
                let p = self.score().parts[i].clone();
                self.solo = None;
                self.commit("Move instrument", vec![Edit::DropPart(part), Edit::AddPart(j, Box::new(p))])?;
            }
            Cmd::RenamePart { part, name, short } => {
                let i = self.score().parts.iter().position(|p| p.id == part).ok_or("no such part")?;
                let mut p = self.score().parts[i].clone();
                if name.trim().is_empty() {
                    return Err("an instrument needs a name".into());
                }
                p.name = name.trim().into();
                p.short = short.trim().into();
                self.commit("Rename instrument", vec![Edit::DropPart(part), Edit::AddPart(i, Box::new(p))])?;
            }
            Cmd::Concert { on } => {
                self.concert = on;
                self.rev += 1;
            }
            Cmd::Proofread => {
                return Ok(json!(proof::check(self.score())
                    .iter()
                    .map(|i| {
                        let part = self.score().parts.iter().find(|p| p.name == i.part).map(|p| p.id);
                        json!({"part": i.part, "id": part, "bar": i.bar, "t": i.t, "message": i.message})
                    })
                    .collect::<Vec<_>>()))
            }

            Cmd::NewTake => {
                self.new_take()?;
            }
            Cmd::Take { id, n, play } => {
                self.ed.choose_take(id, n).map_err(say)?;
                self.changed();
                let set = &self.score().takes[&id];
                let (from, to) = (set.from, set.to);
                self.look_at(id);
                if play {
                    self.play(from, Some((from, to)), 0)?;
                }
            }
            Cmd::NameTake { id, n, name } => {
                let mut t = self.score().takes.get(&id).ok_or("no such take")?.clone();
                *t.names.get_mut(n).ok_or("no such take")? = name;
                self.commit("Name take", vec![Edit::Take(id, Some(t))])?;
            }
            Cmd::DropTake { id, n } => {
                let t = self.score().takes.get(&id).ok_or("no such take")?.clone();
                if n >= t.clips.len() {
                    return Err("no such take".into());
                }
                let mut steps = 0;
                if t.active == n {
                    self.ed.choose_take(id, if n == 0 { 1 } else { n - 1 }).map_err(say)?;
                    steps += 1;
                }
                let mut t = self.score().takes[&id].clone();
                t.clips.remove(n);
                t.names.remove(n);
                if t.active > n {
                    t.active -= 1;
                }
                let keep = (t.clips.len() > 1).then_some(t);
                self.commit("Delete take", vec![Edit::Take(id, keep)])?;
                if steps > 0 {
                    self.ed.merge_last("Delete take");
                }
            }
            Cmd::KeepTake { id } => self.commit("Keep this take", vec![Edit::Take(id, None)])?,
            Cmd::Typed { text } => self.typed(&text)?,

            Cmd::Sounds { path } => {
                let mut f = std::io::BufReader::new(std::fs::File::open(&path).map_err(|e| format!("{path}: {e}"))?);
                self.font = Some(Arc::new(SoundFont::new(&mut f).map_err(say)?));
                self.lineup.clear();
                self.speakers()?;
            }
            Cmd::Play { again, from_start } => {
                let (from, to) = match &self.sel {
                    Some(x) => (x.from, x.to),
                    None => match self.focus().filter(|_| again) {
                        Some(id) => (self.score().takes[&id].from, self.score().takes[&id].to),
                        None => (self.caret.t, trimmed(self.score()).end),
                    },
                };
                let end = trimmed(self.score()).end;
                let from = if from_start || from >= end { 0 } else { self.on.filter(|_| self.sel.is_none() && !again).map_or(from, |t| t.min(from)) };
                // Right after writing, hear it from the start of the bar.
                let from = if self.fresh && self.sel.is_none() && !from_start { self.bar_at((self.caret.t - 1).max(0)).start } else { from };
                self.play(from, again.then_some((if from_start { 0 } else { from }, to.max(from + 1))), 0)?;
            }
            Cmd::Stop => {
                if self.record.is_some() {
                    self.recorded()?;
                }
                self.send(Msg::Stop)?;
                self.status.playing.store(false, Ordering::Relaxed);
            }
            Cmd::Speed { percent } => {
                self.speed = percent.clamp(20, 300);
                let _ = self.send(Msg::Speed(self.speed as f64 / 100.0));
            }
            Cmd::Metronome { on } => {
                self.click = on;
                let _ = self.send(Msg::Click(on));
            }
            Cmd::Room { kind } => {
                let mut r = self.score().room.clone();
                r.kind = kind.min(3) + 1;
                self.commit("Room", vec![Edit::Room(r)])?;
                let _ = self.send(Msg::Room(kind.min(3) + 1));
            }
            Cmd::Place { player, x, y, done } => {
                let mut v = sound::players(self.score());
                let p = v.get_mut(player).ok_or("no such player")?;
                p.place = (x.clamp(-100, 100), y.clamp(0, 100));
                let (part, lane, (x, y)) = (p.part, p.lane, p.place);
                if done {
                    let mut r = self.score().room.clone();
                    // Remember everyone, so that adding a player later moves nobody.
                    r.places = v
                        .iter()
                        .map(|p| Place { part: p.part, lane: p.lane, x: p.place.0, y: p.place.1 })
                        .collect();
                    r.places.retain(|q| (q.part, q.lane) != (part, lane));
                    r.places.push(Place { part, lane, x, y });
                    self.commit("Move player", vec![Edit::Room(r)])?;
                }
                self.places(&v);
            }
            Cmd::Solo { player } => {
                self.solo = player;
                self.places(&sound::players(self.score()));
            }
            Cmd::Listen { on } => self.listen = on,
            Cmd::Record { on } => {
                if on {
                    if self.part().is_none() {
                        return Err("add an instrument first".into());
                    }
                    let bar = self.bar_at(self.caret.t.min(self.score().end - 1));
                    // Somewhere to play into: long enough for a few minutes.
                    self.ready()?;
                    let _ = self.send(Msg::Click(true));
                    self.play(bar.start, None, bar.meter.bar())?;
                    self.keys.lock().unwrap().clear();
                    self.record = Some((bar.start, vec![]));
                    self.on = None;
                    self.sel = None;
                } else {
                    self.recorded()?;
                    let _ = self.send(Msg::Stop);
                    self.status.playing.store(false, Ordering::Relaxed);
                }
            }
            Cmd::Hum { on } => return self.hum(on),
        }
        Ok(Value::Null)
    }
    fn length(&mut self, base: u32) -> Res<()> {
        self.base = base;
        self.dots = 0;
        self.resize()
    }
    /// Signs stand at the current note, or at the caret.
    fn place(&self) -> T {
        self.sel
            .as_ref()
            .map_or(self.on.unwrap_or(self.caret.t), |s| s.from)
    }
    fn marks(&self, part: u32, t: T) -> Vec<Mark> {
        self.score()
            .part(part)
            .and_then(|p| p.marks.get(&t))
            .cloned()
            .unwrap_or_default()
    }
    fn line(
        &mut self,
        label: &str,
        make: impl Fn(T) -> Mark,
        same: impl Fn(&Mark) -> bool,
    ) -> Res<()> {
        let part = self.sel.as_ref().map_or(self.caret.part, |s| s.staves[0].0);
        if self.score().part(part).is_none() {
            return Err("add an instrument first".into());
        }
        let (from, to) = match &self.sel {
            Some(s) => (s.from, s.to),
            // Without a selection, to the end of the bar.
            None => {
                let t = self.place();
                (t, self.bar_at(t).end)
            }
        };
        if to <= from {
            return Err("there is no music here to mark".into());
        }
        let mut m = self.marks(part, from);
        let new = make(to);
        let had = m.contains(&new);
        m.retain(|x| !same(x));
        if !had {
            m.push(new);
        }
        self.commit(
            label,
            vec![Edit::Marks {
                part,
                at: from,
                marks: m,
            }],
        )
    }
    fn slur(&mut self) -> Res<()> {
        let mut by: BTreeMap<(u32, Lane), Vec<T>> = BTreeMap::new();
        for (p, l, t) in self.targets() {
            by.entry((p, l)).or_default().push(t);
        }
        if by.is_empty() {
            return Err("select the notes to slur".into());
        }
        let mut edits = vec![];
        for ((part, lane), mut ts) in by {
            let v = &self.score().part(part).unwrap().voices[&lane];
            if ts.len() < 2 {
                match v.events.range(ts[0] + 1..).next() {
                    Some(x) => ts.push(*x.0),
                    None => continue,
                }
            }
            let (a, z) = (ts[0], ts[ts.len() - 1]);
            let (mut e, mut f) = (v.events[&a].clone(), v.events[&z].clone());
            if e.slur_start > 0 && f.slur_stop > 0 {
                e.slur_start -= 1;
                f.slur_stop -= 1;
            } else {
                e.slur_start += 1;
                f.slur_stop += 1;
            }
            for (t, e) in [(a, e), (z, f)] {
                let mut music = slice(v, t, t + 1);
                music.events.insert(t, e);
                edits.push(Edit::Voice {
                    part,
                    lane,
                    from: t,
                    to: t + 1,
                    music,
                });
            }
        }
        if edits.is_empty() {
            return Err("there is no next note to slur to".into());
        }
        self.commit("Slur", edits)
    }
    fn copy(&mut self) -> Res<()> {
        let (from, to) = self.passage();
        let staves = match &self.sel {
            Some(s) => s.staves.clone(),
            None if self.on.is_some() => vec![(self.caret.part, self.caret.staff)],
            None => return Err("select something to copy".into()),
        };
        let mut out = vec![];
        for (i, (id, staff)) in staves.iter().enumerate() {
            let Some(p) = self.score().part(*id) else {
                continue;
            };
            for (l, v) in p.voices.iter().filter(|l| l.0 .0 == *staff) {
                if self.sel.is_none() && l.1 != self.caret.voice {
                    continue;
                }
                let mut m = slice(v, from, to);
                m.tuplets.retain(|t, x| t + x.dur <= to);
                m.events
                    .iter_mut()
                    .for_each(|(t, e)| e.dur = e.dur.min(to - t));
                out.push((i, l.1, shift(m, -from)));
            }
        }
        self.copied = Copied::Music(to - from, out);
        Ok(())
    }
    fn paste(&mut self) -> Res<()> {
        let Copied::Music(len, music) = &self.copied else {
            return Err("copy something first".into());
        };
        let (len, music) = (*len, music.clone());
        let all = self.all_staves();
        let first = all
            .iter()
            .position(|s| *s == (self.caret.part, self.caret.staff))
            .ok_or("add an instrument first")?;
        let t = self.sel.as_ref().map_or(self.caret.t, |s| s.from);
        let one = music.len() == 1;
        let mut done = 0;
        for (i, voice, m) in music {
            let Some(&(part, staff)) = all.get(first + i) else {
                continue;
            };
            let voice = if one { self.caret.voice } else { voice };
            self.ed
                .write_over(part, (staff, voice), t, len, m)
                .map_err(say)?;
            done += 1;
            if done > 1 {
                self.ed.merge_last("Paste");
            }
        }
        if done == 0 {
            return Err("that does not fit here".into());
        }
        self.sel = None;
        self.changed();
        self.caret.t = t + len;
        self.at_caret();
        self.room_to_write()
    }
    fn look_at(&mut self, id: u32) {
        let s = &self.score().takes[&id];
        let (from, to, parts) = (s.from, s.to, s.parts.clone());
        let staves = self
            .all_staves()
            .into_iter()
            .filter(|x| parts.contains(&x.0))
            .collect();
        if !parts.contains(&self.caret.part) {
            self.caret.part = parts[0];
            self.caret.staff = 0;
            self.caret.voice = 0;
        }
        self.caret.t = from;
        self.at_caret();
        self.sel = Some(Selection { from, to, staves });
    }
    fn new_take(&mut self) -> Res<u32> {
        // On a passage that already has takes, this adds one more.
        let id = match self.focus() {
            Some(id)
                if self.sel.as_ref().is_none_or(|x| {
                    let s = &self.score().takes[&id];
                    x.from == s.from && x.to == s.to
                }) =>
            {
                self.ed.add_take(id).map_err(say)?;
                id
            }
            _ => {
                let (from, to) = match &self.sel {
                    Some(x) => (x.from, x.to),
                    None => self.bars_touched(),
                };
                let mut parts: Vec<u32> = match &self.sel {
                    Some(x) => x.staves.iter().map(|s| s.0).collect(),
                    None => vec![self.caret.part],
                };
                parts.dedup();
                self.ed.new_take(parts, from, to).map_err(say)?
            }
        };
        self.changed();
        self.look_at(id);
        Ok(id)
    }
    /// Notes typed as text become a take of their own, rewritten with every letter.
    fn typed(&mut self, text: &str) -> Res<()> {
        let key = self.part().map_or(0, |p| self.shown_key(p, self.caret.t));
        let started = self.typed;
        if text.trim().is_empty() {
            if started {
                self.ed.undo();
                self.typed = false;
                self.changed();
            }
            return Ok(());
        }
        let p = self.part().ok_or("add an instrument first")?;
        let iv = self.shown(p).inverse();
        let near = self.near();
        let (mut v, _) = entry::parse_timed(text, key, near).map_err(say)?;
        for n in v.events.values_mut().flat_map(|e| &mut e.notes) {
            n.pitch = n.pitch.transpose(iv);
        }
        if started {
            self.ed.undo();
        }
        let id = self.new_take()?;
        let lane = self.caret.lane();
        let (from, to) = (self.score().takes[&id].from, self.score().takes[&id].to);
        let len = to - from;
        // Only as much as fits in the passage.
        v.tuplets.retain(|t, x| t + x.dur <= len);
        v.events.retain(|t, _| *t < len);
        v.events
            .iter_mut()
            .for_each(|(t, e)| e.dur = e.dur.min(len - t));
        self.ed
            .write_over(self.caret.part, lane, from, len, v)
            .map_err(say)?;
        self.ed.merge_last("Typed take");
        self.typed = true;
        self.changed();
        Ok(())
    }
    fn clicked(
        &mut self,
        view: &str,
        page: usize,
        at: (f64, f64),
        extend: bool,
        write: bool,
    ) -> Res<Value> {
        let l = self.views.get(view).ok_or("nothing is drawn yet")?.clone();
        let p = l.pages.get(page).ok_or("no such page")?;
        let before = self
            .anchor
            .filter(|_| self.sel.is_some())
            .unwrap_or(self.caret);
        let Some(h) = view::hit(p, at.0, at.1) else {
            self.sel = None;
            return Ok(json!({ "hit": "nothing" }));
        };
        let mut answer = "staff";
        match h {
            view::Hit::Note {
                part,
                lane,
                t,
                note,
            } => {
                self.caret = Caret {
                    part,
                    staff: lane.0,
                    voice: lane.1,
                    t,
                };
                self.settle();
                self.at_caret();
                self.head = Some(note);
                answer = "note";
            }
            view::Hit::Staff {
                part,
                staff,
                t,
                near,
                half,
            } => {
                if (part, staff) != (self.caret.part, self.caret.staff) {
                    self.caret.voice = 0;
                }
                self.caret.part = part;
                self.caret.staff = staff;
                self.settle();
                let bar = self.bar_at(t.min(self.score().end - 1));
                let grid = self.len().min(Q);
                let snap = |t: T| bar.start + (t - bar.start).div_euclid(grid) * grid;
                self.caret.t = near.unwrap_or_else(|| snap(t)).min(self.score().end);
                self.at_caret();
                if write {
                    let q = self.score().part(part).ok_or("no such part")?;
                    let t = self.caret.t;
                    let clef = *q
                        .clef_line(staff)
                        .range(..=t)
                        .next_back()
                        .ok_or("no clef")?
                        .1;
                    let lines = q.marks.range(..=t).flat_map(|m| m.1);
                    let up = lines
                        .filter_map(|m| match m {
                            Mark::Octave {
                                staff: s,
                                shift,
                                end,
                            } if *s == staff && *end > t => Some(*shift as i32),
                            _ => None,
                        })
                        .next_back()
                        .unwrap_or(0);
                    let pitch = self.letter(clef.bottom() + 8 - half + 7 * up, t)?;
                    // On a note already there, build a chord.
                    if self.on.is_some() {
                        self.sel = None;
                        self.change("Add to chord", |_, _, e| add(e, pitch))?;
                    } else {
                        self.put(&[pitch])?;
                    }
                    self.tap();
                    return Ok(json!({ "hit": "wrote" }));
                }
            }
        }
        if extend {
            self.anchor = Some(before);
            self.select_from(before, self.caret);
        } else {
            self.sel = None;
            self.anchor = None;
            self.tap();
        }
        Ok(json!({ "hit": answer }))
    }

    // ---- Files ----

    fn nearby(&self) -> Res<&near::Near> {
        self.near_by
            .as_ref()
            .ok_or("open the sending screen first".into())
    }
    fn save_if_needed(&mut self) -> Res<()> {
        if !self.dirty || self.score().parts.is_empty() {
            return Ok(());
        }
        if self.path.is_none() {
            let Some(f) = &self.folder else {
                return Ok(());
            };
            self.path = Some(songs::free_name(f, &self.score().title));
        }
        let path = self.path.clone().unwrap();
        file::save(&path, self.score())
            .map_err(|e| format!("could not save {}: {e}", path.display()))?;
        self.dirty = false;
        Ok(())
    }
    fn export(&self, s: &Score, path: &Path, page: &Paper) -> Res<()> {
        let kind = path
            .extension()
            .map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
        let bytes = match kind.as_str() {
            "pdf" => pdf::pdf(&engrave::layout(s, &paper(s, page)))?,
            "musicxml" | "xml" => musicxml::export(s).into_bytes(),
            "mid" | "midi" => midi::export(s),
            "wav" => {
                let font = self
                    .font
                    .as_ref()
                    .ok_or("the sounds have not been loaded")?;
                sound::record(s, font, 44100)?
            }
            "descant" => file::to_bytes(self.score()).map_err(say)?,
            x => return Err(format!("Descant cannot write .{x} files")),
        };
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    // ---- Sound ----

    fn send(&self, m: Msg) -> Res<()> {
        let (tx, _) = self.out.as_ref().ok_or("no speakers were found")?;
        tx.send(m).map_err(|_| "the sound has stopped".into())
    }
    /// Send sound somewhere other than this machine's speakers, as tests do.
    pub fn plug(&mut self, tx: mpsc::Sender<Msg>, rate: u32) {
        self.out = Some((tx, rate));
        self.lineup.clear();
    }
    fn speakers(&mut self) -> Res<()> {
        #[cfg(feature = "device")]
        if self.out.is_none() {
            let s = device::Speakers::open(self.status.clone())?;
            self.out = Some((s.tx.clone(), s.rate));
            self.speakers = Some(s);
            self.lineup.clear();
            let _ = self.send(Msg::Speed(self.speed as f64 / 100.0));
            let _ = self.send(Msg::Click(self.click));
        }
        Ok(())
    }
    fn ready(&mut self) -> Res<()> {
        if self.font.is_none() {
            return Err("the sounds have not been loaded".into());
        }
        self.speakers()?;
        if self.loaded != self.rev || self.lineup.is_empty() {
            self.load();
        }
        Ok(())
    }
    fn load(&mut self) {
        let (Some(font), Some((_, rate))) = (&self.font, &self.out) else {
            return;
        };
        let plan = Arc::new(Plan::new(&trimmed(self.score())));
        let who = |v: &[sound::Player]| -> Vec<(u32, Option<Lane>, u8)> {
            v.iter().map(|p| (p.part, p.lane, p.program)).collect()
        };
        let new: Option<Vec<Desk>> =
            if self.lineup.is_empty() || who(&self.lineup) != who(&plan.players) {
                sound::desks(font, *rate, &plan).ok()
            } else {
                None
            };
        self.lineup = plan.players.clone();
        self.loaded = self.rev;
        let players = plan.players.clone();
        let _ = self.send(Msg::Load(plan, new));
        self.places(&players);
        let p = self.player();
        *self.live.lock().unwrap() = self.out.as_ref().map(|o| (o.0.clone(), p));
    }
    fn places(&self, v: &[sound::Player]) {
        let v = v
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let level = match self.solo {
                    None => 1.0,
                    Some(s) if s == i => 1.5,
                    _ => 0.25,
                };
                (p.place, level)
            })
            .collect();
        let _ = self.send(Msg::Places(v));
    }
    /// Who plays what is written at the caret.
    fn player(&self) -> usize {
        let l = self.caret.lane();
        self.lineup
            .iter()
            .position(|p| p.part == self.caret.part && p.lane.is_none_or(|x| x == l))
            .or_else(|| self.lineup.iter().position(|p| p.part == self.caret.part))
            .unwrap_or(0)
    }
    fn play(&mut self, from: T, again: Option<(T, T)>, count: T) -> Res<()> {
        self.ready()?;
        self.status.at.store(from, Ordering::Relaxed);
        self.status.playing.store(true, Ordering::Relaxed);
        self.send(Msg::Play { from, again, count })
    }
    fn hum(&mut self, on: bool) -> Res<Value> {
        #[cfg(feature = "device")]
        {
            if on {
                self.part().ok_or("add an instrument first")?;
                let _ = self.send(Msg::Stop);
                self.mic = Some(device::Microphone::open()?);
                self.humming = true;
                return Ok(Value::Null);
            }
            self.humming = false;
            let m = self.mic.take().ok_or("the microphone is not on")?;
            let v = std::mem::take(&mut *m.heard.lock().unwrap());
            let rate = m.rate;
            drop(m);
            self.heard(&v, rate)
        }
        #[cfg(not(feature = "device"))]
        {
            let _ = on;
            Err("there is no microphone here".into())
        }
    }
    /// Write down a recording at the caret.
    pub fn heard(&mut self, samples: &[f32], rate: u32) -> Res<Value> {
        let notes = hear::listen(samples, rate);
        if notes.is_empty() {
            return Err("nothing was heard; hum a little louder or closer".into());
        }
        let t = self.sel.as_ref().map_or(self.caret.t, |s| s.from);
        let tempo = self
            .score()
            .tempos
            .range(..=t)
            .next_back()
            .map_or(96, |x| *x.1);
        let (mut v, len) = hear::write(&notes, self.score().key_at(t), tempo as f64);
        // Into this player's range, by octaves, as singers with different voices expect.
        if let Some(p) = self.part() {
            let mut m: Vec<i32> = v.events.values().map(|e| e.notes[0].pitch.midi()).collect();
            m.sort_unstable();
            let mid = m[m.len() / 2];
            let up = (-3..=3).min_by_key(|o| {
                let x = mid + 12 * o;
                ((p.range.0 - x).max(x - p.range.1).max(0) * 100, o.abs())
            });
            let up = up.unwrap_or(0) as i8;
            for n in v.events.values_mut().flat_map(|e| &mut e.notes) {
                n.pitch.oct += up;
            }
        }
        let count = v.events.len();
        self.ed
            .write_over(self.caret.part, self.caret.lane(), t, len, v)
            .map_err(say)?;
        self.sel = None;
        self.changed();
        self.caret.t = t;
        self.at_caret();
        Ok(json!({ "notes": count }))
    }
    fn recorded(&mut self) -> Res<()> {
        self.pump();
        let Some((from, keys)) = self.record.take() else {
            return Ok(());
        };
        let _ = self.send(Msg::Click(self.click));
        if keys.is_empty() {
            return Ok(());
        }
        let grid = self.len().min(Q / 2);
        let keys: Vec<_> = keys.into_iter().map(|(t, k, d)| (t - from, k, d)).collect();
        let v = hear::fit(&keys, grid, self.score().key_at(from));
        let last = v.events.iter().next_back().map_or(0, |(t, e)| t + e.dur);
        self.ed
            .write_over(self.caret.part, self.caret.lane(), from, last, v)
            .map_err(say)?;
        self.changed();
        self.caret.t = from + last;
        self.on = None;
        self.room_to_write()
    }
    /// A key on a MIDI keyboard, as if one were plugged in.
    pub fn press(&self, m: [u8; 3]) {
        let at = self.status.at.load(Ordering::Relaxed);
        self.keys.lock().unwrap().push((at, m));
    }
    /// Look for keyboards that were plugged in or taken away.
    pub fn scan(&mut self) {
        #[cfg(feature = "device")]
        {
            let (keys, live, status) = (self.keys.clone(), self.live.clone(), self.status.clone());
            let to: Arc<dyn Fn([u8; 3]) + Send + Sync> = Arc::new(move |m| {
                // Heard first, written after.
                if let Some((tx, who)) = &*live.lock().unwrap() {
                    let _ = tx.send(Msg::Live(*who, m));
                }
                keys.lock()
                    .unwrap()
                    .push((status.at.load(Ordering::Relaxed), m));
            });
            self.boards.scan(&to);
            if !self.boards.names().is_empty() && self.lineup.is_empty() {
                let _ = self.ready();
            }
            if self
                .speakers
                .as_ref()
                .is_some_and(|s| s.lost.load(Ordering::Relaxed))
            {
                self.speakers = None;
                self.out = None;
                self.status.playing.store(false, Ordering::Relaxed);
                let _ = self.ready();
            }
        }
    }
    /// Take in what was played on keyboards. True when the score or the caret changed.
    pub fn pump(&mut self) -> bool {
        let news = self.near_by.as_mut().is_some_and(|n| n.news());
        let new = std::mem::take(&mut *self.keys.lock().unwrap());
        if new.is_empty() {
            return news;
        }
        if let Some(l) = &mut *self.live.lock().unwrap() {
            l.1 = self.player();
        }
        let before = (self.rev, self.caret);
        let playing = self.status.playing.load(Ordering::Relaxed);
        for (at, m) in new {
            let down = m[0] == 0x90 && m[2] > 0;
            if !down && m[0] != 0x80 && m[0] != 0x90 {
                continue;
            }
            let k = m[1];
            if let Some(r) = &mut self.record {
                r.1.push((at, k, down));
                continue;
            }
            if !down {
                self.down.retain(|x| *x != k);
                continue;
            }
            let chord = !self.down.is_empty() && self.fresh;
            self.down.push(k);
            if !self.listen || playing {
                continue;
            }
            let p = hear::spell(k as i32, self.score().key_at(self.caret.t));
            let _ = if let Some(k) = self.struck(k) {
                if chord {
                    self.sel = None;
                    self.change("Add to chord", |_, _, e| strike(e, k))
                } else {
                    self.put_drum(k)
                }
            } else if chord {
                self.sel = None;
                self.change("Add to chord", |_, _, e| add(e, p))
            } else {
                self.put(&[p])
            };
        }
        news || before != (self.rev, self.caret)
    }
}
/// Add a percussion instrument to what is struck together.
fn strike(e: &mut Event, key: u8) {
    let pitch = instruments::drum_place(key);
    if !e.notes.iter().any(|n| n.drum == key || n.pitch == pitch) {
        e.notes.push(Note {
            pitch,
            tie: false,
            drum: key,
        });
    }
    e.notes.sort_by_key(|n| (n.pitch.dia(), n.pitch.alter));
}
fn add(e: &mut Event, p: Pitch) {
    if !e.notes.iter().any(|n| n.pitch.midi() == p.midi()) {
        let tie = !e.notes.is_empty() && e.notes.iter().all(|n| n.tie);
        e.notes.push(Note {
            pitch: p,
            tie,
            drum: 0,
        });
    }
    tidy(e);
}
fn tidy(e: &mut Event) {
    e.notes.sort_by_key(|n| (n.pitch.dia(), n.pitch.alter));
    e.notes.dedup_by_key(|n| n.pitch);
}
/// Page settings that suit the score.
pub fn paper(s: &Score, p: &Paper) -> Options {
    let staves: usize = s
        .parts
        .iter()
        .filter(|x| p.part.is_none_or(|id| id == x.id))
        .map(|x| x.clefs.len())
        .sum();
    let paper = match p.paper.as_str() {
        "a4" => (210.0, 297.0),
        "tabloid" => (279.4, 431.8),
        _ => (215.9, 279.4),
    };
    let fits = match staves {
        0..=2 => 7.0,
        3..=4 => 6.0,
        5..=8 => 5.0,
        9..=14 => 4.2,
        // Everyone on one page, down to the smallest size a conductor can read.
        n => (paper.1 - 40.0) / (n as f64 * 10.5) * 4.0,
    };
    Options {
        paper,
        staff_mm: if p.staff > 0.0 {
            p.staff.clamp(2.0, 20.0)
        } else {
            fits.clamp(2.6, 7.0)
        },
        parts: p.part.map(|x| vec![x]),
        concert: p.concert,
        ..Default::default()
    }
}
