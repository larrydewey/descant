//! Draws one page of any file that can be opened: `cargo run --example draw -- FILE OUT.svg [PAGE]`.
use descant_engine::{engrave, import};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (s, r) = import::open(&std::fs::read(&a[0]).unwrap()).unwrap();
    eprintln!("not carried over: {:?}", r.skipped);
    let l = engrave::layout(&s, &Default::default());
    let page = a.get(2).map_or(0, |x| x.parse().unwrap());
    std::fs::write(&a[1], engrave::svg(&l, page)).unwrap();
}
