//! Files made by other programs, and damaged versions of them.
#[allow(dead_code)]
mod support;
use descant_engine::musicxml;
use std::path::PathBuf;
use support::{try_file, Outcome};

fn suite() -> Vec<(PathBuf, Vec<u8>)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/musicxml");
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "musicxml" || x == "mxl"))
        .map(|p| (p.clone(), std::fs::read(p).unwrap()))
        .collect();
    v.sort();
    assert!(v.len() > 180, "the test files are missing");
    v
}
#[test]
fn every_file_survives_a_round_trip() {
    let mut bad = vec![];
    for (p, b) in suite() {
        match try_file(&b) {
            Outcome::Fine(_, hits) if hits.is_empty() => {}
            Outcome::Fine(_, hits) => bad.push(format!("{}: {hits:?}", p.display())),
            Outcome::Refused(e) | Outcome::Broken(e) => bad.push(format!("{}: {e}", p.display())),
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
/// Whatever is wrong with a file, it is opened or refused, never crashed on.
#[test]
fn damaged_files_never_crash() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut dice = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    let numbers = [
        "0",
        "-1",
        "7",
        "255",
        "256",
        "99999",
        "9223372036854775807",
        "-9e99",
        "NaN",
        "",
    ];
    // More rounds: FUZZ_ROUNDS=50 cargo test --release --test real_files
    let rounds = std::env::var("FUZZ_ROUNDS").map_or(6, |x| x.parse().unwrap());
    for (p, b) in suite() {
        let Ok(text) = String::from_utf8(b) else {
            continue;
        };
        for round in 0..rounds {
            // Swap a few values between tags for awkward ones, which keeps the XML itself readable.
            let mut parts: Vec<String> = text.split('>').map(String::from).collect();
            for _ in 0..=dice(4) {
                let spots: Vec<usize> = (0..parts.len())
                    .filter(|&i| parts[i].starts_with(|c: char| c.is_ascii_digit() || c == '-'))
                    .collect();
                if spots.is_empty() {
                    break;
                }
                let i = spots[dice(spots.len())];
                let rest = parts[i].find('<').unwrap_or(parts[i].len());
                parts[i] = format!("{}{}", numbers[dice(numbers.len())], &parts[i][rest..]);
            }
            let x = parts.join(">");
            let began = std::time::Instant::now();
            let r = std::panic::catch_unwind(|| {
                if let Ok((s, _)) = musicxml::import(x.as_bytes()) {
                    // Only scores of a sane size are worth drawing here.
                    if s.bars().len() < 2000 {
                        try_file(x.as_bytes());
                    }
                }
            });
            let slow = began.elapsed().as_secs() >= 5;
            if r.is_err() || slow {
                let f = std::env::temp_dir().join("descant-crash.musicxml");
                std::fs::write(&f, &x).unwrap();
                panic!(
                    "{} round {round}, slow: {slow}, saved as {}",
                    p.display(),
                    f.display()
                );
            }
        }
    }
}
