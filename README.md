# Descant

A free app for writing music. This repository holds the music engine and a command-line tool; the computer and phone apps are built on top of the engine.

## Try it

    cargo build --release
    ./target/release/descant demo samples
    ./target/release/descant convert song.musicxml song.pdf
    ./target/release/descant convert score.descant trumpet.pdf --part "Trumpet in Bb"
    ./target/release/descant check score.musicxml

Run `descant` alone for every command.

## What is where

- `engine/src/model.rs`: the score. Music is stored by position, so bars, ties and rests are worked out, never typed.
- `engine/src/edit.rs`: every change, undo and redo, and takes.
- `engine/src/notate.rs`: positions to written notes.
- `engine/src/engrave.rs`: pages and the endless ribbon.
- `engine/src/musicxml.rs`, `midi.rs`, `file.rs`: files in and out.
- `engine/src/entry.rs`: typed notes. `harmony.rs`: chords. `proof.rs`: proofreading.
- `cli`: the command-line tool and the sample scores.

## Tests

    cargo test --release

Random editing sessions, random music and damaged files are part of the tests.

The tests also open every file of the MusicXML Test Suite, and thousands of deliberately damaged copies. To try a folder of your own scores, which reports every crash, change or loss:

    cargo run --release --example corpus -- FOLDER --verbose

## Not supported yet

Tremolos between two notes, instruments in different meters at the same time, guitar tab, percussion maps, figured bass, glissandos, and "D.S. al Fine" in playback (it prints as text). Importing a file that has notation Descant cannot keep reports each kind and how often it appeared.

## Borrowed work

Music symbols come from Bravura (c) Steinberg Media Technologies GmbH, and text from Source Serif 4 and Instrument Sans, all under the SIL Open Font License. The hymn tune and words date from 1551 and 1561. No MuseScore code is used. The test files in `engine/tests/musicxml` are the MusicXML Test Suite, under the MIT license kept beside them.

## License

MIT; see `LICENSE`. The bundled fonts keep their own license, in `assets/`.
