//! Plays any file that can be opened into a WAV file: `cargo run --release --example hear -- FILE OUT.wav`.
use descant_engine::import;
use descant_studio::sound;
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (s, _) = import::open(&std::fs::read(&a[0]).unwrap()).unwrap();
    let mut f = std::io::BufReader::new(std::fs::File::open("assets/sounds.sf2").unwrap());
    let font = Arc::new(rustysynth::SoundFont::new(&mut f).unwrap());
    std::fs::write(&a[1], sound::record(&s, &font, 44100).unwrap()).unwrap();
}
