//! Turns a score into sound: a sampler for every player, each with a place in a room.
//!
//! `Band` does all the work and knows nothing about sound cards, so a recording and live playback are
//! the same music. `device.rs` runs one from the sound card's own thread.
use descant_engine::{midi, model::*};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};
use std::sync::{
    atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering},
    mpsc, Arc,
};

/// Samples worked out at a time.
const BLOCK: usize = 64;
const DEFAULT_TEMPO: u32 = 96;
/// The channel on which every key is another drum.
const DRUMS: i32 = 9;

#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub part: u32,
    pub lane: Option<Lane>,
    pub name: String,
    pub program: u8,
    /// Plays drums, where every key is an instrument.
    pub drums: bool,
    pub place: (i16, i16),
}
/// A score worked out for playing, in ticks from the start with repeats written out.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub players: Vec<Player>,
    events: Vec<(T, u8, u16, [u8; 3])>,
    /// Start in playing time, and the passage of the score heard there.
    order: Vec<(T, T, T)>,
    tempos: Vec<(T, u32)>,
    beats: Vec<(T, bool)>,
    pub end: T,
    pub room: u8,
}
pub fn voice_name(p: &Part, lane: Lane) -> String {
    let both = p.clefs.len() > 1;
    match (p.name.as_str(), lane) {
        ("Choir", (0, 0)) => "Soprano".into(),
        ("Choir", (0, 1)) => "Alto".into(),
        ("Choir", (1, 0)) => "Tenor".into(),
        ("Choir", (1, 1)) => "Bass".into(),
        (_, (s, v)) => {
            let line =
                ["Main line", "Second line", "Third line", "Fourth line"][(v as usize).min(3)];
            if both {
                format!(
                    "{}, {}",
                    if s == 0 { "Upper staff" } else { "Lower staff" },
                    line.to_lowercase()
                )
            } else {
                line.into()
            }
        }
    }
}
/// The recorded instrument for a part. Strings as one instrument, as in many MIDI files, become the section that
/// plays that high or low, and a lone violin is one violin and not twelve.
fn chosen(s: &Score, p: &Part) -> u8 {
    match p.program {
        44 | 45 | 48..=51 if !p.unpitched() => {
            let notes = p.voices.values().flat_map(|v| v.events.values());
            let (mut sum, mut n) = (0, 0);
            for k in notes.flat_map(|e| &e.notes) {
                sum += k.pitch.midi();
                n += 1;
            }
            match (sum / n.max(1), p.range) {
                (0, (low, _)) if low < 34 => 43,
                (0, (low, _)) if low < 46 => 42,
                (0, (low, _)) if low < 52 => 41,
                (0, _) => 40,
                (..=40, _) => 43,
                (..=54, _) => 42,
                (..=62, _) => 41,
                _ => 40,
            }
        }
        40 if p.name.to_lowercase().starts_with("violin")
            && s.parts
                .iter()
                .filter(|q| matches!(q.program, 40 | 41))
                .count()
                == 1
            && !p.name.to_lowercase().starts_with("violins") =>
        {
            110
        }
        x => x,
    }
}
/// Everyone who plays, and where they stand.
pub fn players(s: &Score) -> Vec<Player> {
    let mut v: Vec<Player> = vec![];
    for p in &s.parts {
        for lane in midi::players(p) {
            v.push(Player {
                part: p.id,
                lane,
                name: lane.map_or(p.name.clone(), |l| voice_name(p, l)),
                program: chosen(s, p),
                drums: p.unpitched(),
                place: (0, 0),
            });
        }
    }
    // Without a choice, an arc in score order: from the left, round the back, to the right.
    // Large groups sit in rows, strings and voices in front and brass and percussion behind.
    let n = v.len();
    let mut rows: Vec<Vec<usize>> = vec![(0..n).collect()];
    if n > 8 {
        let family = |i: usize| {
            let p = s.parts.iter().find(|p| p.id == v[i].part);
            p.map_or("", |p| p.family.as_str())
        };
        rows = vec![vec![]; 3];
        for i in 0..n {
            rows[match family(i) {
                "Strings" | "Voice" => 0,
                "Brass" | "Percussion" => 2,
                _ => 1,
            }]
            .push(i);
        }
        rows = rows
            .iter()
            .flat_map(|r| {
                let each = r.len().div_ceil(r.len().div_ceil(9).max(1)).max(1);
                r.chunks(each).map(<[usize]>::to_vec)
            })
            .collect();
    }
    let deep = rows.len();
    let mut usual = vec![(0, 0); n];
    for (k, row) in rows.iter().enumerate() {
        for (i, &at) in row.iter().enumerate() {
            let u = if row.len() == 1 {
                0.5
            } else {
                i as f64 / (row.len() - 1) as f64
            };
            let a = std::f64::consts::PI * (1.0 - u);
            usual[at] = if n > 8 {
                let back = k as f64 / (deep - 1).max(1) as f64;
                let wide = (64.0 + 24.0 * back) * if row.len() < 4 { 0.5 } else { 1.0 };
                (
                    ((2.0 * u - 1.0) * wide) as i16,
                    (14.0 + 70.0 * back + a.sin() * 14.0) as i16,
                )
            } else {
                (
                    (a.cos() * if n < 3 { 35.0 } else { 62.0 }) as i16,
                    (28.0 + a.sin() * if n < 3 { 0.0 } else { 34.0 }) as i16,
                )
            };
        }
    }
    for (p, usual) in v.iter_mut().zip(usual) {
        p.place = s
            .room
            .places
            .iter()
            .find(|q| q.part == p.part && q.lane == p.lane)
            .map_or(usual, |q| (q.x.clamp(-100, 100), q.y.clamp(0, 100)));
    }
    v
}
impl Plan {
    pub fn new(s: &Score) -> Plan {
        let mut order = vec![];
        let mut at = 0;
        for (a, b) in midi::play_order(s) {
            order.push((at, a, b));
            at += b - a;
        }
        let mut events = vec![];
        for (i, t) in midi::play(s).into_iter().enumerate() {
            events.extend(t.events.into_iter().map(|(t, o, m)| (t, o, i as u16, m)));
        }
        events.sort_by_key(|e| (e.0, e.1));
        let speed = |t: T| {
            s.tempos
                .range(..=t)
                .next_back()
                .map_or(DEFAULT_TEMPO, |x| *x.1)
                .max(1)
        };
        let (mut tempos, mut beats) = (vec![], vec![]);
        let bars = s.bars();
        for &(at, a, b) in &order {
            tempos.push((at, speed(a)));
            tempos.extend(
                s.tempos
                    .range(a + 1..b)
                    .map(|(t, q)| (t - a + at, *q.max(&1))),
            );
            for bar in &bars {
                let mut t = bar.start - bar.shift;
                for (i, d) in bar.meter.beats().into_iter().enumerate() {
                    if t >= bar.start && t < bar.end && t >= a && t < b {
                        beats.push((t - a + at, i == 0));
                    }
                    t += d;
                }
            }
        }
        beats.sort();
        Plan {
            players: players(s),
            events,
            order,
            tempos,
            beats,
            end: at,
            room: s.room.kind,
        }
    }
    /// The place in the score heard at a moment of playing.
    pub fn heard(&self, at: T) -> T {
        let i = self.order.partition_point(|o| o.0 <= at).max(1) - 1;
        self.order
            .get(i)
            .map_or(0, |&(s, a, b)| (a + at - s).clamp(a, b))
    }
    /// The first moment of playing at which a place in the score is heard.
    pub fn when(&self, t: T) -> T {
        self.order
            .iter()
            .find(|&&(_, a, b)| t >= a && t < b)
            .map_or(if t <= 0 { 0 } else { self.end }, |&(s, a, _)| s + t - a)
    }
    fn tempo(&self, at: T) -> f64 {
        let i = self.tempos.partition_point(|x| x.0 <= at).max(1) - 1;
        self.tempos.get(i).map_or(DEFAULT_TEMPO, |x| x.1) as f64
    }
}

fn has(font: &SoundFont, bank: u8, program: u8) -> bool {
    font.get_presets()
        .iter()
        .any(|x| x.get_bank_number() == bank as i32 && x.get_patch_number() == program as i32)
}
/// The closest instrument in the bundled sounds.
fn program(font: &SoundFont, want: u8) -> u8 {
    let near = match want {
        1..=3 => 0,
        5 => 4,
        7 => 6,
        8 | 10 => 9,
        15 => 12,
        16..=18 | 20 => 19,
        23 => 21,
        27..=31 => 26,
        33..=39 => 32,
        52..=54 | 85 | 91 => 52,
        59 => 56,
        55 | 61..=63 => 60,
        75..=79 => 73,
        88..=95 => 48,
        104 | 106 | 107 => 24,
        108 => 12,
        112..=119 => 47,
        x => x,
    };
    [want, near, 0]
        .into_iter()
        .find(|p| has(font, 0, *p))
        .unwrap_or(0)
}
/// The recordings from the second collection are louder than the orchestra's.
fn trim(program: u8) -> f32 {
    match program {
        16..=23 | 64 | 65 | 67 | 69 => 0.42,
        24..=39 | 52..=54 | 104..=107 => 0.55,
        0..=7 | 74 => 0.8,
        _ => 1.0,
    }
}
/// One player's instrument and where its sound is coming from.
pub struct Desk {
    synth: Synthesizer,
    left: f32,
    right: f32,
    send: f32,
    dull: f32,
    low: (f32, f32),
    taps: Vec<(u8, i64)>,
    drums: bool,
    trim: f32,
}
impl Desk {
    pub fn new(font: &Arc<SoundFont>, rate: u32, p: &Player) -> Result<Desk, String> {
        let mut set = SynthesizerSettings::new(rate as i32);
        set.block_size = BLOCK;
        set.maximum_polyphony = 64;
        set.enable_reverb_and_chorus = false;
        let mut synth = Synthesizer::new(font, &set).map_err(|e| e.to_string())?;
        // One channel for every way of playing, each with its own recordings.
        let program = program(font, p.program);
        for ch in 0..16u8 {
            let bank = if has(font, ch, program) { ch } else { 0 };
            synth.process_midi_message(ch as i32, 0xB0, 0, bank as i32);
            synth.process_midi_message(ch as i32, 0xC0, program as i32, 0);
        }
        synth.process_midi_message(DRUMS, 0xB0, 0, 0);
        synth.process_midi_message(DRUMS, 0xC0, 0, 0);
        let mut d = Desk {
            synth,
            left: 0.0,
            right: 0.0,
            send: 0.0,
            dull: 1.0,
            low: (0.0, 0.0),
            taps: vec![],
            drums: p.drums,
            trim: if p.drums { 1.0 } else { trim(program) },
        };
        d.even();
        d.place(p.place, 1.0, rate);
        Ok(d)
    }
    /// Further away is quieter, duller and has more of the room in it.
    pub fn place(&mut self, (x, y): (i16, i16), level: f32, rate: u32) {
        let level = level * self.trim;
        let far = y as f32 / 100.0;
        let gain = level * 1.25 / (1.0 + 2.4 * far * far + 0.5 * far);
        let a = (x as f32 / 100.0 * 0.92 + 1.0) * std::f32::consts::FRAC_PI_4;
        self.left = a.cos() * std::f32::consts::SQRT_2 * gain;
        self.right = a.sin() * std::f32::consts::SQRT_2 * gain;
        self.send = level * (0.35 + 0.5 * far) * 0.8;
        let cut = 16000.0 * (1.0 - 0.72 * far);
        self.dull = 1.0 - (-2.0 * std::f32::consts::PI * cut / rate as f32).exp();
    }
    fn send(&mut self, m: [u8; 3]) {
        let ch = if self.drums {
            DRUMS
        } else {
            (m[0] & 15) as i32
        };
        self.synth
            .process_midi_message(ch, (m[0] & 0xF0) as i32, m[1] as i32, m[2] as i32);
    }
    /// No swelling, and the pedal up.
    fn even(&mut self) {
        for ch in 0..16 {
            self.synth
                .process_midi_message(ch, 0xB0, 11, midi::EVEN as i32);
            self.synth.process_midi_message(ch, 0xB0, 64, 0);
        }
    }
}

pub const ROOMS: [&str; 4] = ["Living room", "Concert hall", "Chapel", "Cathedral"];
/// Echo time in seconds, how much of it there is, and how quickly the high notes fade.
const ECHO: [(f32, f32, f32); 4] = [
    (0.4, 0.16, 0.45),
    (1.9, 0.32, 0.3),
    (2.4, 0.4, 0.35),
    (4.6, 0.55, 0.25),
];
/// Schroeder's reverberator with Moorer's damping, tuned like the public-domain Freeverb.
struct Echo {
    combs: Vec<(Vec<f32>, usize, f32, f32)>,
    passes: Vec<(Vec<f32>, usize)>,
    wet: f32,
    damp: f32,
}
impl Echo {
    fn new(rate: u32, kind: u8) -> Echo {
        let (time, wet, damp) = ECHO[(kind as usize).min(3)];
        let k = rate as f32 / 44100.0;
        const COMB: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        let combs = [0, 23]
            .iter()
            .flat_map(|s| COMB.map(|n| n + s))
            .map(|n| {
                let len = (n as f32 * k) as usize;
                // Lose 60 dB in the room's echo time.
                let g = 10f32.powf(-3.0 * len as f32 / rate as f32 / time);
                (vec![0.0; len], 0, g, 0.0)
            })
            .collect();
        let passes = [0, 23]
            .iter()
            .flat_map(|s| [556, 441, 341, 225].map(|n| n + s))
            .map(|n| (vec![0.0; (n as f32 * k) as usize], 0))
            .collect();
        Echo {
            combs,
            passes,
            wet,
            damp,
        }
    }
    fn run(&mut self, x: f32) -> (f32, f32) {
        let mut out = [0.0f32; 2];
        for (i, (b, at, g, low)) in self.combs.iter_mut().enumerate() {
            let y = b[*at];
            *low = y * (1.0 - self.damp) + *low * self.damp;
            b[*at] = x * 0.03 + *low * *g + 1e-20;
            *at = (*at + 1) % b.len();
            out[i / 8] += y;
        }
        for (i, (b, at)) in self.passes.iter_mut().enumerate() {
            let y = b[*at];
            let x = out[i / 4];
            b[*at] = x + y * 0.5;
            *at = (*at + 1) % b.len();
            out[i / 4] = y - x;
        }
        (out[0] * self.wet * 3.0, out[1] * self.wet * 3.0)
    }
}

/// What the screen asks of the sound.
pub enum Msg {
    /// New music, with new instruments when the players changed.
    Load(Arc<Plan>, Option<Vec<Desk>>),
    /// From a place in the score, and a passage to repeat. `count` clicks a bar first.
    Play {
        from: T,
        again: Option<(T, T)>,
        count: T,
    },
    Stop,
    Speed(f64),
    /// Click on every beat.
    Click(bool),
    Room(u8),
    Places(Vec<((i16, i16), f32)>),
    /// A key pressed or let go on a MIDI keyboard.
    Live(usize, [u8; 3]),
    /// Let a note be heard for a moment.
    Tap(usize, Vec<u8>),
}
/// What the screen can read at any time.
#[derive(Default)]
pub struct Status {
    pub playing: AtomicBool,
    /// The place in the score now sounding.
    pub at: AtomicI64,
    /// Loudest recent sample, as the bits of an `f32`.
    pub peak: AtomicU32,
}
pub struct Band {
    rate: u32,
    plan: Arc<Plan>,
    desks: Vec<Desk>,
    echo: Echo,
    inbox: mpsc::Receiver<Msg>,
    pub status: Arc<Status>,
    /// Playing time in ticks, below the starting point while counting in.
    at: f64,
    start: T,
    next: usize,
    beat: usize,
    playing: bool,
    again: Option<(T, T)>,
    speed: f64,
    click: bool,
    ping: (f32, f32, f32),
    limit: f32,
    now: i64,
    buf: [[f32; BLOCK]; 2],
    out: [[f32; BLOCK]; 2],
    used: usize,
}
impl Band {
    pub fn new(rate: u32, inbox: mpsc::Receiver<Msg>, status: Arc<Status>) -> Band {
        Band {
            rate,
            plan: Arc::default(),
            desks: vec![],
            echo: Echo::new(rate, 1),
            inbox,
            status,
            at: 0.0,
            start: 0,
            next: 0,
            beat: 0,
            playing: false,
            again: None,
            speed: 1.0,
            click: false,
            ping: (0.0, 0.0, 0.0),
            limit: 1.0,
            now: 0,
            buf: [[0.0; BLOCK]; 2],
            out: [[0.0; BLOCK]; 2],
            used: BLOCK,
        }
    }
    fn hush(&mut self) {
        for d in &mut self.desks {
            d.synth.note_off_all(false);
            d.even();
            d.taps.clear();
        }
    }
    fn jump(&mut self, at: T) {
        self.at = at as f64;
        self.next = self.plan.events.partition_point(|e| e.0 < at);
        self.beat = self.plan.beats.partition_point(|b| b.0 < at);
        // A pedal already down is still down, and whoever is half way through a swell is that loud.
        let mut now = std::collections::BTreeMap::new();
        for e in self.plan.events[..self.next]
            .iter()
            .filter(|e| e.3[0] & 0xF0 == 0xB0)
        {
            now.insert((e.2, e.3[0], e.3[1]), e.3[2]);
        }
        for ((i, a, b), c) in now {
            if let Some(d) = self.desks.get_mut(i as usize) {
                d.send([a, b, c]);
            }
        }
    }
    fn hear(&mut self, m: Msg) {
        match m {
            Msg::Load(p, desks) => {
                let place = self.plan.heard(self.at as T);
                let room = self.plan.room != p.room || self.plan.players.is_empty();
                self.plan = p;
                if let Some(d) = desks {
                    self.desks = d;
                } else {
                    self.hush();
                }
                if room {
                    self.echo = Echo::new(self.rate, room_no(self.plan.room));
                }
                if self.playing {
                    let ahead = self.at < self.start as f64;
                    let at = if ahead {
                        self.at as T
                    } else {
                        self.plan.when(place)
                    };
                    self.jump(at);
                }
            }
            Msg::Play { from, again, count } => {
                self.hush();
                let from = self.plan.when(from);
                self.again = again
                    .map(|(a, b)| {
                        let s = self.plan.when(a);
                        (s, s + b - a)
                    })
                    .filter(|r| r.1 > r.0);
                self.start = from;
                self.jump(from);
                self.at -= count as f64;
                self.playing = self.plan.end > from;
            }
            Msg::Stop => {
                self.hush();
                self.playing = false;
            }
            Msg::Speed(x) => self.speed = x.clamp(0.1, 4.0),
            Msg::Click(x) => self.click = x,
            Msg::Room(k) => self.echo = Echo::new(self.rate, room_no(k)),
            Msg::Places(v) => {
                for (d, (p, level)) in self.desks.iter_mut().zip(v) {
                    d.place(p, level, self.rate);
                }
            }
            Msg::Live(i, m) => {
                if let Some(d) = self.desks.get_mut(i) {
                    d.send([m[0] & 0xF0, m[1], m[2]]);
                }
            }
            Msg::Tap(i, keys) => {
                let until = self.now + self.rate as i64 * 45 / 100;
                if let Some(d) = self.desks.get_mut(i) {
                    for (k, _) in std::mem::take(&mut d.taps) {
                        d.send([0x80, k, 0]);
                    }
                    for k in keys {
                        d.send([0x90, k, 88]);
                        d.taps.push((k, until));
                    }
                }
            }
        }
    }
    fn block(&mut self) {
        while let Ok(m) = self.inbox.try_recv() {
            self.hear(m);
        }
        if self.playing {
            let at = self.at as T;
            while let Some(&(_, _, i, m)) = self.plan.events.get(self.next).filter(|e| e.0 <= at) {
                if let Some(d) = self.desks.get_mut(i as usize) {
                    d.send(m);
                }
                self.next += 1;
            }
            let ahead = at < self.start;
            while let Some(&(_, strong)) = self.plan.beats.get(self.beat).filter(|b| b.0 <= at) {
                if self.click {
                    self.ping = (0.0, if strong { 1760.0 } else { 1175.0 }, 0.35);
                }
                self.beat += 1;
            }
            let step = self.plan.tempo(at.max(0)) * self.speed / 60.0 * Q as f64 * BLOCK as f64
                / self.rate as f64;
            // Count-in clicks fall on quarter notes before the start.
            if ahead {
                let q = |x: f64| ((x - self.start as f64) / Q as f64 + 1e-9).floor();
                if self.ping.2 < 0.001 && (q(self.at) != q(self.at - step)) {
                    self.ping = (0.0, 1175.0, 0.35);
                }
            }
            self.at += step;
            if let Some((a, b)) = self.again.filter(|r| self.at >= r.1 as f64) {
                self.hush();
                let over = self.at - b as f64;
                self.jump(a);
                self.at += over;
            } else if self.at >= self.plan.end as f64 {
                self.hush();
                self.playing = false;
            }
            let heard = self.plan.heard(self.at.max(self.start as f64) as T);
            self.status.at.store(heard, Ordering::Relaxed);
        }
        self.status.playing.store(self.playing, Ordering::Relaxed);
        self.out = [[0.0; BLOCK]; 2];
        let mut room = [0.0f32; BLOCK];
        let now = self.now;
        for d in &mut self.desks {
            let (done, still) = std::mem::take(&mut d.taps)
                .into_iter()
                .partition(|t| now >= t.1);
            d.taps = still;
            for (k, _) in done {
                d.send([0x80, k, 0]);
            }
            let [l, r] = &mut self.buf;
            d.synth.render(l, r);
            for i in 0..BLOCK {
                // Most samples are stereo; keep a little of that width around the player's place.
                let (mid, side) = ((l[i] + r[i]) * 0.5, (l[i] - r[i]) * 0.25);
                d.low.0 += (mid - d.low.0) * d.dull;
                d.low.1 += (side - d.low.1) * d.dull;
                self.out[0][i] += (d.low.0 + d.low.1) * d.left;
                self.out[1][i] += (d.low.0 - d.low.1) * d.right;
                room[i] += d.low.0 * d.send;
            }
        }
        let mut peak = 0.0f32;
        // More players share the same loudness, so that a solo and an orchestra both fill the speakers.
        let level = 14.0 / (self.desks.len().max(1) as f32).sqrt();
        for (i, x) in room.iter().enumerate() {
            let (a, b) = self.echo.run(*x);
            let (phase, hz, vol) = &mut self.ping;
            let ping = (*phase * std::f32::consts::TAU).sin() * *vol;
            *phase = (*phase + *hz / self.rate as f32).fract();
            *vol *= 1.0 - 60.0 / self.rate as f32;
            let (l, r) = (
                (self.out[0][i] + a) * level + ping,
                (self.out[1][i] + b) * level + ping,
            );
            // Turn down at once when it would be too loud, and back up slowly.
            let top = l.abs().max(r.abs());
            let want = if top * self.limit > 0.95 {
                0.95 / top
            } else {
                1.0
            };
            self.limit = if want < self.limit {
                want
            } else {
                self.limit + (1.0 - self.limit) * 0.00003
            };
            self.out[0][i] = l * self.limit;
            self.out[1][i] = r * self.limit;
            peak = peak.max(top * self.limit);
        }
        self.status.peak.store(peak.to_bits(), Ordering::Relaxed);
        self.now += BLOCK as i64;
        self.used = 0;
    }
    /// Fill `out` with `channels` interleaved; anything past two stays silent.
    pub fn fill(&mut self, out: &mut [f32], channels: usize) {
        for f in out.chunks_mut(channels.max(1)) {
            if self.used == BLOCK {
                self.block();
            }
            let (l, r) = (self.out[0][self.used], self.out[1][self.used]);
            self.used += 1;
            f.fill(0.0);
            if f.len() == 1 {
                f[0] = (l + r) * 0.5;
            } else {
                f[0] = l;
                f[1] = r;
            }
        }
    }
}
fn room_no(kind: u8) -> u8 {
    // 0 is "not chosen": the concert hall.
    if kind == 0 {
        1
    } else {
        kind - 1
    }
}
pub fn desks(font: &Arc<SoundFont>, rate: u32, plan: &Plan) -> Result<Vec<Desk>, String> {
    plan.players
        .iter()
        .map(|p| Desk::new(font, rate, p))
        .collect()
}
/// The whole score as a 16-bit stereo WAV file, exactly as it sounds in the app.
pub fn record(s: &Score, font: &Arc<SoundFont>, rate: u32) -> Result<Vec<u8>, String> {
    let plan = Arc::new(Plan::new(s));
    let (tx, rx) = mpsc::channel();
    let status = Arc::new(Status::default());
    let mut band = Band::new(rate, rx, status.clone());
    let d = desks(font, rate, &plan)?;
    let _ = tx.send(Msg::Load(plan, Some(d)));
    let _ = tx.send(Msg::Play {
        from: 0,
        again: None,
        count: 0,
    });
    let mut pcm: Vec<i16> = vec![];
    let mut b = [0.0f32; 2048];
    let mut push = |band: &mut Band| {
        band.fill(&mut b, 2);
        pcm.extend(b.iter().map(|x| (x.clamp(-1.0, 1.0) * 32767.0) as i16));
        pcm.len() < rate as usize * 2 * 3600 * 3
    };
    let mut more = true;
    while more {
        more = push(&mut band) && status.playing.load(Ordering::Relaxed);
    }
    // Let the last notes ring until the room is quiet.
    for _ in 0..(rate as usize * 7 / 1024) {
        push(&mut band);
        if f32::from_bits(status.peak.load(Ordering::Relaxed)) < 0.0004 {
            break;
        }
    }
    let bytes = pcm.len() as u32 * 2;
    let mut o = Vec::with_capacity(bytes as usize + 44);
    o.extend(b"RIFF");
    o.extend((36 + bytes).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(2u16.to_le_bytes());
    o.extend(rate.to_le_bytes());
    o.extend((rate * 4).to_le_bytes());
    o.extend(4u16.to_le_bytes());
    o.extend(16u16.to_le_bytes());
    o.extend(b"data");
    o.extend(bytes.to_le_bytes());
    for x in pcm {
        o.extend(x.to_le_bytes());
    }
    Ok(o)
}
