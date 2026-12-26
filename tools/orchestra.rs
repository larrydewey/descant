//! Turns the recordings listed in tools/orchestra.txt into instruments, and adds them to a sound file:
//!
//!     cargo run --release -p descant-studio --example orchestra -- RECORDINGS BASE.sf2 OUT.sf2
//!
//! Every recording is cut to start at once, tuned, brought to an even loudness, and, for notes that can be held,
//! given a seamless loop. See tools/get_sounds.py, which runs this.
use std::{
    collections::BTreeMap,
    f32::consts::PI,
    sync::atomic::{AtomicUsize, Ordering},
    sync::Mutex,
};

#[derive(Clone, Debug)]
struct Row {
    bank: u16,
    program: u16,
    name: String,
    kind: String,
    blob: String,
    key: i32,
    low: u8,
    high: u8,
    path: String,
    /// Measured by hand, for kettledrums, whose sound hardly repeats.
    pitch: Option<f32>,
}
/// A recording ready to use.
struct Take {
    pcm: Vec<i16>,
    rate: u32,
    /// Start and end of the part that repeats while a note is held.
    around: Option<(usize, usize)>,
    /// The key it really sounds, and how many cents above that.
    key: i32,
    cents: i32,
    note: String,
}

fn wav(b: &[u8]) -> Option<(Vec<f32>, u32)> {
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let (mut at, mut form) = (12, None);
    while at + 8 <= b.len() {
        let size = u32_at(at + 4) as usize;
        let body = at + 8;
        match &b[at..at + 4] {
            b"fmt " => {
                form = Some((
                    u16_at(body + 2) as usize,
                    u32_at(body + 4),
                    u16_at(body + 14) as usize / 8,
                ))
            }
            b"data" => {
                let (ch, rate, wide) = form?;
                let d = &b[body..(body + size).min(b.len())];
                let one = |s: &[u8]| match wide {
                    2 => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
                    _ => (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0,
                };
                let sides: Vec<Vec<f32>> = (0..ch)
                    .map(|c| {
                        d.chunks_exact(ch * wide)
                            .map(|f| one(&f[c * wide..]))
                            .collect()
                    })
                    .collect();
                return Some((mono(&sides), rate));
            }
            _ => {}
        }
        at = body + size + (size & 1);
    }
    None
}
/// Both channels together, unless they cancel each other out; then the louder one.
fn mono(sides: &[Vec<f32>]) -> Vec<f32> {
    let power = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>();
    let loudest = sides
        .iter()
        .max_by(|a, b| power(a).total_cmp(&power(b)))
        .unwrap();
    let mix: Vec<f32> = (0..loudest.len())
        .map(|i| sides.iter().map(|s| s[i]).sum::<f32>() / sides.len() as f32)
        .collect();
    if power(&mix) < 0.3 * power(loudest) {
        loudest.clone()
    } else {
        mix
    }
}
fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
}
/// Loudness every 10 ms.
fn shape(v: &[f32], rate: u32) -> Vec<f32> {
    v.chunks(rate as usize / 100).map(rms).collect()
}
/// Slowly rolls off what is below hearing: rumble, breath and bumps of the stand.
fn high_pass(v: &mut [f32], hz: f32, rate: u32) {
    for _ in 0..2 {
        let a = (-2.0 * PI * hz / rate as f32).exp();
        let (mut x0, mut y0) = (0.0, 0.0);
        for x in v.iter_mut() {
            let y = a * (y0 + *x - x0);
            (x0, y0) = (*x, y);
            *x = y;
        }
    }
}
/// Change the sampling rate with a windowed sinc.
fn resample(v: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return v.to_vec();
    }
    let step = from as f64 / to as f64;
    let cut = (1.0 / step).min(1.0) * 0.97;
    let half = (24.0 / cut).ceil() as isize;
    (0..(v.len() as f64 / step) as usize)
        .map(|i| {
            let at = i as f64 * step;
            let mid = at.floor() as isize;
            let mut sum = 0.0;
            for k in (mid - half).max(0)..(mid + half + 1).min(v.len() as isize) {
                let d = at - k as f64;
                let w = 0.5 + 0.5 * (std::f64::consts::PI * d / (half as f64 + 1.0)).cos();
                let x = std::f64::consts::PI * d * cut;
                let s = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                sum += v[k as usize] as f64 * s * w * cut;
            }
            sum as f32
        })
        .collect()
}
/// How far a piece of sound is from repeating itself after `lag` samples: 0 is a perfect repeat.
fn unlike(v: &[f32], n: usize, lag: usize) -> f32 {
    let (mut d, mut e) = (0.0f32, 1e-12f32);
    for i in 0..n {
        d += (v[i] - v[i + lag]).powi(2);
        e += v[i].powi(2) + v[i + lag].powi(2);
    }
    d / e
}
/// The pitch as a key with a fraction, looking within `reach` semitones of what is expected.
fn pitch(v: &[f32], rate: u32, near: f32, reach: f32) -> Option<(f32, f32)> {
    let lag_of = |key: f32| rate as f32 / (440.0 * 2f32.powf((key - 69.0) / 12.0));
    let (short, long) = (lag_of(near + reach).max(2.0), lag_of(near - reach));
    // Many periods for a sharp answer.
    let turns = (0.12 * rate as f32 / lag_of(near)).clamp(1.0, 40.0).floor();
    let n = (rate as usize / 10).max(long as usize * 2);
    if v.len() < n + (long * turns) as usize + 2 {
        return None;
    }
    // First roughly, over one period, then over many.
    let mut best = (f32::MAX, 0.0);
    for lag in short as usize..=long as usize + 1 {
        let d = unlike(v, n, lag);
        if d < best.0 {
            best = (d, lag as f32);
        }
    }
    let mut lag = best.1;
    let mut t = 2.0;
    while t <= turns {
        let mid = (lag * t).round() as isize;
        let span = (t * 0.6).ceil().max(2.0) as isize;
        let d = |l: isize| unlike(v, n, l.max(1) as usize);
        let k = (mid - span..=mid + span).min_by(|a, b| d(*a).total_cmp(&d(*b)))?;
        let (a, b, c) = (d(k - 1), d(k), d(k + 1));
        let bend = a - 2.0 * b + c;
        let off = if bend > 1e-9 {
            (0.5 * (a - c) / bend).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        lag = (k as f32 + off) / t;
        t *= 2.0;
    }
    let hz = rate as f32 / lag;
    Some((69.0 + 12.0 * (hz / 440.0).log2(), best.0))
}
/// Whether the sound repeats just as well in half the time, which means it is an octave higher than it seems.
fn octave_up(v: &[f32], rate: u32, key: f32) -> bool {
    let lag = rate as f32 / (440.0 * 2f32.powf((key - 69.0) / 12.0));
    let n = (rate as usize / 10).max(lag as usize * 2);
    let turns = 4;
    if v.len() < n + lag as usize * (turns + 1) {
        return false;
    }
    let d = |x: f32| {
        let m = (x * turns as f32).round() as usize;
        (m.saturating_sub(2)..=m + 2)
            .map(|l| unlike(v, n, l.max(1)))
            .fold(f32::MAX, f32::min)
    };
    // An odd number of half turns only fits the higher note.
    let m = (lag * (turns as f32 + 0.5)).round() as usize;
    let half = (m.saturating_sub(2)..=m + 2)
        .map(|l| unlike(v, n, l))
        .fold(f32::MAX, f32::min);
    half < 0.12 && half < 2.0 * d(lag) + 0.02
}
/// The same for high notes, whose turns are too short to count in samples: where the spectrum is strongest.
fn peak(v: &[f32], rate: u32, near: f32, reach: f32) -> Option<f32> {
    let n = v.len().min(rate as usize * 2 / 5);
    if n < rate as usize / 20 {
        return None;
    }
    let power = |key: f32| {
        let w = std::f64::consts::TAU * 440.0 * 2f64.powf((key as f64 - 69.0) / 12.0) / rate as f64;
        let (mut a, mut b, k) = (0.0, 0.0, 2.0 * w.cos());
        for (i, x) in v[..n].iter().enumerate() {
            let soft = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
            (b, a) = (a, *x as f64 * soft + k * a - b);
        }
        a * a + b * b - k * a * b
    };
    let best = |from: f32, to: f32, step: f32| {
        (0..=((to - from) / step) as usize)
            .map(|i| from + i as f32 * step)
            .map(|k| (power(k), k))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    };
    let about = best(near - reach, near + reach, 0.04)?;
    best(about - 0.05, about + 0.05, 0.005)
}
/// The usual pitch over a note, listening at several moments. Vibrato averages out.
fn tuning(v: &[f32], rate: u32, near: f32, reach: f32) -> Option<f32> {
    let step = rate as usize / 20;
    let mut all: Vec<f32> = (0..24)
        .filter_map(|i| pitch(v.get(i * step..)?, rate, near, reach))
        .filter(|x| x.1 < 0.25)
        .map(|x| x.0)
        .collect();
    all.sort_by(f32::total_cmp);
    (all.len() >= 3).then(|| all[all.len() / 2])
}

fn prepare(r: &Row, b: &[u8]) -> Take {
    let (mut v, rate) = wav(b).unwrap_or_else(|| panic!("{} is not a recording", r.path));
    let mut note = String::new();
    let drum = r.bank == 128;
    let hz = 440.0 * 2f32.powf((r.key as f32 - 69.0) / 12.0);
    high_pass(
        &mut v,
        if drum {
            20.0
        } else {
            (hz * 0.4).clamp(18.0, 120.0)
        },
        rate,
    );

    // Where it starts: just before it is first clearly louder than the silence of the hall.
    let env = shape(&v, rate);
    let top = env.iter().cloned().fold(0.0, f32::max);
    let roll = drum && (102..=104).contains(&r.key);
    let held = r.kind == "held" || roll;
    let quick = if held { 0.1 } else { 0.06 };
    let first = env.iter().position(|x| *x > top * quick).unwrap_or(0);
    let start = (first * rate as usize / 100).saturating_sub(rate as usize / 200);
    v.drain(..start.min(v.len()));
    // Then where it dies away.
    let env = shape(&v, rate);
    let quiet = match r.kind.as_str() {
        "held" => 0.02,
        _ => 0.0025,
    };
    let end = env
        .iter()
        .rposition(|x| *x > top * quiet)
        .unwrap_or(env.len());
    v.truncate(((end + 1) * rate as usize / 100).min(v.len()));

    // Low instruments have nothing up where the highest third of the band is.
    let to = match (drum, r.key) {
        (true, _) => 44100,
        (_, ..=47) => 32000,
        (_, 48..=59) => 36000,
        _ => 44100,
    };
    let mut v = resample(&v, rate, to);
    let rate = to;

    // The pitch it really has. The names are not all counted from the same octave.
    let (mut key, mut cents) = (r.key, 0);
    if let Some(p) = r.pitch {
        key = p.round() as i32;
        cents = ((p - key as f32) * 100.0).round() as i32;
    } else if !drum {
        let from = if held {
            rate as usize / 4
        } else {
            rate as usize / 40
        };
        let listen = &v[from.min(v.len())..];
        let found = if r.key >= 80 || r.kind == "pluck" && r.key >= 48 {
            peak(listen, rate, r.key as f32, 1.4)
        } else {
            tuning(listen, rate, r.key as f32, 1.4)
        };
        match found {
            Some(p) => {
                key = p.round() as i32;
                cents = ((p - key as f32) * 100.0).round() as i32;
                if key != r.key {
                    note = format!("sounds {:+.2} semitones from its name", p - r.key as f32);
                    if (p - r.key as f32).abs() < 0.75 {
                        cents = ((p - r.key as f32) * 100.0).round() as i32;
                        key = r.key;
                    }
                }
            }
            None => note = "pitch not clear".into(),
        }
        if octave_up(listen, rate, key as f32 + cents as f32 / 100.0) {
            note += " OCTAVE HIGHER?";
        }
    }

    let secs = |s: f32| (s * rate as f32) as usize;
    let mut around = None;
    if held {
        around = endless(
            &mut v,
            rate,
            r.program >= 40 && r.program <= 43 || r.program == 110 || roll,
        );
        if around.is_none() {
            note += " no loop";
        }
    } else {
        let most = match (r.kind.as_str(), r.key) {
            ("short", _) => secs(1.3),
            ("pluck", _) => secs(2.2),
            ("ring", _) => secs(4.0),
            ("hit", 49 | 51 | 52 | 57 | 59 | 105 | 106) => secs(5.0),
            _ => secs(2.5),
        };
        v.truncate(most);
        let n = v.len();
        let fade = (n / 3).min(secs(0.8));
        for i in 0..fade {
            let x = i as f32 / fade as f32;
            v[n - 1 - i] *= x * x * (3.0 - 2.0 * x);
        }
    }
    // Come in from nothing over a millisecond or two, so that there is no click.
    let n = (rate as usize / 500).min(v.len());
    for (i, x) in v[..n].iter_mut().enumerate() {
        *x *= i as f32 / n as f32;
    }
    // The same loudness for every note; how hard it is struck comes from the player.
    let loud = match around {
        Some((a, b)) => rms(&v[a..b]),
        None => {
            let env = shape(&v, rate);
            env.windows(8.min(env.len()))
                .map(|w| w.iter().sum::<f32>() / w.len() as f32)
                .fold(0.0, f32::max)
        }
    };
    let want = match r.kind.as_str() {
        // Quick repeated strokes sound louder than one long one.
        "held" if r.bank == 3 => 0.07,
        "held" => 0.11,
        "short" | "pluck" => 0.14,
        "ring" => 0.16,
        _ => 0.2,
    };
    let peak = v.iter().fold(0.0f32, |a, x| a.max(x.abs())).max(1e-6);
    let gain = (want / loud.max(1e-6)).min(0.98 / peak);
    if gain * loud < want * 0.4 {
        note += &format!(
            " quiet: {:.1} dB under",
            20.0 * (want / (gain * loud)).log10()
        );
    }
    let pcm = v
        .iter()
        .map(|x| (x * gain * 32767.0).round().clamp(-32767.0, 32767.0) as i16)
        .collect();
    Take {
        pcm,
        rate,
        around,
        key,
        cents,
        note,
    }
}
/// Give a held note a part that can repeat for ever: level it, find two moments that fit, and blend them.
fn endless(v: &mut Vec<f32>, rate: u32, many: bool) -> Option<(usize, usize)> {
    let secs = |s: f32| (s * rate as f32) as usize;
    let env = shape(v, rate);
    let top = env.iter().cloned().fold(0.0, f32::max);
    // The steady middle: after the attack and before the player lets go.
    let strong = env.iter().rposition(|x| *x > top * 0.35)? * rate as usize / 100;
    let begin = secs(0.45).min(strong / 3);
    let stop = strong.saturating_sub(secs(0.12)).min(v.len());
    let blend = secs(if many { 0.35 } else { 0.18 }).min((stop.saturating_sub(begin)) / 4);
    let longest = secs(if many { 2.6 } else { 2.0 });
    if stop < begin + blend * 2 + secs(0.2) {
        return None;
    }
    // Loudness wanders in a real note; in a loop that would be heard as a pulse.
    let slow = secs(0.07);
    let mut sums = vec![0.0f64; v.len() + 1];
    for (i, x) in v.iter().enumerate() {
        sums[i + 1] = sums[i] + (*x as f64).powi(2);
    }
    let level = |i: usize| {
        let (a, b) = (i.saturating_sub(slow), (i + slow).min(v.len()));
        (((sums[b] - sums[a]) / (b - a) as f64) as f32)
            .sqrt()
            .max(1e-6)
    };
    let steady = level(begin + blend);
    let gains: Vec<f32> = (0..stop)
        .map(|i| {
            let far = ((i as f32 - begin as f32) / blend as f32).clamp(0.0, 1.0);
            1.0 + far * ((steady / level(i)).clamp(0.25, 4.0) - 1.0)
        })
        .collect();
    v.truncate(stop);
    v.iter_mut().zip(gains).for_each(|(x, g)| *x *= g);

    // The end is near the furthest we want to go; the start is wherever the sound before it is most alike.
    let end = stop.min(begin + blend + longest);
    let first = begin + blend;
    let last = end
        .checked_sub(secs(0.35).max(blend))?
        .min(end - (end - first) / 3)
        .max(first + 1);
    let alike = |a: usize| -> f32 {
        // Compare every few samples of the stretch that will be blended.
        let (mut s, mut x, mut y) = (0.0f32, 1e-9f32, 1e-9f32);
        let mut i = 0;
        while i < blend {
            let (p, q) = (v[a - blend + i], v[end - blend + i]);
            s += p * q;
            x += p * p;
            y += q * q;
            i += 3;
        }
        s / (x * y).sqrt()
    };
    let mut best = (f32::MIN, first);
    let mut a = first;
    let step = (rate as usize / 11025).max(1);
    while a < last {
        let c = alike(a);
        if c > best.0 {
            best = (c, a);
        }
        a += step;
    }
    for a in best.1.saturating_sub(step).max(first)..=best.1 + step {
        let c = alike(a);
        if c > best.0 {
            best = (c, a);
        }
    }
    let (c, a) = best;
    // Alike sounds add up in step, unlike ones only in power; between those, in between.
    let c = c.clamp(0.0, 1.0);
    for i in 0..blend {
        let x = (i as f32 + 0.5) / blend as f32;
        let (p, q) = (1.0 - x, x);
        let k = 1.0 / (p * p + q * q + 2.0 * p * q * c).sqrt();
        v[end - blend + i] = (v[end - blend + i] * p + v[a - blend + i] * q) * k;
    }
    // Where two sounds partly cancel, the blend is weaker; bring it back to the loudness around it.
    let near = secs(0.03);
    let whole = rms(&v[a..end - blend]).max(1e-6);
    let was: Vec<f32> = v[end - blend - near..(end + near).min(v.len())].to_vec();
    for i in 0..blend {
        let now = rms(&was[i..(i + 2 * near).min(was.len())]).max(1e-6);
        let edge = (i.min(blend - i) as f32 / near as f32).min(1.0);
        v[end - blend + i] *= 1.0 + edge * ((whole / now).clamp(0.6, 2.5) - 1.0).max(0.0);
    }
    v.truncate(end);
    // A little past the end for the player's own smoothing.
    for i in 0..16 {
        v.push(v[a + i]);
    }
    Some((a, end))
}

// ---- the sound file: tables of fixed-size rows that point into each other by number ----
#[derive(Default)]
struct Font {
    info: Vec<u8>,
    smpl: Vec<u8>,
    t: BTreeMap<&'static str, Vec<Vec<u8>>>,
}
const TABLES: [(&str, usize); 9] = [
    ("phdr", 38),
    ("pbag", 4),
    ("pmod", 10),
    ("pgen", 4),
    ("inst", 22),
    ("ibag", 4),
    ("imod", 10),
    ("igen", 4),
    ("shdr", 46),
];
impl Font {
    fn read(b: &[u8]) -> Font {
        let mut f = Font::default();
        let list = |b: &[u8]| -> Vec<(String, Vec<u8>)> {
            let (mut at, mut v) = (0, vec![]);
            while at + 8 <= b.len() {
                let n = u32::from_le_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
                v.push((
                    String::from_utf8_lossy(&b[at..at + 4]).into(),
                    b[at + 8..at + 8 + n].to_vec(),
                ));
                at += 8 + n + (n & 1);
            }
            v
        };
        for (_, body) in list(&b[12..]) {
            match &body[..4] {
                b"INFO" => f.info = body[4..].to_vec(),
                b"sdta" => f.smpl = list(&body[4..]).remove(0).1,
                _ => {
                    for (name, data) in list(&body[4..]) {
                        let (k, n) = TABLES.iter().find(|t| t.0 == name).unwrap();
                        let mut rows: Vec<Vec<u8>> = data.chunks(*n).map(<[u8]>::to_vec).collect();
                        // The last row only marks the end; written again when saving.
                        rows.pop();
                        f.t.insert(k, rows);
                    }
                }
            }
        }
        f
    }
    fn len(&self, k: &str) -> u16 {
        u16::try_from(self.t[k].len()).expect("too many rows")
    }
    fn push(&mut self, k: &'static str, row: Vec<u8>) {
        self.t.get_mut(k).unwrap().push(row);
    }
    fn gen(&mut self, k: &'static str, op: u16, v: u16) {
        self.push(k, [op.to_le_bytes(), v.to_le_bytes()].concat());
    }
    fn write(mut self) -> Vec<u8> {
        let ends =
            |f: &Font, a: &str, b: &str| [f.len(a).to_le_bytes(), f.len(b).to_le_bytes()].concat();
        let mut h = named("EOP");
        h.extend([0; 4]);
        h.extend(self.len("pbag").to_le_bytes());
        h.extend([0; 12]);
        let mut i = named("EOI");
        i.extend(self.len("ibag").to_le_bytes());
        let mut s = named("EOS");
        s.extend([0; 26]);
        let (p, q) = (ends(&self, "pgen", "pmod"), ends(&self, "igen", "imod"));
        for (k, row) in [
            ("phdr", h),
            ("inst", i),
            ("shdr", s),
            ("pbag", p),
            ("ibag", q),
            ("pgen", vec![0; 4]),
            ("igen", vec![0; 4]),
            ("pmod", vec![0; 10]),
            ("imod", vec![0; 10]),
        ] {
            self.push(k, row);
        }
        let chunk = |name: &str, d: &[u8]| {
            let mut o = name.as_bytes().to_vec();
            o.extend((d.len() as u32).to_le_bytes());
            o.extend(d);
            if d.len() % 2 == 1 {
                o.push(0);
            }
            o
        };
        let mut pdta = b"pdta".to_vec();
        for (k, _) in TABLES {
            pdta.extend(chunk(k, &self.t[k].concat()));
        }
        let mut body = b"sfbk".to_vec();
        body.extend(chunk(
            "LIST",
            &[b"INFO".to_vec(), self.info.clone()].concat(),
        ));
        body.extend(chunk(
            "LIST",
            &[b"sdta".to_vec(), chunk("smpl", &self.smpl)].concat(),
        ));
        body.extend(chunk("LIST", &pdta));
        chunk("RIFF", &body)
    }
}
fn named(s: &str) -> Vec<u8> {
    let mut b: Vec<u8> = s.bytes().filter(u8::is_ascii).take(19).collect();
    b.resize(20, 0);
    b
}
/// Seconds as the sound file writes them.
fn cents(secs: f32) -> u16 {
    ((1200.0 * secs.log2()).round() as i16) as u16
}

/// The choir's notes are up to half a semitone flat, each by another amount. Both sides of one are tuned together.
fn tune_choir(f: &mut Font) {
    let mut sides: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
    for (i, h) in f.t["shdr"].iter().enumerate() {
        let name = String::from_utf8_lossy(&h[..20])
            .trim_end_matches('\0')
            .to_string();
        let Some(note) = name
            .strip_prefix("Ahh Choir ")
            .and_then(|n| n.split('(').next())
        else {
            continue;
        };
        let (step, oct) = note.split_at(note.len() - 1);
        let names = [
            "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
        ];
        // One is named a semitone below what it is used for, and sounds.
        let step = if note == "G#3" { "A" } else { step };
        if let Some((k, o)) = names
            .iter()
            .position(|n| *n == step)
            .zip(oct.parse::<i32>().ok())
        {
            sides.entry(k as i32 + 12 * o).or_default().push(i);
        }
    }
    for (key, both) in sides {
        let num = |h: &[u8], i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap()) as usize;
        let mut all = vec![];
        for &i in &both {
            let h = &f.t["shdr"][i];
            let (a, z, rate) = (num(h, 20), num(h, 24), num(h, 36) as u32);
            let v: Vec<f32> = f.smpl[a * 2..z * 2]
                .chunks(2)
                .map(|x| i16::from_le_bytes([x[0], x[1]]) as f32 / 32768.0)
                .collect();
            let from = (rate as usize * 3 / 10).min(v.len() / 2);
            // Many singers: the middle of several short looks.
            let n = rate as usize * 2 / 5;
            all.extend(
                v[from..]
                    .chunks(n / 2)
                    .filter(|c| c.len() == n / 2)
                    .filter_map(|c| peak(c, rate, key as f32, 0.7)),
            );
        }
        all.sort_by(f32::total_cmp);
        if let Some(p) = all.get(all.len() / 2) {
            let cents = ((p - key as f32) * 100.0).round() as i32;
            println!("choir at {key}: {cents:+} cents");
            for i in both {
                f.t.get_mut("shdr").unwrap()[i][41] = (-cents) as i8 as u8;
            }
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [dir, base, out] = &a[..] else {
        panic!("usage: orchestra RECORDINGS BASE.sf2 OUT.sf2")
    };
    let list = include_str!("orchestra.txt");
    let rows: Vec<Row> = list
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Row {
                bank: f[0].parse().unwrap(),
                program: f[1].parse().unwrap(),
                name: f[2].into(),
                kind: f[3].into(),
                blob: f[5].into(),
                key: f[6].parse().unwrap(),
                low: f[7].parse().unwrap(),
                high: f[8].parse().unwrap(),
                path: f[9].into(),
                pitch: f.get(10).map(|x| x.parse().unwrap()),
            }
        })
        .collect();
    // One recording can serve in two places; prepare it once for each way it is used.
    let mut jobs: BTreeMap<(String, String, i32), &Row> = BTreeMap::new();
    for r in &rows {
        jobs.entry((r.blob.clone(), r.kind.clone(), r.key))
            .or_insert(r);
    }
    let jobs: Vec<_> = jobs.into_iter().collect();
    let next = AtomicUsize::new(0);
    let done = Mutex::new(BTreeMap::new());
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .div_ceil(2);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some((k, r)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let b = std::fs::read(format!("{dir}/{}.wav", r.blob))
                        .expect("run tools/get_orchestra.py first");
                    let t = prepare(r, &b);
                    done.lock().unwrap().insert(k.clone(), t);
                }
            });
        }
    });
    let done = done.into_inner().unwrap();
    let mut f = Font::read(&std::fs::read(base).unwrap());
    tune_choir(&mut f);
    let ours: std::collections::BTreeSet<(u16, u16)> =
        rows.iter().map(|r| (r.bank, r.program)).collect();
    f.t.get_mut("phdr").unwrap().retain(|h| {
        let n = |i: usize| u16::from_le_bytes([h[i], h[i + 1]]);
        !ours.contains(&(n(22), n(20)))
    });
    let mut samples: BTreeMap<(String, String, i32), u16> = BTreeMap::new();
    for (k, t) in &done {
        if !t.note.is_empty() {
            let r = rows.iter().find(|r| r.blob == k.0).unwrap();
            println!("{} {} at {}: {}", r.name, r.path, r.key, t.note.trim());
        }
        let at = (f.smpl.len() / 2) as u32;
        f.smpl.extend(t.pcm.iter().flat_map(|x| x.to_le_bytes()));
        let end = (f.smpl.len() / 2) as u32;
        f.smpl.extend([0; 92]);
        let (la, lb) = t
            .around
            .map_or((at, end), |(a, b)| (at + a as u32, at + b as u32));
        let mut h = named(&format!("{}{}", k.0.get(..12).unwrap(), k.2));
        for x in [at, end, la, lb, t.rate] {
            h.extend(x.to_le_bytes());
        }
        h.push(t.key.clamp(0, 127) as u8);
        // A recording that is sharp has to be played lower.
        h.push((-t.cents.clamp(-99, 99)) as i8 as u8);
        h.extend(0u16.to_le_bytes());
        h.extend(1u16.to_le_bytes());
        samples.insert(k.clone(), f.len("shdr"));
        f.push("shdr", h);
    }
    for (bank, program) in ours {
        let mine: Vec<&Row> = rows
            .iter()
            .filter(|r| (r.bank, r.program) == (bank, program))
            .collect();
        let name = &mine[0].name;
        let mut h = named(name);
        for x in [program, bank, f.len("pbag")] {
            h.extend(x.to_le_bytes());
        }
        h.extend([0; 12]);
        f.push("phdr", h);
        let bag = [f.len("pgen").to_le_bytes(), f.len("pmod").to_le_bytes()].concat();
        f.push("pbag", bag);
        let inst = f.len("inst");
        f.gen("pgen", 41, inst);
        let mut h = named(name);
        h.extend(f.len("ibag").to_le_bytes());
        f.push("inst", h);
        // Every loudness has its own set of keys, each reaching half way to the next.
        let mut layers: BTreeMap<(u8, u8), Vec<&Row>> = BTreeMap::new();
        for r in &mine {
            layers.entry((r.low, r.high)).or_default().push(r);
        }
        for ((low, high), mut set) in layers {
            set.sort_by_key(|r| r.key);
            set.dedup_by_key(|r| r.key);
            let take = |r: &Row| &done[&(r.blob.clone(), r.kind.clone(), r.key)];
            for i in 0..set.len() {
                let r = set[i];
                let t = take(r);
                let (from, to) = if bank == 128 {
                    (r.key, r.key)
                } else {
                    (
                        if i == 0 {
                            0
                        } else {
                            (set[i - 1].key + r.key) / 2 + 1
                        },
                        if i + 1 == set.len() {
                            127
                        } else {
                            (r.key + set[i + 1].key) / 2
                        },
                    )
                };
                let bag = [f.len("igen").to_le_bytes(), f.len("imod").to_le_bytes()].concat();
                f.push("ibag", bag);
                f.gen("igen", 43, from as u16 | (to as u16) << 8);
                f.gen("igen", 44, low as u16 | (high as u16) << 8);
                let release = match r.kind.as_str() {
                    "held" if program == 47 => 0.6,
                    "held" if matches!(program, 40..=43 | 110) => 0.35,
                    "held" => 0.22,
                    "short" => 0.4,
                    "pluck" => 0.9,
                    "ring" => match program {
                        46 => 1.6,
                        47 => 1.2,
                        11 => 0.8,
                        _ => 3.0,
                    },
                    _ if t.around.is_some() => 0.3,
                    _ => 6.0,
                };
                f.gen("igen", 38, cents(release));
                f.gen("igen", 54, t.around.is_some() as u16);
                if bank == 128 {
                    // One recording, one key, at its own speed.
                    f.gen("igen", 58, r.key as u16);
                    if r.key == 42 || r.key == 44 || r.key == 46 {
                        f.gen("igen", 57, 1);
                    }
                }
                let s = samples[&(r.blob.clone(), r.kind.clone(), r.key)];
                f.gen("igen", 53, s);
            }
        }
    }
    let n = (f.t["phdr"].len(), f.t["shdr"].len());
    let b = f.write();
    println!(
        "{} instruments, {} recordings, {:.0} MB",
        n.0,
        n.1,
        b.len() as f64 / 1e6
    );
    std::fs::write(out, b).unwrap();
}
