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

## Not supported yet

Grace notes, clef changes mid-staff, first and second endings, guitar tab, percussion maps, cues, and ornaments other than trills. Importing a file that has them reports each one.

## Borrowed work

Music symbols come from Bravura (c) Steinberg Media Technologies GmbH, and text from Source Serif 4 and Instrument Sans, all under the SIL Open Font License. The hymn tune and words date from 1551 and 1561. No MuseScore code is used.

## License

MIT; see `LICENSE`. The bundled fonts keep their own license, in `assets/`.
