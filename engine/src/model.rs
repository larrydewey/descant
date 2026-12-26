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
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Art {
    Staccato,
    Tenuto,
    Accent,
    Marcato,
    Fermata,
    Trill,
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
}
fn is0(v: &u8) -> bool {
    *v == 0
}
impl Event {
    pub fn new(dur: T, pitches: &[Pitch]) -> Self {
        let mut notes: Vec<Note> = pitches
            .iter()
            .map(|&pitch| Note { pitch, tie: false })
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Clef {
    Treble,
    Treble8,
    Bass,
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
            Clef::Bass => 18,
            Clef::Alto => 24,
            Clef::Tenor => 22,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mark {
    Dynamic(String),
    Text(String),
    Hairpin { grow: bool, end: T },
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
    /// Sharps positive, flats negative; sounding key.
    pub keys: BTreeMap<T, i8>,
    /// Quarter notes per minute.
    pub tempos: BTreeMap<T, u32>,
    pub chords: BTreeMap<T, String>,
    pub rehearsal: BTreeMap<T, String>,
    pub barlines: BTreeMap<T, Barline>,
    pub takes: BTreeMap<u32, TakeSet>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bar {
    pub start: T,
    pub end: T,
    pub meter: Meter,
    pub key: i8,
    pub number: u32,
    pub pickup: bool,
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
            keys: BTreeMap::from([(0, 0)]),
            tempos: BTreeMap::from([(0, 96)]),
            chords: BTreeMap::new(),
            rehearsal: BTreeMap::new(),
            barlines: BTreeMap::new(),
            takes: BTreeMap::new(),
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
        let mut v = vec![];
        let (mut t, mut n) = (0, if self.pickup > 0 { 0 } else { 1 });
        while t < self.end.max(1) {
            let meter = self.meter_at(t);
            let pickup = t == 0 && self.pickup > 0;
            let mut end = t + if pickup { self.pickup } else { meter.bar() };
            // A meter change always starts a new bar, even if that cuts the previous one short.
            if let Some((&c, _)) = self.meters.range(t + 1..end).next() {
                end = c;
            }
            v.push(Bar {
                start: t,
                end,
                key: self.key_at(t),
                meter,
                number: n,
                pickup,
            });
            t = end;
            n += 1;
        }
        v
    }
}
