# Descant

A free app for writing music, for people with a tune in their head. No accounts, no ads, no tracking, and nothing leaves your computer.

- **Sketch** on one endless line of music. Type letters to write notes; there is no mode to turn on first.
- **Takes**: keep several versions of the same bars and switch between them while listening.
- **Page and room**: see the printed page, and drag the players around a room instead of using a mixer.
- **Hum** a tune into the microphone, or play a MIDI keyboard, and it is written down.
- Words, chords, chord suggestions, proofreading, transposing instruments, parts, PDF, MusicXML, MIDI and recordings.

![The sketch screen](docs/sketch.png)

## Get it

Downloads for Linux, Windows and macOS are under [Releases](https://github.com/larrydewey/descant/releases). They are early versions and are not signed yet, so:

- **Windows** says "Windows protected your PC". Choose *More info*, then *Run anyway*.
- **macOS** refuses the first time. Open *System Settings*, *Privacy & Security*, and choose *Open Anyway*.
- **Linux**: install the `.deb`, or unpack the `.tar.gz` and run `Descant/install.sh`, which needs no administrator rights.

Songs are kept in a `Descant` folder in your documents, and save themselves as you write. Press `F1` for every shortcut, or `/` to find anything by name.

## Build it

You need Rust, Java 21 and Python 3. On Linux also the ALSA headers (`libasound2-dev`, or `alsa-lib`).

    cargo build --release
    python3 tools/get_sounds.py        # once: 120 MB, for the instrument sounds
    cd app && ./gradlew :desktop:run

The Android app also needs the Android SDK (platform 37.2 and an NDK), with `ANDROID_HOME` set:

    tools/phone.sh
    cd app && ./gradlew -Pphone :android:installDebug

There is a command-line tool too:

    ./target/release/descant demo samples
    ./target/release/descant convert song.musicxml song.pdf
    ./target/release/descant convert score.descant trumpet.pdf --part "Trumpet in Bb"
    ./target/release/descant check score.musicxml

## What is where

- `engine/src/model.rs`: the score. Music is stored by position, so bars, ties and rests are worked out, never typed.
- `engine/src/edit.rs`: every change, undo and redo, and takes.
- `engine/src/notate.rs`: positions to written notes.
- `engine/src/engrave.rs`: pages and the endless ribbon.
- `engine/src/musicxml.rs`, `midi.rs`, `file.rs`: files in and out.
- `engine/src/entry.rs`: typed notes. `harmony.rs`: chords. `proof.rs`: proofreading.
- `studio`: everything the app does that is not a screen: the open song, commands, sound, humming, PDF.
- `bridge`: the few native methods that connect the studio to Kotlin.
- `app/ui`: the screens, in Kotlin with Compose, shared by every kind of device. `app/desktop`: the computer app and its packages. `app/android`: the Android app.
- `cli`: the command-line tool.
- `tools`: fetching the sounds, and trying a finished app on a pretend screen.

## Tests

    cargo test --release
    cd app && ./gradlew :ui:jvmTest

The second one uses the real screens with a pretend mouse and keyboard. Random editing sessions, random music and damaged files are part of the tests.

The tests also open every file of the MusicXML Test Suite, and thousands of deliberately damaged copies. To try a folder of your own scores, which reports every crash, change or loss:

    cargo run --release --example corpus -- FOLDER --verbose

## Not supported yet

Tremolos between two notes, instruments in different meters at the same time, guitar tab, percussion maps, figured bass, glissandos, and "D.S. al Fine" in playback (it prints as text). MIDI files can be written but not read. Importing a file that has notation Descant cannot keep reports each kind and how often it appeared.

## Borrowed work

Music symbols come from Bravura (c) Steinberg Media Technologies GmbH, and text from Source Serif 4 and Instrument Sans, all under the SIL Open Font License. The instruments are from FluidR3 GM by Frank Wen, under the MIT license. The hymn tune and words date from 1551 and 1561. No MuseScore code is used. The test files in `engine/tests/musicxml` are the MusicXML Test Suite, under the MIT license kept beside them.

## License

MIT; see `LICENSE`. The fonts and sounds keep their own licenses, in `assets/`.
