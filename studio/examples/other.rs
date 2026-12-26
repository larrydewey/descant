//! A second device to try sending songs with: agrees at once, sends every song in FOLDER, and says what it sees.
//! `cargo run --example other -- FOLDER [ADDRESS] [SECONDS]`
use descant_studio::Studio;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let secs = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(60);
    let mut s = Studio::new();
    let mut go = |c: Value| -> Value { serde_json::from_str(&s.run(&c.to_string())).unwrap() };
    go(json!({"do": "folder", "path": a[0]}));
    let v = go(json!({"do": "near", "on": true, "name": "Other device"}));
    println!("{}", v["near_by"]);
    let songs = go(json!({"do": "songs"}))["answer"].clone();
    let paths: Vec<Value> = songs
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["path"].clone())
        .collect();
    if let Some(to) = a.get(1).filter(|x| !x.is_empty()) {
        go(json!({"do": "near_call", "address": to}));
    }
    let (from, mut last, mut sent) = (Instant::now(), Value::Null, false);
    while from.elapsed() < Duration::from_secs(secs) {
        let v = go(json!({"do": "look"}))["near_by"].clone();
        if v != last {
            println!("{v}");
        }
        if v["link"]["agreed"] == false {
            go(json!({"do": "near_agree"}));
        }
        if v["link"]["ready"] == true && !sent {
            sent = true;
            go(json!({"do": "near_send", "paths": paths}));
        }
        last = v;
        std::thread::sleep(Duration::from_millis(50));
    }
}
