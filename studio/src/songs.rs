//! The songs on this computer, and starting new ones.
use crate::New;
use descant_engine::{file, instruments, model::*};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Newest first. A song that cannot be opened is still listed, so that nobody thinks it is gone.
pub fn list(folder: Option<&Path>) -> Vec<Value> {
    let mut v: Vec<(u64, Value)> = folder
        .and_then(|f| std::fs::read_dir(f).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "descant"))
        .map(|e| {
            let path = e.path();
            let when = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            let name = path
                .file_stem()
                .map_or(String::new(), |x| x.to_string_lossy().into());
            let song = match file::open(&path) {
                Ok(s) => json!({
                    "path": path.to_string_lossy(), "when": when,
                    "title": if s.title.is_empty() { name } else { s.title.clone() },
                    "composer": s.composer,
                    "parts": s.parts.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
                    "bars": s.bars().len(),
                }),
                Err(e) => json!({
                    "path": path.to_string_lossy(), "when": when, "title": name,
                    "composer": "", "parts": [], "bars": 0, "broken": e.to_string(),
                }),
            };
            (when, song)
        })
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.into_iter().map(|x| x.1).collect()
}
/// Letters every file system accepts.
pub fn file_name(title: &str) -> String {
    let s: String = title
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .take(80)
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = s.trim_matches('.').trim().to_string();
    if s.is_empty() {
        "Untitled".into()
    } else {
        s
    }
}
pub fn free_name(folder: &Path, title: &str) -> PathBuf {
    let name = file_name(title);
    (1..)
        .map(|n| {
            folder.join(if n == 1 {
                format!("{name}.descant")
            } else {
                format!("{name} {n}.descant")
            })
        })
        .find(|p| !p.exists())
        .expect("some number is free")
}
/// Move a song to the "Deleted" folder beside the others, where it can be fetched back.
pub fn remove(folder: Option<&Path>, path: &Path) -> Result<(), String> {
    let folder = folder.ok_or("there is no song folder")?;
    if path.parent() != Some(folder) {
        return Err("only songs in the song folder can be deleted here".into());
    }
    let bin = folder.join("Deleted");
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let name = path
        .file_stem()
        .map_or(String::new(), |x| x.to_string_lossy().into());
    std::fs::rename(path, free_name(&bin, &name)).map_err(|e| e.to_string())
}
pub fn blank(n: &New) -> Result<Score, String> {
    let meter = Meter {
        num: if n.num == 0 { 4 } else { n.num },
        den: if n.den == 0 { 4 } else { n.den },
    };
    let names = if n.instruments.is_empty() {
        vec!["Piano".to_string()]
    } else {
        n.instruments.clone()
    };
    let mut parts: Vec<Part> = vec![];
    for (i, name) in names.iter().enumerate() {
        let mut p = instruments::make(i as u32 + 1, name)
            .ok_or_else(|| format!("there is no instrument called {name}"))?;
        let same = names[..i].iter().filter(|x| *x == name).count();
        if names.iter().filter(|x| *x == name).count() > 1 {
            p.name = format!("{} {}", p.name, same + 1);
            p.short = format!("{} {}", p.short, same + 1);
        }
        parts.push(p);
    }
    let bars = if n.bars == 0 { 8 } else { n.bars.min(2000) };
    let s = Score {
        title: n.title.clone(),
        composer: n.composer.clone(),
        parts,
        pickup: n.pickup.clamp(0, meter.bar() - 1),
        end: n.pickup.clamp(0, meter.bar() - 1) + meter.bar() * bars as T,
        meters: [(0, meter)].into(),
        keys: [(0, n.key.clamp(-7, 7))].into(),
        tempos: [(
            0,
            if n.tempo == 0 {
                96
            } else {
                n.tempo.clamp(10, 400)
            },
        )]
        .into(),
        ..Default::default()
    };
    file::validate(&s)?;
    Ok(s)
}
pub fn sample(name: &str) -> Option<Score> {
    crate::demo::all()
        .into_iter()
        .find(|x| x.0 == name)
        .map(|x| x.1)
}
