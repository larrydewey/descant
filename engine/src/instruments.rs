//! Common instruments, in score order.
use crate::model::*;

type Row = (&'static str, &'static str, &'static str, u8, &'static [Clef], (i32, i32), (i32, i32));
use Clef::*;
/// name, short, family, MIDI program, clefs, written-to-sounding (steps, semitones), sounding range
pub const ALL: &[Row] = &[
    ("Piccolo", "Picc.", "Woodwind", 72, &[Treble], (7, 12), (74, 108)),
    ("Flute", "Fl.", "Woodwind", 73, &[Treble], (0, 0), (60, 98)),
    ("Oboe", "Ob.", "Woodwind", 68, &[Treble], (0, 0), (58, 91)),
    ("English Horn", "E. Hn.", "Woodwind", 69, &[Treble], (-4, -7), (52, 81)),
    ("Clarinet in Bb", "Cl.", "Woodwind", 71, &[Treble], (-1, -2), (50, 94)),
    ("Bass Clarinet", "B. Cl.", "Woodwind", 71, &[Treble], (-8, -14), (34, 77)),
    ("Bassoon", "Bsn.", "Woodwind", 70, &[Bass], (0, 0), (34, 75)),
    ("Alto Saxophone", "A. Sax.", "Woodwind", 65, &[Treble], (-5, -9), (49, 81)),
    ("Tenor Saxophone", "T. Sax.", "Woodwind", 66, &[Treble], (-8, -14), (44, 76)),
    ("Baritone Saxophone", "B. Sax.", "Woodwind", 67, &[Treble], (-12, -21), (36, 69)),
    ("Horn in F", "Hn.", "Brass", 60, &[Treble], (-4, -7), (34, 77)),
    ("Trumpet in Bb", "Tpt.", "Brass", 56, &[Treble], (-1, -2), (52, 84)),
    ("Trombone", "Tbn.", "Brass", 57, &[Bass], (0, 0), (40, 72)),
    ("Bass Trombone", "B. Tbn.", "Brass", 57, &[Bass], (0, 0), (34, 67)),
    ("Euphonium", "Euph.", "Brass", 58, &[Bass], (0, 0), (40, 70)),
    ("Tuba", "Tba.", "Brass", 58, &[Bass], (0, 0), (26, 65)),
    ("Timpani", "Timp.", "Percussion", 47, &[Bass], (0, 0), (38, 60)),
    ("Glockenspiel", "Glk.", "Percussion", 9, &[Treble], (14, 24), (79, 108)),
    ("Harp", "Hp.", "Keyboard", 46, &[Treble, Bass], (0, 0), (24, 103)),
    ("Piano", "Pno.", "Keyboard", 0, &[Treble, Bass], (0, 0), (21, 108)),
    ("Organ", "Org.", "Keyboard", 19, &[Treble, Bass], (0, 0), (36, 96)),
    ("Voice", "V.", "Voice", 52, &[Treble], (0, 0), (55, 84)),
    ("Soprano", "S.", "Voice", 52, &[Treble], (0, 0), (59, 84)),
    ("Alto", "A.", "Voice", 52, &[Treble], (0, 0), (53, 77)),
    ("Tenor", "T.", "Voice", 52, &[Treble8], (0, 0), (47, 72)),
    ("Bass", "B.", "Voice", 52, &[Bass], (0, 0), (40, 64)),
    ("Choir", "", "Voice", 52, &[Treble, Bass], (0, 0), (40, 84)),
    ("Guitar", "Gtr.", "Plucked", 24, &[Treble8], (0, 0), (40, 88)),
    ("Violin I", "Vln. I", "Strings", 48, &[Treble], (0, 0), (55, 103)),
    ("Violin II", "Vln. II", "Strings", 48, &[Treble], (0, 0), (55, 98)),
    ("Viola", "Vla.", "Strings", 48, &[Alto], (0, 0), (48, 88)),
    ("Cello", "Vc.", "Strings", 48, &[Bass], (0, 0), (36, 81)),
    ("Double Bass", "D.B.", "Strings", 43, &[Bass], (-7, -12), (28, 60)),
];
pub fn make(id: u32, name: &str) -> Option<Part> {
    let r = ALL.iter().find(|r| r.0.eq_ignore_ascii_case(name))?;
    Some(Part { id, name: r.0.into(), short: r.1.into(), family: r.2.into(), program: r.3, clefs: r.4.to_vec(), transpose: Interval { steps: r.5 .0, semis: r.5 .1 }, range: r.6, voices: Default::default(), marks: Default::default() })
}
