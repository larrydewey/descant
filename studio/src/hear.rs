//! Writes down a hummed or sung tune. Everything happens on this machine.
//!
//! One voice at a time: the pitch is followed with the YIN method (de Cheveigné and Kawahara, 2002),
//! cut into notes, moved to the singer's own tuning, then fitted to a beat.
use descant_engine::{model::*, notate};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sung {
    pub start: f64,
    pub end: f64,
    /// MIDI number, before tuning.
    pub pitch: f64,
}
const HOP: f64 = 0.01;

/// Period of the sound at `at`, as a pitch in fractional MIDI numbers.
fn pitch(x: &[f32], at: usize, rate: f64) -> Option<f64> {
    let (short, long) = ((rate / 1100.0) as usize, (rate / 70.0) as usize);
    let win = (rate * 0.032) as usize;
    let x = x.get(at..at + win + long + 1)?;
    let mut sum = 0.0f32;
    let mut d = vec![1.0f32; long + 1];
    for lag in 1..=long {
        let mut e = 0.0;
        for i in 0..win {
            let y = x[i] - x[i + lag];
            e += y * y;
        }
        sum += e;
        d[lag] = if sum > 0.0 { e * lag as f32 / sum } else { 1.0 };
    }
    let mut lag = (short..long).find(|&l| d[l] < 0.16 && d[l + 1] >= d[l])?;
    lag = lag.max(2);
    let (a, b, c) = (d[lag - 1] as f64, d[lag] as f64, d[lag + 1] as f64);
    let bend = a - 2.0 * b + c;
    let exact = lag as f64
        + if bend > 1e-9 {
            0.5 * (a - c) / bend
        } else {
            0.0
        };
    Some(69.0 + 12.0 * (rate / exact / 440.0).log2())
}
fn middle(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}
/// The notes in a recording, in seconds.
pub fn listen(samples: &[f32], rate: u32) -> Vec<Sung> {
    // A voice needs no more than about 12 kHz, and the work grows with the square of the rate.
    let by = (rate as usize / 11000).max(1);
    let x: Vec<f32> = samples
        .chunks(by)
        .map(|c| c.iter().sum::<f32>() / c.len() as f32)
        .collect();
    let rate = rate as f64 / by as f64;
    let step = (rate * HOP) as usize;
    let frames = x.len() / step.max(1);
    let loud: Vec<f32> = (0..frames)
        .map(|f| {
            let w = &x[f * step..((f + 3) * step).min(x.len())];
            (w.iter().map(|s| s * s).sum::<f32>() / w.len() as f32).sqrt()
        })
        .collect();
    let mut order = loud.clone();
    order.sort_by(f32::total_cmp);
    let Some(&top) = order.get(order.len() * 95 / 100) else {
        return vec![];
    };
    if top < 0.002 {
        return vec![];
    }
    let floor = (top * 0.1)
        .max(order[order.len() / 20] * 2.0)
        .min(top * 0.4);
    let raw: Vec<Option<f64>> = (0..frames)
        .map(|f| {
            (loud[f] > floor)
                .then(|| pitch(&x, f * step, rate))
                .flatten()
        })
        .collect();
    // One stray frame is not a note, nor a gap.
    let track: Vec<Option<f64>> = (0..frames)
        .map(|f| {
            let mut near: Vec<f64> = raw[f.saturating_sub(2)..(f + 3).min(frames)]
                .iter()
                .flatten()
                .copied()
                .collect();
            (near.len() >= 3).then(|| middle(&mut near))
        })
        .collect();
    let mut out: Vec<Sung> = vec![];
    let mut now: Option<(usize, Vec<f64>)> = None;
    let mut away = 0;
    let mut finish = |n: &mut Option<(usize, Vec<f64>)>, end: usize| {
        if let Some((s, mut p)) = n.take() {
            if end.saturating_sub(s) >= 7 && p.len() >= 5 {
                out.push(Sung {
                    start: s as f64 * HOP,
                    end: end as f64 * HOP,
                    pitch: middle(&mut p),
                });
            }
        }
    };
    for f in 0..frames {
        let Some(p) = track[f] else {
            finish(&mut now, f);
            away = 0;
            continue;
        };
        let Some((start, held)) = &mut now else {
            now = Some((f, vec![p]));
            away = 0;
            continue;
        };
        // A dip in loudness is the same note sung again.
        let before = loud[f.saturating_sub(8).max(*start)..=f]
            .iter()
            .fold(0.0f32, |a, b| a.max(*b));
        let after = loud[f..(f + 8).min(frames)]
            .iter()
            .fold(0.0f32, |a, b| a.max(*b));
        let dip = f - *start > 9 && loud[f] < before * 0.45 && loud[f] < after * 0.45;
        let mut recent = held[held.len().saturating_sub(25)..].to_vec();
        if (p - middle(&mut recent)).abs() > 0.65 {
            away += 1;
        } else {
            away = 0;
            held.push(p);
        }
        if dip || away >= 5 {
            finish(&mut now, f - away.min(f));
            now = Some((f - away.min(f), vec![p]));
            away = 0;
        }
    }
    finish(&mut now, frames);
    out
}
/// MIDI number to a note name that suits the key.
pub fn spell(midi: i32, key: i8) -> Pitch {
    let mut best: Option<(i32, Pitch)> = None;
    for step in 0..7u8 {
        for alter in -1..=1i8 {
            let left = midi - 12 - NAT[step as usize] - alter as i32;
            if left.rem_euclid(12) != 0 {
                continue;
            }
            let p = Pitch::new(step, alter, (left / 12) as i8);
            let own = notate::key_alter(key, step) == alter;
            // Notes of the key first, then naturals, then the kind of sign the key uses.
            let odd = if own {
                0
            } else if alter == 0 {
                1
            } else if (alter > 0) == (key >= 0) {
                2
            } else {
                3
            };
            if best.is_none_or(|b| odd < b.0) {
                best = Some((odd, p));
            }
        }
    }
    best.map_or(Pitch::new(0, 0, 4), |b| b.1)
}
/// Notes on the page: `beat` is a quarter note in seconds, adjusted to how fast it was really sung.
pub fn write(notes: &[Sung], key: i8, tempo: f64) -> (Voice, T) {
    let Some(first) = notes.first() else {
        return (Voice::default(), 0);
    };
    // How far everyone's pitch is from the piano's, going round so that -0.5 and 0.5 agree.
    let (s, c) = notes.iter().fold((0.0, 0.0), |a, n| {
        let (w, r) = (n.end - n.start, n.pitch.fract() * std::f64::consts::TAU);
        (a.0 + w * r.sin(), a.1 + w * r.cos())
    });
    let off = s.atan2(c) / std::f64::consts::TAU;
    // The speed, close to the one asked for, at which the notes fall best on eighths.
    let misfit = |beat: f64| {
        notes
            .iter()
            .map(|n| {
                let e = (n.start - first.start) / (beat / 2.0);
                (e - e.round()).abs()
            })
            .sum::<f64>()
            / notes.len() as f64
    };
    let given = 60.0 / tempo.clamp(20.0, 300.0);
    let beat = (-28..=28)
        .map(|i| (given * 2f64.powf(i as f64 / 60.0), i))
        .min_by(|a, b| {
            let f = |x: &(f64, i32)| misfit(x.0) + 0.003 * x.1.abs() as f64;
            f(a).total_cmp(&f(b))
        })
        .map_or(given, |x| x.0);
    let grid = Q / 2;
    let at = |s: f64| ((s - first.start) / beat * 2.0).round() as T * grid;
    let mut v = Voice::default();
    let mut end = 0;
    for (i, n) in notes.iter().enumerate() {
        let t = at(n.start).max(end);
        let mut stop = at(n.end).max(t + grid);
        if let Some(m) = notes.get(i + 1) {
            let next = at(m.start).max(t + grid);
            // Breaths and consonants are not rests.
            if stop > next || next - stop <= grid {
                stop = next;
            }
        } else if (stop - t) % Q != 0 {
            stop += grid;
        }
        let p = spell((n.pitch - off).round() as i32, key);
        v.events.insert(t, Event::new(stop - t, &[p]));
        end = stop;
    }
    (v, end)
}
/// Played keys as (moment, key, pressed), fitted to `grid`.
pub fn fit(keys: &[(T, u8, bool)], grid: T, key: i8) -> Voice {
    let snap = |t: T| (t + grid / 2).div_euclid(grid) * grid;
    let mut chords: std::collections::BTreeMap<T, Vec<(u8, T)>> = Default::default();
    for (i, &(t, k, down)) in keys.iter().enumerate() {
        if !down {
            continue;
        }
        let up = keys[i + 1..]
            .iter()
            .find(|x| x.1 == k)
            .map_or(t + grid, |x| x.0);
        let c = chords.entry(snap(t).max(0)).or_default();
        if !c.iter().any(|x| x.0 == k) {
            c.push((k, up));
        }
    }
    let starts: Vec<T> = chords.keys().copied().collect();
    let mut v = Voice::default();
    for (i, (&t, c)) in chords.iter().enumerate() {
        let up = c.iter().map(|x| x.1).max().unwrap();
        let mut end = snap(up).max(t + grid);
        if let Some(&n) = starts.get(i + 1) {
            if end > n || n - end <= grid {
                end = n;
            }
        }
        let ps: Vec<Pitch> = c.iter().map(|x| spell(x.0 as i32, key)).collect();
        v.events.insert(t, Event::new(end - t, &ps));
    }
    v
}
#[cfg(test)]
mod tests {
    use super::*;
    /// A voice-like tone: a few harmonics, vibrato, soft starts, sung a little flat.
    fn sing(notes: &[(f64, f64)], rate: u32) -> Vec<f32> {
        let mut v = vec![0.0; rate as usize / 4];
        let mut ph = 0.0f64;
        for &(midi, secs) in notes {
            let n = (secs * rate as f64) as usize;
            for i in 0..n {
                let t = i as f64 / rate as f64;
                let m = midi - 0.3 + 0.18 * (t * 34.0).sin();
                ph += 440.0 * 2f64.powf((m - 69.0) / 12.0) / rate as f64;
                let env = (t / 0.04).min(1.0) * ((secs - t) / 0.05).clamp(0.0, 1.0);
                let s = (1..6)
                    .map(|h| (ph * h as f64 * std::f64::consts::TAU).sin() / (h * h) as f64)
                    .sum::<f64>();
                let hiss = ((i * 7919 % 1000) as f64 / 1000.0 - 0.5) * 0.01;
                v.push((s * env * 0.25 + hiss) as f32);
            }
        }
        v.resize(v.len() + rate as usize / 4, 0.0);
        v
    }
    #[test]
    fn a_hummed_tune_is_written_down() {
        // E D C D E E E(long), at 104 when the score says 96, for a low and a high voice.
        for (by, rate) in [(0.0, 48000), (-12.0, 44100), (12.0, 48000)] {
            let q = 60.0 / 104.0;
            let tune = [
                (64., q),
                (62., q),
                (60., q),
                (62., q),
                (64., q),
                (64., q),
                (64., 2. * q),
            ];
            let tune: Vec<_> = tune.iter().map(|n| (n.0 + by, n.1)).collect();
            let (v, len) = write(&listen(&sing(&tune, rate), rate), 0, 96.0);
            let got: Vec<_> = v
                .events
                .values()
                .map(|e| (e.notes[0].pitch.midi(), e.dur))
                .collect();
            let want: Vec<_> = tune
                .iter()
                .enumerate()
                .map(|(i, n)| (n.0 as i32, if i == 6 { 2 * Q } else { Q }))
                .collect();
            assert_eq!(got, want);
            assert_eq!(len, 8 * Q);
        }
    }
    #[test]
    fn silence_is_not_a_tune() {
        assert!(listen(&vec![0.0; 48000], 48000).is_empty());
        assert!(listen(&[], 48000).is_empty());
    }
    #[test]
    fn played_keys_become_notes_and_chords() {
        let k = [
            (100, 60, true),
            (150, 64, true),
            (Q - 900, 60, false),
            (Q - 800, 64, false),
            (Q + 300, 65, true),
            (3 * Q - 200, 65, false),
        ];
        let v = fit(&k, Q / 2, 0);
        assert_eq!(v.events[&0].notes.len(), 2);
        assert_eq!((v.events[&0].dur, v.events[&Q].dur), (Q, 2 * Q));
    }
    #[test]
    fn names_suit_the_key() {
        assert_eq!(spell(66, 1).name(), "F#4");
        assert_eq!(spell(70, -2).name(), "Bb4");
        assert_eq!(spell(60, 0).name(), "C4");
        assert_eq!(spell(63, -3).name(), "Eb4");
        assert_eq!(spell(59, -6).name(), "Cb4");
    }
}
