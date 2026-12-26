//! Two devices sending songs to each other over this machine's own network.
use descant_studio::Studio;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn go(s: &mut Studio, c: Value) -> Value {
    let v: Value = serde_json::from_str(&s.run(&c.to_string())).unwrap();
    assert!(v["error"].is_null(), "{c}: {}", v["error"]);
    v
}
fn device(name: &str) -> (Studio, PathBuf) {
    let dir = std::env::temp_dir().join(format!("descant-near-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut s = Studio::new();
    go(&mut s, json!({"do": "folder", "path": dir}));
    go(&mut s, json!({"do": "near", "on": true, "name": name}));
    (s, dir)
}
fn until(s: &mut Studio, what: &str, f: impl Fn(&Value) -> bool) -> Value {
    let from = Instant::now();
    loop {
        let v = go(s, json!({"do": "look"}))["near_by"].clone();
        if f(&v) {
            return v;
        }
        assert!(
            from.elapsed() < Duration::from_secs(10),
            "waited for {what}: {v}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn port(s: &mut Studio) -> String {
    let v = go(s, json!({"do": "look"}));
    let a = v["near_by"]["address"]
        .as_str()
        .unwrap_or("127.0.0.1")
        .to_string();
    let port = a.split(':').nth(1).unwrap_or("47474");
    format!("127.0.0.1:{port}")
}
fn titles(s: &mut Studio) -> Vec<String> {
    let v = go(s, json!({"do": "songs"}));
    let mut t: Vec<String> = v["answer"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            PathBuf::from(x["path"].as_str().unwrap())
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .into()
        })
        .collect();
    t.sort();
    t
}

#[test]
fn songs_go_both_ways_and_replace_nothing() {
    let (mut a, da) = device("Computer");
    let (mut b, db) = device("Phone");
    go(
        &mut a,
        json!({"do": "new", "title": "Waltz", "instruments": ["Flute"]}),
    );
    go(&mut a, json!({"do": "note", "step": 2}));
    go(&mut a, json!({"do": "save"}));
    go(
        &mut b,
        json!({"do": "new", "title": "Waltz", "instruments": ["Piano"]}),
    );
    let to = port(&mut b);
    go(&mut a, json!({"do": "near_call", "address": to}));
    let x = until(&mut a, "a connection", |v| !v["link"].is_null());
    let y = until(&mut b, "a connection", |v| !v["link"].is_null());
    assert_eq!(x["link"]["name"], "Phone");
    assert_eq!(y["link"]["name"], "Computer");
    assert_eq!(x["link"]["number"], y["link"]["number"]);

    // Nothing goes before both people have agreed.
    let song = json!([da.join("Waltz.descant")]);
    go(&mut a, json!({"do": "near_agree"}));
    let early = a.run(&json!({"do": "near_send", "paths": song}).to_string());
    assert!(early.contains("first say on both devices"));
    go(&mut b, json!({"do": "near_agree"}));
    until(&mut a, "agreement", |v| v["link"]["ready"] == true);
    until(&mut b, "agreement", |v| v["link"]["ready"] == true);

    go(&mut a, json!({"do": "near_send", "paths": song}));
    until(&mut a, "the song", |v| v["link"]["sent"] == 1);
    assert_eq!(titles(&mut b), ["Waltz", "Waltz 2"]);
    go(&mut a, json!({"do": "near_send", "paths": song}));
    until(&mut a, "the song again", |v| v["link"]["sent"] == 2);
    assert_eq!(titles(&mut b), ["Waltz", "Waltz 2"]);
    let got = until(&mut b, "news", |v| v["link"]["same"] == 1);
    assert_eq!(got["link"]["got"], json!(["Waltz 2"]));

    go(
        &mut b,
        json!({"do": "near_send", "paths": [db.join("Waltz.descant")]}),
    );
    until(&mut b, "the way back", |v| v["link"]["sent"] == 1);
    assert_eq!(titles(&mut a), ["Waltz", "Waltz 2"]);
    std::fs::write(da.join("Bad.descant"), b"not a song").unwrap();
    go(
        &mut a,
        json!({"do": "near_send", "paths": [da.join("Bad.descant")]}),
    );
    let v = until(&mut a, "a refusal", |v| {
        !v["link"]["trouble"].as_array().unwrap().is_empty()
    });
    assert!(v["link"]["trouble"][0].as_str().unwrap().starts_with("Bad"));

    go(&mut b, json!({"do": "near_leave"}));
    let v = until(&mut a, "the end", |v| v["link"].is_null());
    assert_eq!(v["error"], "The other device left.");
    drop((a, b));
    let _ = (std::fs::remove_dir_all(da), std::fs::remove_dir_all(db));
}
