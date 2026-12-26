//! A pretend keyboard plugged into the real MIDI system. Needs one, so it runs only when DESCANT_KEYS is set.
#![cfg(all(unix, feature = "device"))]
use descant_studio::Studio;
use midir::os::unix::VirtualOutput;
use serde_json::{json, Value};
use std::{thread::sleep, time::Duration};

#[test]
fn a_keyboard_writes_notes() {
    if std::env::var_os("DESCANT_KEYS").is_none() {
        return;
    }
    let ms = |n| sleep(Duration::from_millis(n));
    let mut s = Studio::new();
    s.run(&json!({"do": "new", "title": "", "instruments": ["Piano"], "bars": 4}).to_string());
    s.scan();
    let out = midir::MidiOutput::new("Test Piano").unwrap();
    let mut piano = out.create_virtual("Test Piano").unwrap();
    ms(100);
    s.scan();
    let look = |s: &mut Studio| -> Value {
        serde_json::from_str(&s.run(&json!({"do": "look"}).to_string())).unwrap()
    };
    assert!(look(&mut s)["keyboards"].to_string().contains("Test Piano"));
    for chord in [&[60u8][..], &[64], &[60, 64, 67]] {
        for k in chord {
            piano.send(&[0x90, *k, 80]).unwrap();
        }
        ms(60);
        s.pump();
        for k in chord {
            piano.send(&[0x80, *k, 0]).unwrap();
        }
        ms(60);
        s.pump();
    }
    let at = |s: &mut Studio, t: i64| {
        s.run(&json!({"do": "goto", "t": t}).to_string());
        look(s)["note"]["names"].clone()
    };
    assert_eq!(at(&mut s, 0), json!(["C4"]));
    assert_eq!(at(&mut s, 10080), json!(["E4"]));
    assert_eq!(at(&mut s, 20160), json!(["C4", "E4", "G4"]));
    drop(piano);
    ms(100);
    s.scan();
    assert!(!look(&mut s)["keyboards"].to_string().contains("Test Piano"));
}
