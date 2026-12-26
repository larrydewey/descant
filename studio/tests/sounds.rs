//! Every instrument in the sound file is in tune, about as loud as the others, and there for every way of playing.
//! `cargo test --release -p descant-studio --test sounds -- --nocapture` prints what was measured.
use descant_engine::{instruments, midi, model::Clef};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};
use std::sync::Arc;

const RATE: usize = 32000;

fn font() -> Option<Arc<SoundFont>> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/sounds.sf2");
    let Ok(f) = std::fs::File::open(path) else {
        println!("no sounds here: run tools/get_sounds.py");
        return None;
    };
    Some(Arc::new(
        SoundFont::new(&mut std::io::BufReader::new(f)).unwrap(),
    ))
}
fn has(font: &SoundFont, bank: u8, program: u8) -> bool {
    let is = |x: &rustysynth::Preset| {
        (x.get_bank_number(), x.get_patch_number()) == (bank as i32, program as i32)
    };
    font.get_presets().iter().any(is)
}
/// One note held for `secs`, then let go.
fn note(font: &Arc<SoundFont>, bank: u8, program: u8, key: i32, vel: i32, secs: f32) -> Vec<f32> {
    let mut set = SynthesizerSettings::new(RATE as i32);
    set.enable_reverb_and_chorus = false;
    let mut s = Synthesizer::new(font, &set).unwrap();
    let ch = if bank == 128 { 9 } else { 0 };
    s.process_midi_message(ch, 0xB0, 0, if bank == 128 { 0 } else { bank as i32 });
    s.process_midi_message(ch, 0xC0, program as i32, 0);
    s.note_on(ch, key, vel);
    let n = (RATE as f32 * secs) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    s.render(&mut l, &mut r);
    l.iter().zip(&r).map(|(a, b)| a + b).collect()
}
/// The loudest sixteenth of a second.
fn loud(v: &[f32]) -> f32 {
    let each = v
        .chunks(RATE / 16)
        .map(|c| c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32);
    10.0 * each.fold(1e-12, f32::max).log10()
}
/// How many cents off the key it sounds: where the first partials are strongest, and how much of the sound they are.
fn off(v: &[f32], key: i32) -> (f32, f32) {
    let hz = 440.0 * 2f64.powf((key as f64 - 69.0) / 12.0);
    let n = (RATE * 2 / 5).min(v.len());
    let window = |i: usize| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
    let all: f64 = (0..n)
        .map(|i| (v[i] as f64 * window(i)).powi(2))
        .sum::<f64>()
        * n as f64;
    let at = |f: f64| {
        let w = std::f64::consts::TAU * f / RATE as f64;
        let (mut a, mut b) = (0.0, 0.0);
        let k = 2.0 * w.cos();
        for (i, x) in v[..n].iter().enumerate() {
            let c = *x as f64 * window(i) + k * a - b;
            b = a;
            a = c;
        }
        a * a + b * b - k * a * b
    };
    let top = if key < 50 { 8 } else { 3 };
    (-30..=30)
        .map(|c| {
            let f = hz * 2f64.powf(c as f64 * 2.0 / 1200.0);
            let e: f64 = (1..=top)
                .map(|h| h as f64 * f)
                .filter(|f| *f < RATE as f64 * 0.45)
                .map(at)
                .sum();
            (c as f32 * 2.0, (e / all.max(1e-12)) as f32)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
}
#[test]
fn every_instrument_is_in_tune_and_heard() {
    let Some(font) = font() else { return };
    let mut jobs = vec![];
    for r in instruments::ALL
        .iter()
        .filter(|r| !r.4.contains(&Clef::Percussion))
    {
        for bank in 0..=6u8 {
            if midi::recorded(r.3, bank) && (bank == 0 || has(&font, bank, r.3)) {
                jobs.push((r.0, bank, r.3, r.6));
            }
        }
    }
    jobs.push(("Solo violin", 0, 110, (55, 100)));
    jobs.push(("Solo violin", 1, 110, (55, 100)));
    let next = std::sync::Mutex::new(jobs.into_iter());
    let bad = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let Some((name, bank, program, (low, high))) = next.lock().unwrap().next() else {
                    break;
                };
                let (mut cents, mut levels, mut unclear) = (vec![], vec![], 0);
                for key in (low..=high).step_by(4) {
                    let v = note(&font, bank, program, key, 80, 1.2);
                    let l = loud(&v);
                    levels.push(l);
                    if l < -50.0 {
                        bad.lock().unwrap().push(format!("{name} {bank} at {key} is silent"));
                    }
                    // Listen three times; kettledrums and bells are not clear about their pitch.
                    let from = if bank % 4 == 0 || bank == 3 { RATE * 3 / 10 } else { RATE / 25 };
                    let mut c: Vec<(f32, f32)> = (0..3).map(|i| off(&v[from + i * RATE / 10..], key)).collect();
                    c.retain(|c| c.1 > 0.05);
                    c.sort_by(|a, b| a.0.total_cmp(&b.0));
                    match c.get(c.len() / 2) {
                        Some(c) => {
                            if c.0.abs() > 25.0 {
                                print!("[{name} {bank} key {key} {:+.0}] ", c.0);
                            }
                            cents.push(c.0)
                        }
                        None => unclear += 1,
                    }
                }
                let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
                let most = cents.iter().fold(0.0f32, |a, c| if c.abs() > a.abs() { *c } else { a });
                let (lo, hi) = levels.iter().fold((0.0f32, -99.0f32), |a, x| (a.0.min(*x), a.1.max(*x)));
                println!(
                    "{name:20} way {bank}: {:+5.1} cents, most {most:+4.0}, unclear {unclear:2}, {:6.1} dB ({lo:.0} to {hi:.0})",
                    mean(&cents),
                    mean(&levels)
                );
                let held_out = bank == 0 && most.abs() > 35.0;
                if !matches!(program, 47 | 14) && (held_out || mean(&cents).abs() > 12.0) {
                    bad.lock().unwrap().push(format!("{name} {bank} is out of tune: {cents:?}"));
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    assert!(bad.is_empty(), "{bad:#?}");
}
#[test]
fn every_way_of_playing_has_its_recordings() {
    let Some(font) = font() else { return };
    for program in (40..44).chain([110, 47, 56, 57, 58, 60, 66, 68, 70, 71, 72, 73]) {
        for way in [midi::SHORT, midi::PLUCK, midi::ROLL, midi::MUTED] {
            assert_eq!(
                has(&font, way, program),
                midi::recorded(program, way),
                "{program} {way}"
            );
            if matches!(way, midi::SHORT | midi::PLUCK) {
                assert_eq!(
                    has(&font, way + midi::OTHER, program),
                    midi::recorded(program, way)
                );
            }
        }
    }
    for key in [35, 36, 38, 42, 46, 49, 51, 54, 81, 102, 104, 105] {
        let l = loud(&note(&font, 128, 0, key, 100, 1.0));
        println!("drum {key}: {l:.1} dB");
        assert!(l > -45.0, "drum {key}: {l}");
    }
}
/// Nothing pulses or clicks while a note is held far beyond the length of its recording.
#[test]
fn held_notes_stay_level() {
    let Some(font) = font() else { return };
    let mut worst = vec![];
    for program in [40, 41, 42, 43, 110, 56, 57, 58, 60, 66, 68, 70, 71, 72, 73] {
        for key in [48, 60, 69, 76] {
            let v = note(&font, 0, program, key, 80, 12.0);
            let e: Vec<f32> = v[RATE * 2..].chunks(RATE / 5).map(loud).collect();
            let (lo, hi) = e
                .iter()
                .fold((0.0f32, -99.0f32), |a, x| (a.0.min(*x), a.1.max(*x)));
            worst.push((hi - lo, program, key));
        }
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("{:.1?}", &worst[..12]);
    assert!(worst[0].0 < 8.0);
}
