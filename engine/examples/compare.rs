//! Opens each MuseScore file in a folder and the MusicXML beside it, and reports where the two differ:
//! `cargo run --release --example compare -- FOLDER [--verbose]`.
use descant_engine::{engrave, midi, model::*, mscx, musicxml};
use std::{collections::BTreeMap, path::PathBuf, sync::Mutex};

type Facts = BTreeMap<&'static str, Vec<String>>;
fn facts(s: &Score) -> Facts {
    let mut f = Facts::new();
    let mut add = |k, v: String| f.entry(k).or_default().push(v);
    add(
        "bars",
        format!(
            "{:?}",
            s.bars()
                .iter()
                .map(|b| (b.start, b.end))
                .collect::<Vec<_>>()
        ),
    );
    add("meters", format!("{:?}", s.meters));
    add("keys", format!("{:?}", s.keys));
    add("barlines", format!("{:?}", s.barlines));
    add("endings", format!("{:?}", s.endings));
    add("jumps", format!("{:?}", s.signs));
    add("heard", format!("{:?}", midi::play_order(s)));
    for (t, r) in &s.rehearsal {
        add("rehearsal", format!("{t} {r}"));
    }
    for (i, p) in s.parts.iter().enumerate() {
        add(
            "parts",
            format!("{} {} {:?} {:?}", p.name, p.short, p.clefs, p.transpose),
        );
        add("clefs", format!("{i} {:?}", p.clef_changes));
        for (t, m) in p
            .marks
            .iter()
            .flat_map(|(t, m)| m.iter().map(move |m| (t, m)))
        {
            let k = match m {
                Mark::Dynamic(_) => "dynamics",
                Mark::Text(_) => "words",
                Mark::Hairpin { .. } => "hairpins",
                Mark::Pedal { .. } => "pedal",
                Mark::Octave { .. } => "octaves",
            };
            add(k, format!("{i} at {t} {m:?}"));
        }
        for (l, v) in &p.voices {
            for (t, u) in &v.tuplets {
                add("tuplets", format!("{i} {} at {t} {u:?}", l.0));
            }
            for (t, e) in &v.events {
                for n in &e.notes {
                    add(
                        "notes",
                        format!("{i} {} at {t} for {} {}", l.0, e.dur, n.pitch.name()),
                    );
                    if n.tie {
                        add("ties", format!("{i} at {t} {}", n.pitch.name()));
                    }
                }
                for a in &e.arts {
                    add("signs", format!("{i} at {t} {a:?}"));
                }
                for g in &e.grace {
                    add("small notes", format!("{i} at {t} {g:?}"));
                }
                for x in &e.lyrics {
                    add("lyrics", format!("{i} at {t} {x:?}"));
                }
                if e.slur_start + e.slur_stop > 0 {
                    add(
                        "slurs",
                        format!("{i} at {t} {} {}", e.slur_start, e.slur_stop),
                    );
                }
                if e.tremolo + e.pair > 0 {
                    add("tremolos", format!("{i} at {t} {} {}", e.tremolo, e.pair));
                }
            }
        }
    }
    for v in f.values_mut() {
        v.sort();
        v.dedup();
    }
    f
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let dir = a.first().expect("usage: compare FOLDER [--verbose]");
    let verbose = a.iter().any(|x| x == "--verbose");
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "mscz" || x == "mscx"))
        .collect();
    files.sort();
    let next = Mutex::new(files.into_iter());
    let out = Mutex::new((
        BTreeMap::<&str, (u32, u32, u32, u32)>::new(),
        BTreeMap::<String, u32>::new(),
    ));
    std::thread::scope(|sc| {
        for _ in 0..6 {
            sc.spawn(|| loop {
                let Some(f) = next.lock().unwrap().next() else {
                    break;
                };
                let name = f.file_name().unwrap().to_string_lossy().to_string();
                let (s, r) = match mscx::import(&std::fs::read(&f).unwrap()) {
                    Ok(x) => x,
                    Err(e) => {
                        println!("REFUSED {name}: {e}");
                        continue;
                    }
                };
                engrave::layout(&s, &Default::default());
                let mut out = out.lock().unwrap();
                for (k, n) in r.skipped {
                    *out.1.entry(k).or_default() += n;
                }
                let Ok(x) = std::fs::read(f.with_extension("mxl")) else {
                    println!("read {name}");
                    continue;
                };
                let (a, b) = (facts(&s), facts(&musicxml::import(&x).unwrap().0));
                let keys: std::collections::BTreeSet<_> =
                    a.keys().chain(b.keys()).copied().collect();
                for k in keys {
                    let none = vec![];
                    let (x, y) = (a.get(k).unwrap_or(&none), b.get(k).unwrap_or(&none));
                    let extra: Vec<_> = x.iter().filter(|v| y.binary_search(v).is_err()).collect();
                    let lost: Vec<_> = y.iter().filter(|v| x.binary_search(v).is_err()).collect();
                    let c = out.0.entry(k).or_default();
                    c.0 += x.len() as u32;
                    c.1 += extra.len() as u32;
                    c.2 += lost.len() as u32;
                    if !extra.is_empty() || !lost.is_empty() {
                        c.3 += 1;
                        if verbose {
                            let cut = |v: &[&String]| {
                                v.iter()
                                    .take(2)
                                    .map(|x| x.chars().take(160).collect::<String>())
                                    .collect::<Vec<_>>()
                            };
                            println!(
                                "{k} {name}: only here {:?}, only in MusicXML {:?}",
                                cut(&extra),
                                cut(&lost)
                            );
                        }
                    }
                }
            });
        }
    });
    let out = out.into_inner().unwrap();
    println!(
        "{:14}{:>8}{:>12}{:>12}{:>8}",
        "", "all", "only here", "only there", "files"
    );
    for (k, c) in out.0 {
        println!("{k:14}{:>8}{:>12}{:>12}{:>8}", c.0, c.1, c.2, c.3);
    }
    println!("not carried over: {:?}", out.1);
}
