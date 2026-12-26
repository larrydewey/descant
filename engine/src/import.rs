//! Opens a score from any kind of file this program knows, going by what is in it and not by its name.
use crate::model::Score;
use crate::musicxml::Report;
use crate::{midi_in, mscx, musicxml};

/// The endings of files that can be opened.
pub const KINDS: [&str; 7] = ["musicxml", "xml", "mxl", "mid", "midi", "mscz", "mscx"];

pub fn open(b: &[u8]) -> Result<(Score, Report), String> {
    if b.starts_with(b"MThd") || b.starts_with(b"RIFF") {
        return midi_in::import(b);
    }
    if b.starts_with(b"PK") {
        let z = zip::ZipArchive::new(std::io::Cursor::new(b)).map_err(|e| e.to_string())?;
        if z.file_names().any(|n| n.ends_with(".mscx")) {
            return mscx::import(b);
        }
        return musicxml::import(b);
    }
    if mscx::looks_like(b) {
        return mscx::import(b);
    }
    musicxml::import(b)
}
