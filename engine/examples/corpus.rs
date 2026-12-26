//! Runs a folder of MusicXML files through import, layout, MIDI and a round trip, and reports
//! every crash, refusal and loss: `cargo run --release --example corpus -- FOLDER [--verbose]`.
#[path = "../tests/support/mod.rs"]
mod support;
use std::{
    collections::BTreeMap,
    panic::catch_unwind,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    time::Instant,
};

use support::{try_file, Outcome};

fn walk(d: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p
            .extension()
            .is_some_and(|x| x == "musicxml" || x == "xml" || x == "mxl")
        {
            out.push(p);
        }
    }
}
fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let Some(dir) = a.first() else {
        eprintln!("usage: corpus FOLDER [--verbose]");
        return ExitCode::FAILURE;
    };
    let verbose = a.iter().any(|x| x == "--verbose");
    let mut files = vec![];
    walk(Path::new(dir), &mut files);
    files.sort();
    std::panic::set_hook(Box::new(|_| {}));
    let next = AtomicUsize::new(0);
    let all = Mutex::new(vec![]);
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .div_ceil(2);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                while let Some(f) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let t = Instant::now();
                    let b = std::fs::read(f).unwrap_or_default();
                    let o = catch_unwind(|| try_file(&b)).unwrap_or_else(|e| {
                        let m = e
                            .downcast_ref::<String>()
                            .cloned()
                            .or(e.downcast_ref::<&str>().map(|x| x.to_string()));
                        Outcome::Broken(format!("crash: {}", m.unwrap_or_default()))
                    });
                    all.lock().unwrap().push((f, o, t.elapsed()));
                }
            });
        }
    });
    let mut all = all.into_inner().unwrap();
    all.sort_by_key(|x| x.0);
    let (mut fine, mut clean, mut refused, mut broken) = (0, 0, 0, 0);
    let mut touching: BTreeMap<String, u32> = BTreeMap::new();
    let mut lost: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for (f, o, _) in &all {
        let f = f.strip_prefix(dir).unwrap_or(f).display();
        match o {
            Outcome::Fine(r, hits) => {
                for h in hits {
                    *touching.entry(h.clone()).or_default() += 1;
                }
                if verbose && !hits.is_empty() {
                    println!("touching {f}: {}", hits.len());
                }
                fine += 1;
                clean += r.is_empty() as u32;
                for (k, n) in r {
                    let e = lost.entry(k.clone()).or_default();
                    e.0 += 1;
                    e.1 += n;
                }
                if verbose && !r.is_empty() {
                    println!("lossy    {f}: {r:?}");
                }
            }
            Outcome::Refused(e) => {
                refused += 1;
                println!("refused  {f}: {e}");
            }
            Outcome::Broken(e) => {
                broken += 1;
                println!("BROKEN   {f}: {e}");
            }
        }
    }
    let mut lost: Vec<_> = lost.into_iter().collect();
    lost.sort_by_key(|x| std::cmp::Reverse(x.1));
    for (k, (files, n)) in lost {
        println!("not kept {k}: {n} in {files} files");
    }
    for (k, n) in &touching {
        println!("touching {k}: {n}");
    }
    if let Some((f, _, d)) = all.iter().max_by_key(|x| x.2) {
        println!("slowest  {} in {:.2} s", f.display(), d.as_secs_f64());
    }
    println!(
        "{} files: {fine} fine ({clean} with nothing lost), {refused} refused, {broken} broken",
        all.len()
    );
    if broken > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
