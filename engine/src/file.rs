//! The `.descant` file: a zip with readable JSON inside. Saving never leaves a half-written file.
use crate::model::{Mark, Score};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};

/// 3 added the room.
/// 2 added grace notes, cues, clef changes, endings, pedal, octave lines and more ornaments.
const VERSION: u32 = 3;
const LIMIT: u64 = 512 << 20;
#[derive(serde::Serialize, serde::Deserialize)]
struct Doc {
    format: String,
    version: u32,
    score: Score,
}
fn bad(m: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_string())
}

pub fn to_bytes(s: &Score) -> io::Result<Vec<u8>> {
    let mut z = zip::ZipWriter::new(io::Cursor::new(vec![]));
    z.start_file("score.json", zip::write::SimpleFileOptions::default())
        .map_err(bad)?;
    serde_json::to_writer(
        &mut z,
        &Doc {
            format: "descant".into(),
            version: VERSION,
            score: s.clone(),
        },
    )?;
    Ok(z.finish().map_err(bad)?.into_inner())
}
pub fn from_bytes(b: &[u8]) -> io::Result<Score> {
    let mut z =
        zip::ZipArchive::new(io::Cursor::new(b)).map_err(|_| bad("this is not a Descant file"))?;
    let f = z
        .by_name("score.json")
        .map_err(|_| bad("this is not a Descant file"))?;
    let mut text = String::new();
    f.take(LIMIT).read_to_string(&mut text)?;
    #[derive(serde::Deserialize)]
    struct Head {
        version: u32,
    }
    let h: Head = serde_json::from_str(&text).map_err(|_| bad("this file is damaged"))?;
    if h.version > VERSION {
        return Err(bad(
            "this file was made by a newer Descant; update to open it",
        ));
    }
    let d: Doc =
        serde_json::from_str(&text).map_err(|e| bad(format!("this file is damaged: {e}")))?;
    validate(&d.score).map_err(bad)?;
    Ok(d.score)
}
/// Reject values that would make later code loop or overflow.
pub fn validate(s: &Score) -> Result<(), String> {
    let max = crate::model::WHOLE * 100_000;
    if !(0..=max).contains(&s.end) || !(0..=s.end.max(0)).contains(&s.pickup) {
        return Err("the score length is not valid".into());
    }
    if s.meters
        .values()
        .any(|m| m.num == 0 || !m.den.is_power_of_two() || m.den > 64)
    {
        return Err("a meter is not valid".into());
    }
    if s.odd_bars.values().any(|b| !(1..=max).contains(&b.len)) {
        return Err("a bar length is not valid".into());
    }
    if s.keys.values().any(|k| k.abs() > 7) {
        return Err("a key is not valid".into());
    }
    let mut ids = std::collections::HashSet::new();
    for p in &s.parts {
        if !ids.insert(p.id) {
            return Err("two parts share an id".into());
        }
        if p.clefs.is_empty() {
            return Err(format!("{} has no staff", p.name));
        }
        if p.clef_changes
            .iter()
            .any(|(t, v)| *t <= 0 || v.iter().any(|c| c.0 as usize >= p.clefs.len()))
        {
            return Err(format!("{} has a clef that is not valid", p.name));
        }
        if p.marks.iter().any(|(t, v)| {
            v.iter().any(|m| match m {
                Mark::Hairpin { end, .. } | Mark::Pedal { end } => end <= t,
                Mark::Octave { staff, shift, end } => {
                    end <= t || shift.abs() > 3 || *staff as usize >= p.clefs.len()
                }
                _ => false,
            })
        }) {
            return Err(format!("{} has a line that is not valid", p.name));
        }
        for v in p.voices.iter() {
            if v.0 .0 as usize >= p.clefs.len() {
                return Err(format!("{} uses a staff it does not have", p.name));
            }
            let mut end = 0;
            for (&t, e) in &v.1.events {
                if t < end || e.dur <= 0 || e.dur > max || t > max {
                    return Err(format!("{} has overlapping or empty notes", p.name));
                }
                let bad = |p: &crate::model::Pitch| {
                    p.step > 6 || !(-1..=10).contains(&p.oct) || p.alter.abs() > 2
                };
                if e.notes.is_empty()
                    || e.notes.iter().any(|n| bad(&n.pitch))
                    || e.tremolo > 4
                    || e.grace.iter().any(|g| {
                        g.notes.is_empty()
                            || g.notes.iter().any(bad)
                            || !g.value.is_power_of_two()
                            || g.value > 128
                    })
                {
                    return Err(format!("{} has a note that is not valid", p.name));
                }
                end = t + e.dur;
            }
            if v.1.tuplets.values().any(|t| {
                !crate::musicxml::sane_tuplet(t.actual, t.normal) || !(1..=max).contains(&t.dur)
            }) {
                return Err(format!("{} has a tuplet that is not valid", p.name));
            }
        }
    }
    if s.endings
        .iter()
        .any(|(t, e)| *t < 0 || e.end <= *t || e.numbers.is_empty())
    {
        return Err("an ending is not valid".into());
    }
    if s.takes
        .values()
        .any(|t| t.active >= t.clips.len() || t.names.len() != t.clips.len())
    {
        return Err("a take is not valid".into());
    }
    Ok(())
}
/// Write to a temporary file, flush it to disk, then swap it in. The last good copy stays as `.bak`.
pub fn save(path: &Path, s: &Score) -> io::Result<()> {
    let bytes = to_bytes(s)?;
    let name = path
        .file_name()
        .ok_or_else(|| bad("no file name"))?
        .to_string_lossy()
        .into_owned();
    let tmp = path.with_file_name(format!(".{name}.saving"));
    let mut f = fs::File::create(&tmp)?;
    f.write_all(&bytes)?;
    f.sync_all()?;
    drop(f);
    if path.exists() {
        fs::copy(path, path.with_file_name(format!("{name}.bak")))?;
    }
    fs::rename(&tmp, path)
}
pub fn open(path: &Path) -> io::Result<Score> {
    from_bytes(&fs::read(path)?)
}
