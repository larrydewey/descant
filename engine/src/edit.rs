//! Every change goes through here, so everything can be undone, in any order of features.
use crate::model::*;
use std::collections::BTreeMap;

/// The smallest changes. Applying one returns the change that undoes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Replace everything that starts in `from..to` in one lane.
    Voice {
        part: u32,
        lane: Lane,
        from: T,
        to: T,
        music: Voice,
    },
    Marks {
        part: u32,
        at: T,
        marks: Vec<Mark>,
    },
    Meter(T, Option<Meter>),
    OddBar(T, Option<OddBar>),
    Key(T, Option<i8>),
    Tempo(T, Option<u32>),
    Chord(T, Option<String>),
    Rehearsal(T, Option<String>),
    Barline(T, Option<Barline>),
    Ending(T, Option<Ending>),
    Signs(T, Vec<Sign>),
    /// A meter for one player only.
    OwnMeter(u32, T, Option<Meter>),
    /// Every clef change at one moment, as (staff, clef); empty for none.
    Clefs {
        part: u32,
        at: T,
        clefs: Vec<(u8, Clef)>,
    },
    End(T),
    Pickup(T),
    Title(String, String),
    AddPart(usize, Box<Part>),
    DropPart(u32),
    Take(u32, Option<TakeSet>),
    Room(Room),
    /// Swap the whole score, for changes that move everything after them.
    All(Box<Score>),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditError {
    NoSuchPart(u32),
    NoSuchTake(u32),
    BadRange,
    BadLength,
}
impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSuchPart(p) => write!(f, "there is no part {p}"),
            Self::NoSuchTake(p) => write!(f, "there is no take {p}"),
            Self::BadRange => write!(f, "that range is empty or outside the score"),
            Self::BadLength => write!(f, "a note needs a length"),
        }
    }
}
impl std::error::Error for EditError {}

fn swap<V>(m: &mut BTreeMap<T, V>, t: T, v: Option<V>) -> Option<V> {
    match v {
        Some(v) => m.insert(t, v),
        None => m.remove(&t),
    }
}
fn cut<V>(m: &mut BTreeMap<T, V>, from: T, to: T) -> BTreeMap<T, V> {
    let mut mid = m.split_off(&from);
    let mut tail = mid.split_off(&to);
    m.append(&mut tail);
    mid
}
fn apply(s: &mut Score, e: Edit) -> Result<Edit, EditError> {
    Ok(match e {
        Edit::Voice {
            part,
            lane,
            from,
            to,
            music,
        } => {
            if to < from {
                return Err(EditError::BadRange);
            }
            let p = s.part_mut(part).ok_or(EditError::NoSuchPart(part))?;
            let v = p.voices.entry(lane).or_default();
            let old = Voice {
                events: cut(&mut v.events, from, to),
                tuplets: cut(&mut v.tuplets, from, to),
            };
            v.events.extend(music.events);
            v.tuplets.extend(music.tuplets);
            if v.is_empty() {
                p.voices.remove(&lane);
            }
            Edit::Voice {
                part,
                lane,
                from,
                to,
                music: old,
            }
        }
        Edit::Marks { part, at, marks } => {
            let p = s.part_mut(part).ok_or(EditError::NoSuchPart(part))?;
            let old = swap(
                &mut p.marks,
                at,
                if marks.is_empty() { None } else { Some(marks) },
            );
            Edit::Marks {
                part,
                at,
                marks: old.unwrap_or_default(),
            }
        }
        Edit::Meter(t, v) => Edit::Meter(t, swap(&mut s.meters, t, v)),
        Edit::OddBar(t, v) => {
            if v.is_some_and(|b| b.len <= 0) {
                return Err(EditError::BadLength);
            }
            Edit::OddBar(t, swap(&mut s.odd_bars, t, v))
        }
        Edit::Key(t, v) => Edit::Key(t, swap(&mut s.keys, t, v)),
        Edit::Tempo(t, v) => Edit::Tempo(t, swap(&mut s.tempos, t, v)),
        Edit::Chord(t, v) => Edit::Chord(t, swap(&mut s.chords, t, v)),
        Edit::Rehearsal(t, v) => Edit::Rehearsal(t, swap(&mut s.rehearsal, t, v)),
        Edit::Barline(t, v) => Edit::Barline(t, swap(&mut s.barlines, t, v)),
        Edit::Ending(t, v) => {
            if v.as_ref().is_some_and(|e| e.end <= t) {
                return Err(EditError::BadRange);
            }
            Edit::Ending(t, swap(&mut s.endings, t, v))
        }
        Edit::Signs(t, v) => {
            let new = (!v.is_empty()).then_some(v);
            Edit::Signs(t, swap(&mut s.signs, t, new).unwrap_or_default())
        }
        Edit::OwnMeter(part, t, v) => {
            let p = s.part_mut(part).ok_or(EditError::NoSuchPart(part))?;
            Edit::OwnMeter(part, t, swap(&mut p.meters, t, v))
        }
        Edit::Clefs { part, at, clefs } => {
            let p = s.part_mut(part).ok_or(EditError::NoSuchPart(part))?;
            if at <= 0 || clefs.iter().any(|c| c.0 as usize >= p.clefs.len()) {
                return Err(EditError::BadRange);
            }
            let new = (!clefs.is_empty()).then_some(clefs);
            Edit::Clefs {
                part,
                at,
                clefs: swap(&mut p.clef_changes, at, new).unwrap_or_default(),
            }
        }
        Edit::End(t) => Edit::End(std::mem::replace(&mut s.end, t)),
        Edit::Pickup(t) => Edit::Pickup(std::mem::replace(&mut s.pickup, t)),
        Edit::Title(a, b) => Edit::Title(
            std::mem::replace(&mut s.title, a),
            std::mem::replace(&mut s.composer, b),
        ),
        Edit::AddPart(i, p) => {
            let id = p.id;
            s.parts.insert(i.min(s.parts.len()), *p);
            Edit::DropPart(id)
        }
        Edit::DropPart(id) => {
            let i = s
                .parts
                .iter()
                .position(|p| p.id == id)
                .ok_or(EditError::NoSuchPart(id))?;
            Edit::AddPart(i, Box::new(s.parts.remove(i)))
        }
        Edit::Take(id, v) => {
            let old = match v {
                Some(v) => s.takes.insert(id, v),
                None => s.takes.remove(&id),
            };
            Edit::Take(id, old)
        }
        Edit::Room(r) => Edit::Room(std::mem::replace(&mut s.room, r)),
        Edit::All(new) => Edit::All(Box::new(std::mem::replace(s, *new))),
    })
}

/// A score with full history.
#[derive(Clone, Debug, Default)]
pub struct Editor {
    score: Score,
    undo: Vec<(String, Vec<Edit>)>,
    redo: Vec<(String, Vec<Edit>)>,
}
type R = Result<(), EditError>;
impl Editor {
    pub fn new(score: Score) -> Self {
        Self {
            score,
            undo: vec![],
            redo: vec![],
        }
    }
    pub fn score(&self) -> &Score {
        &self.score
    }
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|u| u.0.as_str())
    }
    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|u| u.0.as_str())
    }

    /// Apply a group as one undo step. If any part fails, nothing changes.
    pub fn commit(&mut self, label: &str, edits: Vec<Edit>) -> R {
        let mut inv = vec![];
        for e in edits {
            match apply(&mut self.score, e) {
                Ok(i) => inv.push(i),
                Err(err) => {
                    for i in inv.into_iter().rev() {
                        let _ = apply(&mut self.score, i);
                    }
                    return Err(err);
                }
            }
        }
        inv.reverse();
        self.undo.push((label.into(), inv));
        self.redo.clear();
        Ok(())
    }
    fn step(&mut self, back: bool) -> bool {
        let Some((l, edits)) = (if back {
            self.undo.pop()
        } else {
            self.redo.pop()
        }) else {
            return false;
        };
        let mut inv: Vec<Edit> = edits
            .into_iter()
            .map(|e| apply(&mut self.score, e).expect("history always applies"))
            .collect();
        inv.reverse();
        if back {
            self.redo.push((l, inv))
        } else {
            self.undo.push((l, inv))
        }
        true
    }
    pub fn undo(&mut self) -> bool {
        self.step(true)
    }
    pub fn redo(&mut self) -> bool {
        self.step(false)
    }

    /// What is left of a lane in `from..to` once `music` is written over it. Notes that overlap the
    /// edges are shortened, never dropped silently.
    fn overwrite(
        &self,
        part: u32,
        lane: Lane,
        from: T,
        to: T,
        mut music: Voice,
    ) -> Result<Edit, EditError> {
        if to <= from || from < 0 {
            return Err(EditError::BadRange);
        }
        if music.events.values().any(|e| e.dur <= 0) {
            return Err(EditError::BadLength);
        }
        let p = self.score.part(part).ok_or(EditError::NoSuchPart(part))?;
        let empty = Voice::default();
        let v = p.voices.get(&lane).unwrap_or(&empty);
        let mut start = from;
        let mut stop = to;
        // A tuplet cut in half has no meaning, so one that is touched goes entirely.
        for (&ts, tp) in v.tuplets.range(..to) {
            if ts + tp.dur > from && !(ts >= from && ts + tp.dur <= to) {
                start = start.min(ts);
                stop = stop.max(ts + tp.dur);
            }
        }
        if let Some((&s, e)) = v.events.range(..start).next_back() {
            if s + e.dur > start {
                start = s;
            }
        }
        for (&s, e) in v.events.range(start..stop) {
            let end = s + e.dur;
            let inside_tuplet = v
                .tuplets
                .range(..=s)
                .next_back()
                .is_some_and(|(ts, tp)| ts + tp.dur > s);
            if inside_tuplet {
                continue;
            }
            if s < from {
                let mut h = e.clone();
                h.dur = from.min(end) - s;
                for n in &mut h.notes {
                    n.tie = false;
                }
                music.events.insert(s, h);
            }
            if end > to && s < to {
                let mut h = e.clone();
                h.dur = end - to;
                h.lyrics.clear();
                h.slur_start = 0;
                h.grace.clear();
                h.arts.clear();
                if !v.events.contains_key(&to) {
                    music.events.insert(to, h);
                }
            } else if s >= to {
                music.events.insert(s, e.clone());
            }
        }
        if music.events.contains_key(&to) {
            stop = stop.max(to + 1);
        }
        Ok(Edit::Voice {
            part,
            lane,
            from: start,
            to: stop,
            music,
        })
    }
    /// Write music over a passage. The score grows if it runs past the end.
    pub fn write(&mut self, part: u32, lane: Lane, at: T, music: Voice) -> R {
        let len = music
            .events
            .iter()
            .map(|(s, e)| s + e.dur)
            .chain(music.tuplets.iter().map(|(s, t)| s + t.dur))
            .max()
            .ok_or(EditError::BadRange)?;
        self.write_over(part, lane, at, len, music)
    }
    /// Write music over exactly `len` ticks; anything not filled becomes silence.
    pub fn write_over(&mut self, part: u32, lane: Lane, at: T, len: T, music: Voice) -> R {
        let len = music
            .events
            .iter()
            .map(|(s, e)| s + e.dur)
            .chain(music.tuplets.iter().map(|(s, t)| s + t.dur))
            .max()
            .unwrap_or(0)
            .max(len);
        let moved = shift(music, at);
        let mut edits = vec![self.overwrite(part, lane, at, at + len, moved)?];
        if at + len > self.score.end {
            // Round up to a whole bar.
            let mut probe = self.score.clone_frame();
            probe.end = at + len;
            edits.push(Edit::End(probe.bars().last().map_or(at + len, |b| b.end)));
        }
        self.commit("Write notes", edits)
    }
    /// Put empty bars in before the bar starting at `at`.
    pub fn insert_bars(&mut self, at: T, n: u32) -> R {
        if n == 0 || n > 2000 {
            return Err(EditError::BadRange);
        }
        let s = crate::bars::insert(&self.score, at, n);
        self.commit("Add bars", vec![Edit::All(Box::new(s))])
    }
    pub fn delete_bars(&mut self, from: T, to: T) -> R {
        if to <= from {
            return Err(EditError::BadRange);
        }
        let s = crate::bars::delete(&self.score, from, to);
        self.commit("Delete bars", vec![Edit::All(Box::new(s))])
    }
    pub fn clear(&mut self, part: u32, lane: Lane, from: T, to: T) -> R {
        let e = self.overwrite(part, lane, from, to, Voice::default())?;
        self.commit("Clear", vec![e])
    }
    /// Move every note in the range by a spelled interval, in all lanes of the given parts.
    pub fn transpose(&mut self, parts: &[u32], from: T, to: T, by: Interval, with_key: bool) -> R {
        let mut edits = vec![];
        for &id in parts {
            let p = self.score.part(id).ok_or(EditError::NoSuchPart(id))?;
            for (&lane, v) in &p.voices {
                let mut music = slice(v, from, to);
                if p.unpitched() {
                    continue;
                }
                for e in music.events.values_mut() {
                    for n in &mut e.notes {
                        n.pitch = n.pitch.transpose(by);
                    }
                    for p in e.grace.iter_mut().flat_map(|g| &mut g.notes) {
                        *p = p.transpose(by);
                    }
                }
                edits.push(Edit::Voice {
                    part: id,
                    lane,
                    from,
                    to,
                    music,
                });
            }
        }
        if with_key {
            let f = by.fifths();
            let wrap = |k: i32| {
                let mut k = k;
                while k > 7 {
                    k -= 12
                }
                while k < -7 {
                    k += 12
                }
                k as i8
            };
            if !self.score.keys.contains_key(&from) {
                edits.push(Edit::Key(
                    from,
                    Some(wrap(self.score.key_at(from) as i32 + f)),
                ));
            }
            if to < self.score.end && !self.score.keys.contains_key(&to) {
                edits.push(Edit::Key(to, Some(self.score.key_at(to))));
            }
            for (&t, &k) in self.score.keys.range(from..to) {
                edits.push(Edit::Key(t, Some(wrap(k as i32 + f))));
            }
            for (&t, c) in self.score.chords.range(from..to) {
                edits.push(Edit::Chord(t, Some(crate::harmony::transpose(c, by))));
            }
        }
        self.commit("Transpose", edits)
    }

    fn snapshot(&self, set: &TakeSet) -> Clip {
        let mut c = Clip {
            lanes: vec![],
            chords: self
                .score
                .chords
                .range(set.from..set.to)
                .map(|(t, s)| (t - set.from, s.clone()))
                .collect(),
        };
        for &id in &set.parts {
            if let Some(p) = self.score.part(id) {
                for (&lane, v) in &p.voices {
                    // A tuplet belongs to the side it starts on, whole.
                    let begin = v
                        .tuplets
                        .range(..set.from)
                        .next_back()
                        .map_or(set.from, |(t, x)| (t + x.dur).max(set.from));
                    let end = v
                        .tuplets
                        .range(..set.to)
                        .next_back()
                        .map_or(set.to, |(t, x)| (t + x.dur).max(set.to));
                    if begin >= end {
                        continue;
                    }
                    let s = slice(v, begin, end);
                    if !s.is_empty() {
                        c.lanes.push((id, lane, shift(s, -set.from)));
                    }
                }
            }
        }
        c
    }
    /// Notes held across the edges of a passage are split there and tied, so each side can change alone.
    fn split_edges(&self, parts: &[u32], from: T, to: T) -> Vec<Edit> {
        let mut edits = vec![];
        for &id in parts {
            let Some(p) = self.score.part(id) else {
                continue;
            };
            for (&lane, v) in &p.voices {
                let mut heads: Vec<T> = [from, to]
                    .iter()
                    .filter_map(|&t| {
                        v.events
                            .range(..t)
                            .next_back()
                            .filter(|(s, e)| *s + e.dur > t)
                            .map(|x| *x.0)
                    })
                    .collect();
                heads.dedup();
                for s in heads {
                    if v.tuplets
                        .range(..=s)
                        .next_back()
                        .is_some_and(|(t, x)| t + x.dur > s)
                    {
                        continue;
                    }
                    let e = &v.events[&s];
                    let end = s + e.dur;
                    let cuts: Vec<T> = std::iter::once(s)
                        .chain([from, to].into_iter().filter(|&t| t > s && t < end))
                        .chain([end])
                        .collect();
                    let mut music = Voice::default();
                    for (i, w) in cuts.windows(2).enumerate() {
                        let last = i + 2 == cuts.len();
                        let mut x = Event {
                            dur: w[1] - w[0],
                            notes: e.notes.clone(),
                            tremolo: e.tremolo,
                            cue: e.cue,
                            ..Default::default()
                        };
                        if !last {
                            for n in &mut x.notes {
                                n.tie = true;
                            }
                        }
                        if i == 0 {
                            x.lyrics = e.lyrics.clone();
                            x.slur_start = e.slur_start;
                            x.grace = e.grace.clone();
                            x.arts = e.arts.iter().copied().filter(|a| !a.at_end()).collect();
                        }
                        if last {
                            x.slur_stop = e.slur_stop;
                            x.arts.extend(e.arts.iter().copied().filter(|a| a.at_end()));
                        }
                        music.events.insert(w[0], x);
                    }
                    edits.push(Edit::Voice {
                        part: id,
                        lane,
                        from: s,
                        to: end,
                        music,
                    });
                }
            }
        }
        edits
    }
    fn restore(&self, set: &TakeSet, clip: &Clip) -> Result<Vec<Edit>, EditError> {
        let mut edits = vec![];
        for &id in &set.parts {
            let p = self.score.part(id).ok_or(EditError::NoSuchPart(id))?;
            let mut lanes: Vec<Lane> = p.voices.keys().copied().collect();
            for l in &clip.lanes {
                if l.0 == id && !lanes.contains(&l.1) {
                    lanes.push(l.1);
                }
            }
            for lane in lanes {
                let music = clip
                    .lanes
                    .iter()
                    .find(|l| l.0 == id && l.1 == lane)
                    .map(|l| shift(l.2.clone(), set.from))
                    .unwrap_or_default();
                let reach = music
                    .events
                    .iter()
                    .map(|(t, e)| t + e.dur)
                    .chain(music.tuplets.iter().map(|(t, x)| t + x.dur))
                    .max()
                    .unwrap_or(0);
                edits.push(self.overwrite(id, lane, set.from, set.to.max(reach), music)?);
            }
        }
        for &t in self.score.chords.range(set.from..set.to).map(|c| c.0) {
            edits.push(Edit::Chord(t, None));
        }
        for (t, c) in &clip.chords {
            edits.push(Edit::Chord(t + set.from, Some(c.clone())));
        }
        Ok(edits)
    }
    /// Fold the last undo step into the one before it.
    pub fn merge_last(&mut self, label: &str) {
        if self.undo.len() < 2 {
            return;
        }
        let (_, mut late) = self.undo.pop().expect("checked");
        let (_, early) = self.undo.pop().expect("checked");
        late.extend(early);
        self.undo.push((label.into(), late));
    }
    /// Start trying versions of a passage. What is there now becomes take A; the new take B starts as a copy.
    pub fn new_take(&mut self, parts: Vec<u32>, from: T, to: T) -> Result<u32, EditError> {
        if to <= from {
            return Err(EditError::BadRange);
        }
        if let Some((&id, _)) = self
            .score
            .takes
            .iter()
            .find(|(_, s)| s.from == from && s.to == to && s.parts == parts)
        {
            self.add_take(id)?;
            return Ok(id);
        }
        let id = self.score.takes.keys().next_back().map_or(1, |k| k + 1);
        let mut set = TakeSet {
            from,
            to,
            parts,
            names: vec!["A".into(), "B".into()],
            clips: vec![],
            active: 1,
        };
        for &p in &set.parts {
            self.score.part(p).ok_or(EditError::NoSuchPart(p))?;
        }
        self.commit("New take", self.split_edges(&set.parts, from, to))?;
        let now = self.snapshot(&set);
        set.clips = vec![now.clone(), now];
        self.commit("New take", vec![Edit::Take(id, Some(set))])?;
        self.merge_last("New take");
        Ok(id)
    }
    pub fn add_take(&mut self, id: u32) -> R {
        let mut set = self
            .score
            .takes
            .get(&id)
            .ok_or(EditError::NoSuchTake(id))?
            .clone();
        self.commit("New take", self.split_edges(&set.parts, set.from, set.to))?;
        let now = self.snapshot(&set);
        set.clips[set.active] = now.clone();
        set.names.push(letter(set.names.len()));
        set.clips.push(now);
        set.active = set.clips.len() - 1;
        self.commit("New take", vec![Edit::Take(id, Some(set))])?;
        self.merge_last("New take");
        Ok(())
    }
    /// Put another take in the score. The one being replaced is saved first, with any changes made to it.
    pub fn choose_take(&mut self, id: u32, n: usize) -> R {
        let mut set = self
            .score
            .takes
            .get(&id)
            .ok_or(EditError::NoSuchTake(id))?
            .clone();
        if n >= set.clips.len() {
            return Err(EditError::NoSuchTake(n as u32));
        }
        if n == set.active {
            return Ok(());
        }
        self.commit("Take", self.split_edges(&set.parts, set.from, set.to))?;
        set.clips[set.active] = self.snapshot(&set);
        let mut edits = self.restore(&set, &set.clips[n].clone())?;
        set.active = n;
        let label = format!("Take {}", set.names[n]);
        edits.push(Edit::Take(id, Some(set)));
        self.commit(&label, edits)?;
        self.merge_last(&label);
        Ok(())
    }
}
fn letter(n: usize) -> String {
    let c = (b'A' + (n % 26) as u8) as char;
    if n < 26 {
        c.to_string()
    } else {
        format!("{c}{}", n / 26 + 1)
    }
}
pub fn shift(v: Voice, by: T) -> Voice {
    Voice {
        events: v.events.into_iter().map(|(t, e)| (t + by, e)).collect(),
        tuplets: v.tuplets.into_iter().map(|(t, e)| (t + by, e)).collect(),
    }
}
pub fn slice(v: &Voice, from: T, to: T) -> Voice {
    Voice {
        events: v
            .events
            .range(from..to)
            .map(|(t, e)| (*t, e.clone()))
            .collect(),
        tuplets: v.tuplets.range(from..to).map(|(t, e)| (*t, *e)).collect(),
    }
}
impl Score {
    /// Everything except the notes; cheap even for a huge score.
    pub fn clone_frame(&self) -> Score {
        Score {
            title: String::new(),
            composer: String::new(),
            parts: vec![],
            end: self.end,
            pickup: self.pickup,
            meters: self.meters.clone(),
            keys: self.keys.clone(),
            odd_bars: self.odd_bars.clone(),
            ..Default::default()
        }
    }
}
