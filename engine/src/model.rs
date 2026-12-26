use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Time in ticks. A quarter note is `Q`, divisible by 2^5, 3^2, 5 and 7 so common tuplets are exact.
pub type T = i64;
pub const Q: T = 10080;
pub const WHOLE: T = 4 * Q;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Pitch {
    /// 0 = C … 6 = B
    pub step: u8,
    pub alter: i8,
    pub oct: i8,
}
pub const NAT: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
impl Pitch {
    pub fn new(step: u8, alter: i8, oct: i8) -> Self {
        Self { step, alter, oct }
    }
    pub fn midi(self) -> i32 {
        12 * (self.oct as i32 + 1) + NAT[self.step as usize] + self.alter as i32
    }
    /// Diatonic index: C0 = 0, one per letter name.
    pub fn dia(self) -> i32 {
        self.oct as i32 * 7 + self.step as i32
    }
    /// Move by a spelled interval, e.g. a major second up is (1, 2).
    pub fn transpose(self, i: Interval) -> Self {
        let d = self.dia() + i.steps;
        let (step, oct) = (d.rem_euclid(7) as u8, d.div_euclid(7) as i8);
        let natural = Pitch {
            step,
            alter: 0,
            oct,
        }
        .midi();
        let mut p = Pitch {
            step,
            oct,
            alter: (self.midi() + i.semis - natural) as i8,
        };
        // Never spell with triple sharps or flats; respell on the neighbouring letter instead.
        while p.alter.abs() > 2 {
            let nd = p.dia() + p.alter.signum() as i32;
            let (s, o) = (nd.rem_euclid(7) as u8, nd.div_euclid(7) as i8);
            let nat = Pitch {
                step: s,
                alter: 0,
                oct: o,
            }
            .midi();
            p = Pitch {
                step: s,
                oct: o,
                alter: (p.midi() - nat) as i8,
            };
        }
        p
    }
    pub fn name(self) -> String {
        let a = match self.alter {
            2 => "##",
            1 => "#",
            -1 => "b",
            -2 => "bb",
            _ => "",
        };
        format!(
            "{}{}{}",
            ['C', 'D', 'E', 'F', 'G', 'A', 'B'][self.step as usize],
            a,
            self.oct
        )
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interval {
    pub steps: i32,
    pub semis: i32,
}
impl Interval {
    pub fn inverse(self) -> Self {
        Self {
            steps: -self.steps,
            semis: -self.semis,
        }
    }
    /// How far this interval moves a key signature round the circle of fifths.
    pub fn fifths(self) -> i32 {
        let f = [0, 2, 4, -1, 1, 3, 5][self.steps.rem_euclid(7) as usize];
        let nat = NAT[self.steps.rem_euclid(7) as usize] + 12 * self.steps.div_euclid(7);
        f + 7 * (self.semis - nat)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub pitch: Pitch,
    /// Tied to the same pitch in the next event. Long notes do not need this; they split by themselves.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tie: bool,
    /// Unpitched percussion only: the General MIDI key struck, or 0 for the usual one at this place on the staff.
    #[serde(default, skip_serializing_if = "is0")]
    pub drum: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Art {
    Staccato,
    Tenuto,
    Accent,
    Marcato,
    Fermata,
    Trill,
    Staccatissimo,
    Turn,
    InvertedTurn,
    /// With the stroke: down and back.
    Mordent,
    /// Without the stroke: up and back.
    ShortTrill,
    /// A chord rolled from the bottom up.
    Arpeggio,
    Breath,
    Caesura,
}
impl Art {
    /// Belongs to the end of a note, so it stays with the last piece when a note is split.
    pub fn at_end(self) -> bool {
        matches!(self, Art::Fermata | Art::Breath | Art::Caesura)
    }
}
/// A small note or chord squeezed in before an event. It takes no time of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grace {
    pub notes: Vec<Pitch>,
    /// Written value: 4 quarter, 8 eighth, 16 …
    pub value: u16,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slash: bool,
    /// A slur runs from here to the main note.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slur: bool,
    /// A slur ends here: one from an earlier grace note, or else one from the music before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slur_end: bool,
    /// A slur starts here and carries on past the main note. The main note counts it among its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slur_on: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lyric {
    pub verse: u8,
    pub text: String,
    /// A hyphen follows: the word continues on the next note.
    pub hyphen: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub dur: T,
    pub notes: Vec<Note>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arts: Vec<Art>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lyrics: Vec<Lyric>,
    #[serde(default, skip_serializing_if = "is0")]
    pub slur_start: u8,
    #[serde(default, skip_serializing_if = "is0")]
    pub slur_stop: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grace: Vec<Grace>,
    /// Strokes through the stem: the note is repeated quickly. 0 to 4.
    #[serde(default, skip_serializing_if = "is0")]
    pub tremolo: u8,
    /// Strokes of a tremolo that goes back and forth between this and the next note of the same length.
    #[serde(default, skip_serializing_if = "is0")]
    pub pair: u8,
    /// Another player's music, printed small as a guide and not played.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cue: bool,
}
fn is0(v: &u8) -> bool {
    *v == 0
}
impl Event {
    pub fn new(dur: T, pitches: &[Pitch]) -> Self {
        let mut notes: Vec<Note> = pitches
            .iter()
            .map(|&pitch| Note {
                pitch,
                tie: false,
                drum: 0,
            })
            .collect();
        notes.sort_by_key(|n| (n.pitch.dia(), n.pitch.alter));
        Self {
            dur,
            notes,
            ..Default::default()
        }
    }
}
/// `actual` notes in the time of `normal`, filling `dur` ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tuplet {
    pub actual: u8,
    pub normal: u8,
    pub dur: T,
}

/// One rhythmic line. Silence is simply the absence of an event.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voice {
    pub events: BTreeMap<T, Event>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tuplets: BTreeMap<T, Tuplet>,
}
impl Voice {
    pub fn is_empty(&self) -> bool {
        self.events.is_empty() && self.tuplets.is_empty()
    }
    /// For a note in a tremolo between two: where the first one is, and how many strokes.
    pub fn pair(&self, t: T) -> Option<(T, u8)> {
        let whole = |a: T| -> Option<u8> {
            let e = self.events.get(&a).filter(|e| e.pair > 0)?;
            let next = self.events.get(&(a + e.dur))?;
            let free = |x: T| {
                let u = self.tuplets.range(..=x).next_back();
                u.is_none_or(|(s, u)| s + u.dur <= x)
            };
            (next.dur == e.dur && free(a) && free(a + e.dur)).then_some(e.pair)
        };
        // Count from the start of a run of them, so that no note belongs to two.
        let mut a = t;
        while let Some((&p, _)) = self
            .events
            .range(..a)
            .next_back()
            .filter(|(p, e)| *p + e.dur == a && whole(**p).is_some())
        {
            a = p;
        }
        while a < t {
            let d = self.events.get(&a)?.dur;
            if a + d == t {
                return whole(a).map(|n| (a, n));
            }
            a += if whole(a).is_some() { 2 * d } else { d };
        }
        whole(t).map(|n| (t, n))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Clef {
    Treble,
    Treble8,
    Treble8Up,
    Bass,
    Bass8,
    Alto,
    Tenor,
    Percussion,
}
impl Clef {
    /// Diatonic index of the bottom staff line.
    pub fn bottom(self) -> i32 {
        match self {
            Clef::Treble | Clef::Percussion => 30,
            Clef::Treble8 => 23,
            Clef::Treble8Up => 37,
            Clef::Bass => 18,
            Clef::Bass8 => 11,
            Clef::Alto => 24,
            Clef::Tenor => 22,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mark {
    Dynamic(String),
    Text(String),
    Hairpin {
        grow: bool,
        end: T,
        /// Written "cresc. - - -" or "dim. - - -" instead of drawn.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        words: bool,
    },
    Pedal {
        end: T,
    },
    /// Notes starting before `end` on this staff are printed `shift` octaves lower than they sound.
    Octave {
        staff: u8,
        shift: i8,
        end: T,
    },
}

pub type Lane = (u8, u8);
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub id: u32,
    pub name: String,
    pub short: String,
    pub family: String,
    /// General MIDI program, 0-based.
    pub program: u8,
    pub clefs: Vec<Clef>,
    /// Written pitch to sounding pitch. Notes are always stored at sounding pitch.
    pub transpose: Interval,
    /// Comfortable range as MIDI numbers, sounding.
    pub range: (i32, i32),
    #[serde(with = "lanes")]
    pub voices: BTreeMap<Lane, Voice>,
    pub marks: BTreeMap<T, Vec<Mark>>,
    /// Clefs that change along the way, as (staff, new clef).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub clef_changes: BTreeMap<T, Vec<(u8, Clef)>>,
    /// Meters only this player reads. The barlines stay together with everyone else's, so a bar of 6/8 against
    /// 2/4 takes the same time. Each lasts until the next one here or in the score.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub meters: BTreeMap<T, Meter>,
}
impl Part {
    /// Drums and cymbals: places on the staff mean instruments, not pitches.
    pub fn unpitched(&self) -> bool {
        self.clefs.first() == Some(&Clef::Percussion)
    }
    /// The General MIDI key a note strikes.
    pub fn drum(&self, n: &Note) -> u8 {
        match (n.drum, self.program) {
            (0, 0) => crate::instruments::drum_at(n.pitch),
            (0, p) => p,
            (d, _) => d,
        }
    }
    /// The bars as this player reads them.
    pub fn bars(&self, bars: &[Bar]) -> Vec<Bar> {
        let mut out = bars.to_vec();
        if self.meters.is_empty() {
            return out;
        }
        let mut own: Option<Meter> = None;
        for (i, b) in out.iter_mut().enumerate() {
            if i > 0 && bars[i - 1].meter != bars[i].meter {
                own = None;
            }
            let from = if i == 0 { 0 } else { bars[i].start };
            if let Some((_, m)) = self.meters.range(from..b.end).next_back() {
                own = Some(m.clone());
            }
            if let Some(m) = own.as_ref().filter(|m| **m != b.meter) {
                let (a, z) = (m.bar(), b.meter.bar());
                b.stretch = (a, z);
                b.shift = b.shift * a / z;
                b.meter = m.clone();
            }
        }
        out
    }
    /// Every clef of one staff in order; the first is at 0.
    pub fn clef_line(&self, staff: u8) -> BTreeMap<T, Clef> {
        let first = self.clefs.get(staff as usize).copied();
        let mut m = BTreeMap::from([(0, first.unwrap_or(Clef::Treble))]);
        for (&t, v) in &self.clef_changes {
            m.extend(v.iter().filter(|c| c.0 == staff).map(|c| (t, c.1)));
        }
        m
    }
}
mod lanes {
    use super::*;
    use serde::{Deserializer, Serializer};
    pub fn serialize<S: Serializer>(m: &BTreeMap<Lane, Voice>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(m.iter())
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<BTreeMap<Lane, Voice>, D::Error> {
        Ok(Vec::<(Lane, Voice)>::deserialize(d)?.into_iter().collect())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meter {
    pub num: u8,
    pub den: u8,
}
impl Meter {
    pub fn bar(&self) -> T {
        WHOLE * self.num as T / self.den as T
    }
    pub fn compound(&self) -> bool {
        self.num > 3 && self.num.is_multiple_of(3) && self.den >= 8
    }
    /// Beat lengths, in order.
    pub fn beats(&self) -> Vec<T> {
        let u = WHOLE / self.den as T;
        if self.compound() {
            return vec![3 * u; self.num as usize / 3];
        }
        if self.den >= 8 && self.num > 3 {
            let mut left = self.num as T;
            let mut v = vec![];
            while left > 0 {
                let g = if left == 3 { 3 } else { 2 };
                v.push(g * u);
                left -= g;
            }
            return v;
        }
        vec![u; self.num as usize]
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Barline {
    RepeatStart,
    RepeatEnd,
    Double,
    /// One repeat ends and the next begins.
    RepeatBoth,
}
impl Barline {
    pub fn starts(self) -> bool {
        matches!(self, Barline::RepeatStart | Barline::RepeatBoth)
    }
    pub fn ends(self) -> bool {
        matches!(self, Barline::RepeatEnd | Barline::RepeatBoth)
    }
}
/// Where to stop after jumping back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Until {
    End,
    Fine,
    Coda,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Sign {
    Segno,
    Coda,
    ToCoda,
    Fine,
    /// Back to the beginning.
    DaCapo(Until),
    /// Back to the segno.
    DalSegno(Until),
}
/// First, second and later endings: played only on the numbered times through.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ending {
    pub end: T,
    pub numbers: Vec<u8>,
    /// The bracket has no closing hook.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
}

/// A saved alternative for a passage.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clip {
    pub lanes: Vec<(u32, Lane, Voice)>,
    pub chords: BTreeMap<T, String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakeSet {
    pub from: T,
    pub to: T,
    pub parts: Vec<u32>,
    pub names: Vec<String>,
    /// The active slot is stale by design: its music is the score itself.
    pub clips: Vec<Clip>,
    pub active: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Score {
    pub title: String,
    pub composer: String,
    pub parts: Vec<Part>,
    pub end: T,
    /// Length of an opening incomplete bar, or 0.
    pub pickup: T,
    pub meters: BTreeMap<T, Meter>,
    /// Bars that are longer or shorter than their meter says.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub odd_bars: BTreeMap<T, OddBar>,
    /// Sharps positive, flats negative; sounding key.
    pub keys: BTreeMap<T, i8>,
    /// Quarter notes per minute.
    pub tempos: BTreeMap<T, u32>,
    pub chords: BTreeMap<T, String>,
    pub rehearsal: BTreeMap<T, String>,
    pub barlines: BTreeMap<T, Barline>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub endings: BTreeMap<T, Ending>,
    /// Jumps and the places they lead to, each at a barline.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub signs: BTreeMap<T, Vec<Sign>>,
    pub takes: BTreeMap<u32, TakeSet>,
    /// Where the players sit when the score is played.
    #[serde(default, skip_serializing_if = "Room::is_plain")]
    pub room: Room,
}
/// The place a score is played in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Room {
    /// 0 for the usual one, or a room chosen by number from 1.
    pub kind: u8,
    pub places: Vec<Place>,
}
impl Room {
    pub fn is_plain(&self) -> bool {
        *self == Room::default()
    }
}
/// Where one player, or one voice of a choir, stands. Anyone not listed has a usual place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub part: u32,
    pub lane: Option<Lane>,
    /// -100 far left to 100 far right.
    pub x: i16,
    /// 0 next to the listener to 100 at the back wall.
    pub y: i16,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bar {
    pub start: T,
    pub end: T,
    pub meter: Meter,
    pub key: i8,
    pub number: u32,
    pub pickup: bool,
    /// False for a pickup, or the second half of a bar split by a repeat.
    pub counted: bool,
    /// How far into a full bar this one begins, so beats fall in the right places.
    pub shift: T,
    /// Written length to real length, for a player with a meter of their own.
    pub stretch: (T, T),
}
impl Bar {
    /// A moment in the bar, as written.
    pub fn written(&self, t: T) -> T {
        self.start + (t - self.start) * self.stretch.0 / self.stretch.1
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OddBar {
    pub len: T,
    /// Takes a bar number of its own.
    pub counted: bool,
}

impl Default for Score {
    fn default() -> Self {
        Score {
            title: String::new(),
            composer: String::new(),
            parts: vec![],
            end: 0,
            pickup: 0,
            meters: BTreeMap::from([(0, Meter { num: 4, den: 4 })]),
            odd_bars: BTreeMap::new(),
            keys: BTreeMap::from([(0, 0)]),
            tempos: BTreeMap::from([(0, 96)]),
            chords: BTreeMap::new(),
            rehearsal: BTreeMap::new(),
            barlines: BTreeMap::new(),
            endings: BTreeMap::new(),
            signs: BTreeMap::new(),
            takes: BTreeMap::new(),
            room: Room::default(),
        }
    }
}
impl Score {
    pub fn part(&self, id: u32) -> Option<&Part> {
        self.parts.iter().find(|p| p.id == id)
    }
    pub fn part_mut(&mut self, id: u32) -> Option<&mut Part> {
        self.parts.iter_mut().find(|p| p.id == id)
    }
    pub fn starts_repeat(&self, t: T) -> bool {
        self.barlines.get(&t).is_some_and(|b| b.starts())
    }
    pub fn ends_repeat(&self, t: T) -> bool {
        self.barlines.get(&t).is_some_and(|b| b.ends())
    }
    pub fn key_at(&self, t: T) -> i8 {
        self.keys.range(..=t).next_back().map_or(0, |k| *k.1)
    }
    pub fn meter_at(&self, t: T) -> Meter {
        self.meters
            .range(..=t)
            .next_back()
            .map_or(Meter { num: 4, den: 4 }, |m| m.1.clone())
    }
    pub fn bars(&self) -> Vec<Bar> {
        let mut v: Vec<Bar> = vec![];
        let (mut t, mut n) = (0, 0);
        while t < self.end.max(1) {
            let meter = self.meter_at(t);
            let pickup = t == 0 && self.pickup > 0;
            let odd = self.odd_bars.get(&t).filter(|o| o.len > 0 && !pickup);
            let full = meter.bar();
            let mut end = t + if pickup {
                self.pickup
            } else {
                odd.map_or(full, |o| o.len)
            };
            // A meter change always starts a new bar, even if that cuts the previous one short.
            if let Some((&c, _)) = self.meters.range(t + 1..end).next() {
                end = c;
            }
            let counted = !pickup && odd.is_none_or(|o| o.counted);
            if counted {
                n += 1;
            }
            let shift = if pickup {
                (full - (end - t)).max(0)
            } else if counted {
                0
            } else {
                // The rest of a split bar carries on from where the first half stopped.
                let before = v.last().map_or(0, |b| b.shift + b.end - b.start);
                if before + (end - t) <= full {
                    before
                } else {
                    0
                }
            };
            v.push(Bar {
                start: t,
                end,
                key: self.key_at(t),
                meter,
                number: n,
                pickup,
                counted,
                shift,
                stretch: (1, 1),
            });
            t = end;
        }
        v
    }
}
