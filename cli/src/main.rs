mod demo;
use descant_engine::{engrave, entry, file, harmony, instruments, midi, model::*, musicxml, proof};
use std::{fs, path::Path, process::ExitCode, time::Instant};

type Res<T> = Result<T, Box<dyn std::error::Error>>;
const HELP: &str = "descant: write, check and print music

  descant convert IN OUT [options]   .descant .musicxml .mxl in; also .mid .pdf .svg out
  descant check IN                   proofread a score
  descant chords IN PART             suggest chords from a part
  descant play-notes 'e8 d8 e4' OUT  typed notes straight to a file
  descant demo DIR                   write the sample scores
  descant bench                      time the engine on a very large score
  descant --version

  --part NAME     only this instrument        --staff MM   staff height (default 7)
  --paper a4|letter|tabloid                   --concert    show sounding pitch
";
fn load(p: &str) -> Res<Score> {
    let b = fs::read(p).map_err(|e| format!("{p}: {e}"))?;
    if p.ends_with(".descant") {
        return Ok(file::from_bytes(&b)?);
    }
    let (s, r) = musicxml::import(&b)?;
    for (k, n) in &r.skipped {
        eprintln!("not kept: {k} ({n})");
    }
    Ok(s)
}
fn options(s: &Score, a: &[String]) -> Res<engrave::Options> {
    let mut o = engrave::Options::default();
    let mut i = 0;
    while i < a.len() {
        let v = || {
            a.get(i + 1)
                .cloned()
                .ok_or(format!("{} needs a value", a[i]))
        };
        match a[i].as_str() {
            "--part" => {
                let n = v()?;
                o.parts = Some(vec![
                    s.parts
                        .iter()
                        .find(|p| p.name.eq_ignore_ascii_case(&n))
                        .ok_or(format!("no part called {n}"))?
                        .id,
                ]);
                i += 1;
            }
            "--staff" => {
                o.staff_mm = v()?.parse::<f64>()?.clamp(2.0, 20.0);
                i += 1;
            }
            "--paper" => {
                o.paper = match v()?.as_str() {
                    "a4" => (210.0, 297.0),
                    "letter" => (215.9, 279.4),
                    "tabloid" => (279.4, 431.8),
                    x => return Err(format!("unknown paper {x}").into()),
                };
                i += 1;
            }
            "--concert" => o.concert = true,
            "--ribbon" => o.ribbon = true,
            x => return Err(format!("unknown option {x}").into()),
        }
        i += 1;
    }
    Ok(o)
}
fn pdf(l: &engrave::Layout) -> Res<Vec<u8>> {
    use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref};
    let mut opt = svg2pdf::usvg::Options::default();
    for f in [
        &include_bytes!("../../assets/fonts/SourceSerif4_400Regular.ttf")[..],
        include_bytes!("../../assets/fonts/SourceSerif4_400Regular_Italic.ttf"),
        include_bytes!("../../assets/fonts/SourceSerif4_600SemiBold.ttf"),
        include_bytes!("../../assets/fonts/InstrumentSans_600SemiBold.ttf"),
    ] {
        opt.fontdb_mut().load_font_data(f.to_vec());
    }
    let mut doc = Pdf::new();
    let mut next = Ref::new(1);
    let (cat, tree) = (next.bump(), next.bump());
    let mut kids = vec![];
    for i in 0..l.pages.len() {
        let t = svg2pdf::usvg::Tree::from_str(&engrave::svg(l, i), &opt)?;
        let (chunk, root) = svg2pdf::to_chunk(&t, svg2pdf::ConversionOptions::default())
            .map_err(|e| e.to_string())?;
        let mut map = std::collections::HashMap::new();
        let chunk = chunk.renumber(|r| *map.entry(r).or_insert_with(|| next.bump()));
        let img = map[&root];
        let (pg, ct) = (next.bump(), next.bump());
        let pt = 72.0 / 25.4 * l.space_mm as f32;
        let (w, h) = (l.pages[i].w as f32 * pt, l.pages[i].h as f32 * pt);
        let mut p = doc.page(pg);
        p.media_box(Rect::new(0.0, 0.0, w, h))
            .parent(tree)
            .contents(ct);
        p.resources().x_objects().pair(Name(b"S"), img);
        p.finish();
        let mut c = Content::new();
        c.transform([w, 0.0, 0.0, h, 0.0, 0.0]).x_object(Name(b"S"));
        doc.stream(ct, &c.finish());
        doc.extend(&chunk);
        kids.push(pg);
    }
    doc.catalog(cat).pages(tree);
    doc.pages(tree).count(kids.len() as i32).kids(kids);
    Ok(doc.finish())
}
fn store(s: &Score, out: &str, o: &engrave::Options) -> Res<()> {
    match Path::new(out)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
    {
        "descant" => file::save(Path::new(out), s)?,
        "musicxml" | "xml" => fs::write(out, musicxml::export(s))?,
        "mid" => fs::write(out, midi::export(s))?,
        "pdf" => fs::write(out, pdf(&engrave::layout(s, o))?)?,
        "svg" => {
            let l = engrave::layout(s, o);
            for i in 0..l.pages.len() {
                fs::write(
                    if l.pages.len() == 1 {
                        out.into()
                    } else {
                        out.replace(".svg", &format!("-{}.svg", i + 1))
                    },
                    engrave::svg(&l, i),
                )?;
            }
        }
        x => return Err(format!("cannot write .{x} files").into()),
    }
    Ok(())
}
fn run() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let s: Vec<&str> = a.iter().map(String::as_str).collect();
    match s.as_slice() {
        ["convert", i, o, ..] => {
            let sc = load(i)?;
            store(&sc, o, &options(&sc, &a[3..])?)?;
        }
        ["check", i] => {
            let v = proof::check(&load(i)?);
            for x in &v {
                println!("bar {:<4} {}: {}", x.bar, x.part, x.message);
            }
            println!(
                "{}",
                if v.is_empty() {
                    "nothing to fix".into()
                } else {
                    format!("{} to look at", v.len())
                }
            );
        }
        ["chords", i, p] => {
            let sc = load(i)?;
            let part = sc
                .parts
                .iter()
                .find(|x| x.name.eq_ignore_ascii_case(p))
                .ok_or("no such part")?;
            for (t, c) in harmony::suggest(&sc, part.id, (0, 0)) {
                println!(
                    "{:>4}  {c}",
                    sc.bars().iter().position(|b| b.start == t).unwrap() + 1
                );
            }
        }
        ["play-notes", n, o] => {
            let v = entry::parse(n, 0, Pitch::new(0, 0, 5))?;
            let mut e = descant_engine::edit::Editor::new(Score {
                parts: vec![instruments::make(1, "Voice").unwrap()],
                ..Default::default()
            });
            e.write(1, (0, 0), 0, v)?;
            store(e.score(), o, &Default::default())?;
        }
        ["demo", d] => {
            fs::create_dir_all(d)?;
            for (n, sc, staff) in demo::all() {
                for x in ["descant", "musicxml", "mid", "pdf"] {
                    store(
                        &sc,
                        &format!("{d}/{n}.{x}"),
                        &engrave::Options {
                            staff_mm: staff,
                            ..Default::default()
                        },
                    )?;
                }
            }
        }
        ["bench"] => bench()?,
        ["--version" | "-V"] => println!("descant {}", env!("CARGO_PKG_VERSION")),
        [] | ["help" | "--help" | "-h"] => print!("{HELP}"),
        [x, ..] => {
            return Err(format!("cannot do \"{x}\" with that; run descant alone for help").into())
        }
    }
    Ok(())
}
fn bench() -> Res<()> {
    let time = |n: &str, f: &mut dyn FnMut()| {
        let mut v: Vec<f64> = (0..5)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        v.sort_by(f64::total_cmp);
        println!("{n:<34}{:>9.2} ms", v[2]);
    };
    let s = demo::symphony(600);
    let notes: usize = s
        .parts
        .iter()
        .flat_map(|p| p.voices.values())
        .map(|v| v.events.len())
        .sum();
    let o = engrave::Options {
        staff_mm: 3.8,
        paper: (279.4, 431.8),
        hide_empty: false,
        ..Default::default()
    };
    println!(
        "{} instruments, {} bars, {notes} notes, {} pages",
        s.parts.len(),
        s.bars().len(),
        engrave::layout(&s, &o).pages.len()
    );
    time("lay out every page", &mut || {
        engrave::layout(&s, &o);
    });
    let part = engrave::Options {
        parts: Some(vec![s.parts[0].id]),
        ..Default::default()
    };
    time("lay out one player's part", &mut || {
        engrave::layout(&s, &part);
    });
    let bytes = file::to_bytes(&s)?;
    println!("{:<34}{:>9.2} MB", "file size", bytes.len() as f64 / 1e6);
    time("save", &mut || {
        file::to_bytes(&s).unwrap();
    });
    time("open", &mut || {
        file::from_bytes(&bytes).unwrap();
    });
    let xml = musicxml::export(&s);
    time("write MusicXML", &mut || {
        musicxml::export(&s);
    });
    time("read MusicXML", &mut || {
        musicxml::import(xml.as_bytes()).unwrap();
    });
    let mut e = descant_engine::edit::Editor::new(s.clone());
    let v = entry::parse("c4", 0, Pitch::new(0, 0, 5))?;
    time("change one note, then undo", &mut || {
        e.write(1, (0, 0), Q * 40, v.clone()).unwrap();
        e.undo();
    });
    time("proofread", &mut || {
        proof::check(&s);
    });
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
