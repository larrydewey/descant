//! Jumps such as "D.S. al Coda": reading them, writing them, and the order the music is played in.
use crate::model::*;

impl Sign {
    /// Stands at the start of a bar. The others stand at the end of one.
    pub fn at_start(self) -> bool {
        matches!(self, Sign::Segno | Sign::Coda)
    }
    pub fn words(self) -> &'static str {
        match self {
            Sign::Segno => "Segno",
            Sign::Coda => "Coda",
            Sign::ToCoda => "To Coda",
            Sign::Fine => "Fine",
            Sign::DaCapo(Until::End) => "D.C.",
            Sign::DaCapo(Until::Fine) => "D.C. al Fine",
            Sign::DaCapo(Until::Coda) => "D.C. al Coda",
            Sign::DalSegno(Until::End) => "D.S.",
            Sign::DalSegno(Until::Fine) => "D.S. al Fine",
            Sign::DalSegno(Until::Coda) => "D.S. al Coda",
        }
    }
    /// Understands the usual ways of writing them, in words.
    pub fn read(s: &str) -> Option<Sign> {
        let s: String = s
            .to_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .collect();
        let until = |rest: &str| match rest {
            "" => Some(Until::End),
            "alfine" | "finoalfine" | "fine" => Some(Until::Fine),
            "alcoda" | "coda" | "alcodaecoda" | "poicoda" => Some(Until::Coda),
            _ => None,
        };
        Some(match s.as_str() {
            "segno" => Sign::Segno,
            "coda" => Sign::Coda,
            "tocoda" | "allacoda" => Sign::ToCoda,
            "fine" => Sign::Fine,
            _ => {
                for (word, dal) in [
                    ("dacapo", false),
                    ("dc", false),
                    ("dalsegno", true),
                    ("ds", true),
                ] {
                    if let Some(u) = s.strip_prefix(word).and_then(until) {
                        return Some(if dal {
                            Sign::DalSegno(u)
                        } else {
                            Sign::DaCapo(u)
                        });
                    }
                }
                return None;
            }
        })
    }
}
/// Whether words such as "cresc." or "dim." ask for growing or fading.
pub fn swell(s: &str) -> Option<bool> {
    let s = s.trim().to_lowercase();
    if s.starts_with("cresc") {
        Some(true)
    } else if s.starts_with("dim") || s.starts_with("decresc") {
        Some(false)
    } else {
        None
    }
}
/// Every way they can be written, for choosing from.
pub const ALL: [Sign; 10] = [
    Sign::Segno,
    Sign::Coda,
    Sign::ToCoda,
    Sign::Fine,
    Sign::DaCapo(Until::Fine),
    Sign::DaCapo(Until::Coda),
    Sign::DaCapo(Until::End),
    Sign::DalSegno(Until::Fine),
    Sign::DalSegno(Until::Coda),
    Sign::DalSegno(Until::End),
];
/// The barline a sign belongs to when it is written somewhere in a bar.
pub fn settle(s: &Score, sign: Sign, t: T) -> T {
    let bars = s.bars();
    let i = bars.partition_point(|b| b.start <= t).max(1) - 1;
    match bars.get(i) {
        // At the very start of a bar, a sign for the end of one belongs to the bar before.
        Some(b) if sign.at_start() => b.start,
        Some(b) if b.start == t && t > 0 => t,
        Some(b) => b.end,
        None => t,
    }
}

/// Score ranges in the order they are played, with repeats, numbered endings and jumps followed.
pub fn play_order(s: &Score) -> Vec<(T, T)> {
    let mut stops: Vec<T> = s
        .barlines
        .iter()
        .filter(|b| b.1.starts() || b.1.ends())
        .map(|b| *b.0)
        .chain(s.endings.iter().flat_map(|(t, e)| [*t, e.end]))
        .chain(s.signs.keys().copied())
        .filter(|t| *t > 0 && *t < s.end)
        .chain([s.end])
        .collect();
    stops.sort_unstable();
    stops.dedup();
    // How many times the passage closing at `t` is played.
    let times = |t: T| -> u8 {
        let Some((mut a, mut e)) = s.endings.range(..t).next_back().filter(|x| x.1.end >= t) else {
            return 2;
        };
        while let Some(x) = s.endings.range(..a).next_back().filter(|x| x.1.end == *a) {
            (a, e) = x;
        }
        let mut n = 2;
        loop {
            n = n.max(e.numbers.iter().copied().max().unwrap_or(1));
            match s.endings.get(&e.end) {
                Some(x) => e = x,
                None => return n,
            }
        }
    };
    let place = |f: &dyn Fn(Sign) -> bool| -> Vec<T> {
        s.signs
            .iter()
            .filter(|(_, v)| v.iter().any(|x| f(*x)))
            .map(|x| *x.0)
            .collect()
    };
    let codas = place(&|x| x == Sign::Coda);
    let mut leave = place(&|x| x == Sign::ToCoda);
    let coda = codas.last().copied();
    // Some scores print the same sign in both places.
    if leave.is_empty() && codas.len() > 1 {
        leave.push(codas[0]);
    }
    let segnos = place(&|x| x == Sign::Segno);
    let fines = place(&|x| x == Sign::Fine);
    let mut v: Vec<(T, T)> = vec![];
    let (mut at, mut open, mut pass) = (0, 0, 1u8);
    let mut skipping = false;
    // Set once a jump back has been taken: repeats are not made again after it.
    let mut again: Option<Until> = None;
    let mut taken: Vec<T> = vec![];
    while at < s.end && v.len() < 20_000 {
        if s.starts_repeat(at) && at != open {
            (open, pass) = (at, 1);
        }
        if let Some(e) = s.endings.get(&at) {
            // After a jump only the last ending is played.
            let now = if again.is_some() { times(e.end) } else { pass };
            if !e.numbers.contains(&now) && e.end > at {
                skipping = true;
                at = e.end;
                continue;
            }
        }
        // Past the last ending the music goes on as if nothing had been repeated.
        if skipping && !s.endings.contains_key(&at) {
            (open, pass) = (at, 1);
        }
        skipping = false;
        let Some(&next) = stops.iter().find(|t| **t > at) else {
            break;
        };
        v.push((at, next));
        let closes = s.endings.values().any(|e| e.end == next);
        at = next;
        if let Some(until) = again {
            if until != Until::Coda && fines.contains(&next) {
                break;
            }
            if until != Until::Fine && leave.contains(&next) {
                if let Some(c) = coda.filter(|c| *c >= next) {
                    again = Some(Until::End);
                    leave.clear();
                    at = c;
                    (open, pass) = (c, 1);
                    continue;
                }
            }
        } else if s.ends_repeat(next) {
            if pass < times(next) {
                pass += 1;
                at = open;
                continue;
            }
            (open, pass) = (next, 1);
        } else if closes {
            (open, pass) = (next, 1);
        }
        if taken.contains(&next) {
            continue;
        }
        let jump = s.signs.get(&next).and_then(|v| {
            v.iter().find_map(|x| match x {
                Sign::DaCapo(u) => Some((0, *u)),
                Sign::DalSegno(u) => segnos.iter().rfind(|t| **t < next).map(|t| (*t, *u)),
                _ => None,
            })
        });
        if let Some((to, until)) = jump {
            taken.push(next);
            again = Some(until);
            at = to;
            (open, pass) = (to, 1);
        }
    }
    v
}
