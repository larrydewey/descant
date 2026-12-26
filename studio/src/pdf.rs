//! Pages as a PDF with the fonts and symbols inside it.
use descant_engine::engrave::{self, Layout};

pub fn pdf(l: &Layout) -> Result<Vec<u8>, String> {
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
        let t =
            svg2pdf::usvg::Tree::from_str(&engrave::svg(l, i), &opt).map_err(|e| e.to_string())?;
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
