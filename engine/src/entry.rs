//! Typed notes. `e8 d8 e4. | c+e+g2 r4 3(c8 d8 e8)`; the octave follows the nearest note.
use crate::model::*;

#[derive(Debug, Clone, PartialEq)]
pub struct EntryError {
    pub at: usize,
    pub message: String,
}
impl std::fmt::Display for EntryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (character {})", self.message, self.at + 1)
    }
}
impl std::error::Error for EntryError {}

/// Letters are notes in the key. `#`, `b`, `n` change one; `'` and `,` move an octave from the nearest
/// guess, a digit after `:` names it outright (`c:5`). Length: 1 2 4 8 16 32 with dots, kept until
/// changed. `+` stacks a chord, `~` ties, `(`…`)` after a number is a tuplet, `|` is ignored,
/// `"word-"` after a note is a lyric.
pub fn parse(src: &str, key: i8, near: Pitch) -> Result<Voice, EntryError> {
    parse_timed(src, key, near).map(|x| x.0)
}
/// The same, with the total length, so rests at the end count too.
pub fn parse_timed(src: &str, key: i8, near: Pitch) -> Result<(Voice, T), EntryError> {
    let c: Vec<char> = src.chars().collect();
    let err = |at: usize, m: &str| {
        Err(EntryError {
            at,
            message: m.into(),
        })
    };
    let (mut i, mut t, mut len, mut prev) = (0usize, 0 as T, Q, near.dia());
    let mut v = Voice::default();
    let mut tup: Option<(T, u8, u8, T)> = None; // start, actual, normal, written so far
    let mut last: Option<T> = None;
    let mut chord = false;
    while i < c.len() {
        let ch = c[i];
        match ch {
            ' ' | '|' | '\n' | '\t' | '\r' => {
                i += 1;
            }
            '+' => {
                if last.is_none() {
                    return err(i, "nothing to stack on");
                }
                chord = true;
                i += 1;
            }
            '~' => {
                match last {
                    Some(l) => {
                        for n in &mut v.events.get_mut(&l).unwrap().notes {
                            n.tie = true;
                        }
                    }
                    None => return err(i, "nothing to tie"),
                }
                i += 1;
            }
            '"' => {
                let s = i + 1;
                let mut e = s;
                while e < c.len() && c[e] != '"' {
                    e += 1;
                }
                if e == c.len() {
                    return err(i, "this word has no closing quote");
                }
                let w: String = c[s..e].iter().collect();
                match last {
                    Some(l) => {
                        let ev = v.events.get_mut(&l).unwrap();
                        let verse = ev.lyrics.len() as u8 + 1;
                        ev.lyrics.push(Lyric {
                            verse,
                            text: w.trim_end_matches('-').into(),
                            hyphen: w.ends_with('-'),
                        });
                    }
                    None => return err(i, "a word needs a note"),
                }
                i = e + 1;
            }
            '0'..='9' => {
                let s = i;
                let mut n = 0u32;
                while i < c.len() && c[i].is_ascii_digit() {
                    n = n.saturating_mul(10).saturating_add(c[i] as u32 - 48);
                    i += 1;
                }
                if i < c.len() && c[i] == '(' {
                    if tup.is_some() {
                        return err(s, "close the first tuplet before starting another");
                    }
                    let normal = match n {
                        2 => 3,
                        3 => 2,
                        5..=7 => 4,
                        9 => 8,
                        _ => return err(s, "that tuplet is not supported"),
                    };
                    tup = Some((t, n as u8, normal, 0));
                    last = None;
                    i += 1;
                } else {
                    return err(s, "a length goes straight after a note, like c4");
                }
            }
            ')' => {
                let Some((s, a, n, w)) = tup.take() else {
                    return err(i, "no tuplet is open here");
                };
                if w == 0
                    || w % a as T != 0
                    || !crate::notate::single(w / a as T).is_some_and(|x| x.1 == 0)
                {
                    return err(i, "this tuplet is not full");
                }
                v.tuplets.insert(
                    s,
                    Tuplet {
                        actual: a,
                        normal: n,
                        dur: w * n as T / a as T,
                    },
                );
                t = s + w * n as T / a as T;
                i += 1;
            }
            'a'..='g' | 'A'..='G' | 'r' | 'R' => {
                let at = i;
                let rest = ch.eq_ignore_ascii_case(&'r');
                i += 1;
                let mut pitch = None;
                if !rest {
                    let step = "cdefgab".find(ch.to_ascii_lowercase()).unwrap() as u8;
                    let mut alter = None;
                    while i < c.len() && matches!(c[i], '#' | 'b' | 'n') {
                        // `cb` is C flat; `c b` is two notes.
                        let a: i8 = alter.unwrap_or(0);
                        alter = Some(match c[i] {
                            '#' => a + 1,
                            'b' => a - 1,
                            _ => 0,
                        });
                        i += 1;
                    }
                    if alter.is_some_and(|a| a.abs() > 2) {
                        return err(at, "too many sharps or flats");
                    }
                    let mut d = (prev - step as i32 + 3).div_euclid(7) * 7 + step as i32;
                    if chord {
                        while d <= prev {
                            d += 7;
                        }
                    }
                    while i < c.len() && matches!(c[i], '\'' | ',') {
                        d += if c[i] == ',' { -7 } else { 7 };
                        i += 1;
                    }
                    if i + 1 < c.len() && c[i] == ':' && c[i + 1].is_ascii_digit() {
                        d = (c[i + 1] as i32 - 48) * 7 + step as i32;
                        i += 2;
                    }
                    if !(0..=70).contains(&d) {
                        return err(at, "that note is out of range");
                    }
                    prev = d;
                    pitch = Some(Pitch::new(
                        step,
                        alter.unwrap_or(crate::notate::key_alter(key, step)),
                        d.div_euclid(7) as i8,
                    ));
                }
                let s = i;
                let mut n = 0u32;
                while i < c.len() && c[i].is_ascii_digit() {
                    n = n.saturating_mul(10).saturating_add(c[i] as u32 - 48);
                    i += 1;
                }
                if i > s {
                    if !matches!(n, 1 | 2 | 4 | 8 | 16 | 32 | 64) {
                        return err(s, "lengths are 1, 2, 4, 8, 16, 32 or 64");
                    }
                    len = WHOLE / n as T;
                    let mut d = len;
                    while i < c.len() && c[i] == '.' {
                        d /= 2;
                        len += d;
                        i += 1;
                    }
                }
                if chord {
                    chord = false;
                    let Some(p) = pitch else {
                        return err(at, "a rest cannot be in a chord");
                    };
                    let l = last.unwrap();
                    let e = v.events.get_mut(&l).unwrap();
                    if e.notes.iter().any(|x| x.pitch == p) {
                        return err(at, "that note is already in the chord");
                    }
                    e.notes.push(Note {
                        drum: 0,
                        pitch: p,
                        tie: false,
                    });
                    e.notes.sort_by_key(|n| n.pitch.dia());
                    if i > s {
                        // A length on the last chord note sets the whole chord.
                        if let Some((ts, a, n, w)) = tup.as_mut() {
                            let old = e.dur * *a as T / *n as T;
                            *w += len - old;
                            e.dur = len * *n as T / *a as T;
                            t = *ts + *w * *n as T / *a as T;
                        } else {
                            e.dur = len;
                            t = l + len;
                        }
                    }
                } else {
                    let (start, dur) = match tup.as_mut() {
                        Some((ts, a, n, w)) => {
                            let s = *ts + *w * *n as T / *a as T;
                            *w += len;
                            (s, len * *n as T / *a as T)
                        }
                        None => (t, len),
                    };
                    if let Some(p) = pitch {
                        v.events.insert(start, Event::new(dur, &[p]));
                        last = Some(start);
                    } else {
                        last = None;
                    }
                    if tup.is_none() {
                        t += len;
                    }
                }
            }
            _ => return err(i, "I don't know this symbol"),
        }
    }
    if tup.is_some() {
        return err(c.len(), "a tuplet is still open; add )");
    }
    if chord {
        return err(c.len(), "a note should follow +");
    }
    Ok((v, t))
}
