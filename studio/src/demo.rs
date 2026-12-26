//! Sample scores: a hymn, a song and an orchestral page. Only the hymn's tune and words are borrowed (1551, 1561).
use descant_engine::{edit::Editor, entry, instruments, model::*};

fn put(e: &mut Editor, part: u32, lane: Lane, near: (u8, i8), key: i8, at: T, notes: &str) {
    let v = entry::parse(notes, key, Pitch::new(near.0, 0, near.1))
        .unwrap_or_else(|x| panic!("{notes}: {x}"));
    e.write(part, lane, at, v).unwrap();
}
fn sing(s: &str) -> Vec<(String, bool)> {
    s.split_whitespace()
        .map(|w| (w.trim_end_matches('-').to_string(), w.ends_with('-')))
        .collect()
}
fn words(s: &mut Score, part: u32, verse: u8, text: &str) {
    let mut w = sing(text).into_iter();
    for e in s
        .part_mut(part)
        .unwrap()
        .voices
        .get_mut(&(0, 0))
        .unwrap()
        .events
        .values_mut()
    {
        if let Some((text, hyphen)) = w.next() {
            e.lyrics.push(Lyric {
                verse,
                text,
                hyphen,
            });
        }
    }
    assert!(w.next().is_none(), "more words than notes");
}
pub fn hymn() -> Score {
    let mut e = Editor::new(Score {
        title: "All People That on Earth Do Dwell".into(),
        composer: "Old Hundredth, 1551".into(),
        parts: vec![instruments::make(1, "Choir").unwrap()],
        ..Default::default()
    });
    let r = |v: [&str; 8]| {
        format!(
            "{}2 {}4 {} {} {} {} {} {}1",
            v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]
        )
    };
    let lines: [[[&str; 8]; 4]; 4] = [
        [
            ["g", "g", "f", "e", "d", "g", "a", "b"],
            ["d", "d", "d", "b", "b", "d", "f", "g"],
            ["b", "b", "a", "g", "f", "b", "d", "d"],
            ["g", "d", "d", "e", "b", "g'", "d", "g"],
        ],
        [
            ["b", "b", "b", "a", "g", "c", "b", "a"],
            ["g", "g", "g", "f", "e", "g", "g", "f"],
            ["d", "d", "d", "d", "b", "e", "d", "d"],
            ["g", "g", "g", "d", "e", "c", "g'", "d"],
        ],
        [
            ["g", "a", "b", "a", "g", "e", "f", "g"],
            ["d", "d", "d", "d", "b", "c", "c", "b"],
            ["b", "d", "b", "f", "g", "a", "a", "g"],
            ["g", "f", "g", "d", "e", "c", "d", "g,"],
        ],
        [
            ["d", "b", "g", "a", "c", "b", "a", "g"],
            ["g", "g", "d", "f", "g", "g", "f", "d"],
            ["b", "d", "d", "d", "c", "d", "c", "b"],
            ["g", "g", "b,", "d", "e", "d", "d", "g,"],
        ],
    ];
    let near = [
        [(4, 4), (1, 4), (6, 3), (4, 3)],
        [(6, 4), (4, 4), (1, 4), (4, 3)],
        [(4, 4), (1, 4), (6, 3), (4, 3)],
        [(1, 5), (4, 4), (6, 3), (4, 3)],
    ];
    for (l, line) in lines.iter().enumerate() {
        for (v, notes) in line.iter().enumerate() {
            put(
                &mut e,
                1,
                (v as u8 / 2, v as u8 % 2),
                near[l][v],
                1,
                l as T * 3 * WHOLE,
                &r(*notes),
            );
        }
    }
    let mut s = e.score().clone();
    s.keys.insert(0, 1);
    s.tempos.insert(0, 84);
    words(&mut s, 1, 1, "All peo- ple that on earth do dwell, Sing to the Lord with cheer- ful voice; Him serve with fear, His praise forth tell; Come ye be- fore Him and re- joice.");
    for ev in s.part_mut(1).unwrap().voices.values_mut() {
        if let Some(x) = ev.events.values_mut().next_back() {
            x.arts.push(Art::Fermata);
        }
    }
    s
}
pub fn song() -> Score {
    let mut e = Editor::new(Score {
        title: "Lantern Road".into(),
        composer: "Descant sample".into(),
        parts: vec![
            instruments::make(1, "Voice").unwrap(),
            instruments::make(2, "Piano").unwrap(),
        ],
        ..Default::default()
    });
    put(&mut e, 1, (0, 0), (1, 4), 1, 0, "d8 g8 b4 a8 g8 a4 | b4. a8 g2 | c8 b8 c4 b8 a8 g4 | a4. g8 a2 | d,8 g8 b4 a8 g8 a4 | b4. d8 e2 | d4 3(c8 b8 a8) b4 a8 f8 | g2. r4");
    let rh = [
        "b8 d8 g8 d8 b8 d8 g8 d8",
        "b8 e8 g8 e8 b8 e8 g8 e8",
        "c8 e8 g8 e8 c8 e8 g8 e8",
        "a8 d8 f8 d8 a8 d8 f8 d8",
        "b8 d8 g8 d8 b8 d8 g8 d8",
        "c8 e8 g8 e8 c8 e8 a8 e8",
        "b8 d8 g8 d8 c8 d8 f8 d8",
        "b4+d+g b16 d16 g16 b16 g2",
    ];
    let lh = [
        "g2 d'2", "e2 b2", "c2 g'2", "d2 d,2", "g2 d'2", "c2 a2", "d2 d,2", "g,1",
    ];
    for i in 0..8 {
        let at = i as T * WHOLE;
        put(&mut e, 2, (0, 0), (0, 4), 1, at, rh[i]);
        put(
            &mut e,
            2,
            (1, 0),
            if i == 0 || i == 4 { (4, 2) } else { (1, 3) },
            1,
            at,
            lh[i],
        );
    }
    let mut s = e.score().clone();
    s.keys.insert(0, 1);
    s.tempos.insert(0, 92);
    for (b, c) in ["G", "Em", "C", "D", "G", "C", "G/D", "G"]
        .iter()
        .enumerate()
    {
        s.chords.insert(b as T * WHOLE, c.to_string());
    }
    s.chords.insert(5 * WHOLE + 2 * Q, "Am7".into());
    s.chords.insert(6 * WHOLE + 2 * Q, "D7".into());
    words(&mut s, 1, 1, "Hold the lan- tern high and walk me home, all the win- ter roads we know by song. Leave the lad- der by the o- pen door; morn- ing will come and find us home.");
    let p = s.part_mut(2).unwrap();
    p.marks.insert(
        0,
        vec![Mark::Dynamic("p".into()), Mark::Text("gently".into())],
    );
    p.marks.insert(
        4 * WHOLE,
        vec![Mark::Hairpin {
            grow: true,
            end: 5 * WHOLE + 2 * Q,
            words: false,
        }],
    );
    p.marks
        .insert(5 * WHOLE + 2 * Q, vec![Mark::Dynamic("mf".into())]);
    p.marks.insert(
        6 * WHOLE,
        vec![Mark::Hairpin {
            grow: false,
            end: 7 * WHOLE,
            words: false,
        }],
    );
    p.marks.insert(7 * WHOLE, vec![Mark::Dynamic("p".into())]);
    for i in [0, 1, 2, 3, 4, 5, 6] {
        let v = p.voices.get_mut(&(0, 0)).unwrap();
        for h in 0..2 {
            v.events
                .get_mut(&(i * WHOLE + h * 2 * Q))
                .unwrap()
                .slur_start = 1;
            v.events
                .get_mut(&(i * WHOLE + h * 2 * Q + 3 * Q / 2))
                .unwrap()
                .slur_stop = 1;
        }
    }
    s
}
/// A full orchestra. Eight bars of original material, repeated through related keys to any length.
pub fn symphony(bars: usize) -> Score {
    let names = [
        "Piccolo",
        "Flute",
        "Oboe",
        "English Horn",
        "Clarinet in Bb",
        "Bass Clarinet",
        "Bassoon",
        "Horn in F",
        "Trumpet in Bb",
        "Trombone",
        "Bass Trombone",
        "Tuba",
        "Timpani",
        "Glockenspiel",
        "Harp",
        "Violin I",
        "Violin II",
        "Viola",
        "Cello",
        "Double Bass",
    ];
    let mut e = Editor::new(Score {
        title: "Overture for a Cold Morning".into(),
        composer: "Descant sample".into(),
        parts: names
            .iter()
            .enumerate()
            .map(|(i, n)| instruments::make(i as u32 + 1, n).unwrap())
            .collect(),
        ..Default::default()
    });
    let tune = [
        "d4. e8 f4 a4",
        "b4. a8 f2",
        "g8 a8 b4 a8 g8 f4",
        "e2. r4",
        "d4. e8 f4 a4",
        "d4 c8 b8 a2",
        "b8 a8 g8 f8 e4 a,4",
        "d1",
    ];
    let drive = [
        "d16 d16 d16 d16 f16 f16 f16 f16 a16 a16 a16 a16 f16 f16 f16 f16",
        "b16 b16 b16 b16 d16 d16 d16 d16 f16 f16 f16 f16 d16 d16 d16 d16",
        "g16 g16 g16 g16 b16 b16 b16 b16 d16 d16 d16 d16 b16 b16 b16 b16",
        "a16 a16 a16 a16 c16 c16 c16 c16 e16 e16 e16 e16 c16 c16 c16 c16",
    ];
    let pads = [
        "d2 c2", "b1", "b2 d2", "c1", "d2 a2", "b2 a2", "g2 c2", "a1",
    ];
    let bass = [
        "d4 r4 a4 r4",
        "b4 r4 f4 r4",
        "g4 r4 d4 r4",
        "a4 r4 e4 r4",
        "d4 r4 a4 r4",
        "b4 r4 f4 r4",
        "g4 r4 a4 r4",
        "d4 d8 d8 d4 r4",
    ];
    let k = 2;
    for b in 0..bars {
        let at = b as T * WHOLE;
        let (i, sect) = (b % 8, b / 8 % 4);
        let mut w = |n: &str, near: (u8, i8), s: &str| {
            put(
                &mut e,
                names.iter().position(|x| *x == n).unwrap() as u32 + 1,
                (0, 0),
                near,
                k,
                at,
                s,
            )
        };
        let high = |i: usize| if i == 0 || i == 4 { (1, 5) } else { (4, 5) };
        w("Violin I", high(i), tune[i]);
        w("Violin II", (4, 4), drive[i % 4]);
        w("Viola", (1, 4), pads[i]);
        w("Cello", (1, 3), bass[i]);
        w("Double Bass", (4, 2), bass[i]);
        if sect != 1 {
            w("Flute", high(i), tune[i]);
            w("Oboe", (3, 5), pads[i]);
            w("Clarinet in Bb", (4, 4), pads[i]);
            w("Bassoon", (1, 3), bass[i]);
            w("Horn in F", (0, 4), pads[i]);
        }
        if sect == 1 {
            w("English Horn", (1, 4), pads[i]);
            w(
                "Harp",
                (4, 4),
                [
                    "d8 f8 a8 d8 f8 d8 a8 f8",
                    "b8 d8 f8 b8 d8 b8 f8 d8",
                    "g8 b8 d8 g8 b8 g8 d8 b8",
                    "a8 c8 e8 a8 c8 a8 e8 c8",
                ][i % 4],
            );
            w("Bass Clarinet", (1, 3), bass[i]);
        }
        if sect >= 2 {
            w(
                "Trumpet in Bb",
                (1, 5),
                if i % 4 == 3 {
                    "a4 a8. a16 a4 r4"
                } else {
                    "r2 a8 a16 a16 a4"
                },
            );
            w("Trombone", (6, 3), pads[i]);
            w("Bass Trombone", (1, 3), bass[i]);
            w("Tuba", (4, 2), bass[i]);
            w(
                "Timpani",
                (1, 3),
                if i % 2 == 0 {
                    "d4 r4 a4 r4"
                } else {
                    "a4 r8 a16 a16 a4 r4"
                },
            );
        }
        if sect == 3 {
            w("Piccolo", (4, 5), tune[i]);
            if i % 2 == 0 {
                w("Glockenspiel", (1, 6), "d4 r4 f4 r4");
            }
        }
    }
    let mut s = e.score().clone();
    s.keys.insert(0, k);
    s.tempos.insert(0, 126);
    for b in (8..bars).step_by(8) {
        s.rehearsal.insert(b as T * WHOLE, {
            let n = b / 8 - 1;
            if n < 26 {
                ((b'A' + n as u8) as char).to_string()
            } else {
                format!(
                    "{}{}",
                    (b'A' + (n / 26 - 1) as u8) as char,
                    (b'A' + (n % 26) as u8) as char
                )
            }
        });
    }
    for p in &mut s.parts {
        let starts: Vec<T> = (0..bars as T)
            .step_by(8)
            .map(|b| b * WHOLE)
            .filter(|t| {
                p.voices
                    .values()
                    .any(|v| v.events.range(*t..t + 2 * WHOLE).next().is_some())
            })
            .collect();
        for t in starts {
            let sect = (t / WHOLE / 8 % 4) as usize;
            p.marks
                .insert(t, vec![Mark::Dynamic(["mf", "p", "f", "ff"][sect].into())]);
            if sect == 1 && t + 8 * WHOLE < s.end {
                p.marks.insert(
                    t + 6 * WHOLE,
                    vec![Mark::Hairpin {
                        grow: true,
                        end: t + 8 * WHOLE,
                        words: false,
                    }],
                );
            }
        }
        if p.name == "Violin I" || p.name == "Flute" {
            for v in p.voices.values_mut() {
                for b in 0..bars as T {
                    let ks: Vec<T> = v
                        .events
                        .range(b * WHOLE..(b + 1) * WHOLE)
                        .map(|x| *x.0)
                        .collect();
                    if ks.len() > 2 {
                        v.events.get_mut(&ks[0]).unwrap().slur_start = 1;
                        v.events.get_mut(&ks[2]).unwrap().slur_stop = 1;
                        if ks.len() > 3 {
                            v.events.get_mut(&ks[3]).unwrap().arts.push(Art::Tenuto);
                        }
                    }
                }
            }
        }
        if p.name == "Trumpet in Bb" {
            for v in p.voices.values_mut() {
                for x in v.events.values_mut() {
                    if x.dur < Q {
                        x.arts.push(Art::Staccato)
                    } else {
                        x.arts.push(Art::Accent)
                    }
                }
            }
        }
    }
    s
}
pub fn all() -> Vec<(&'static str, Score, f64)> {
    vec![
        ("hymn", hymn(), 6.6),
        ("song", song(), 6.8),
        ("orchestra", symphony(32), 3.9),
    ]
}
