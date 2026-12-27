# Changes

## 0.3.0

**New**

- **An orchestra of real recordings.** Strings, winds, brass, harp, timpani and percussion are now recorded instruments, tuned and evened out one by one. Short, plucked and trembling notes, and muted trumpets and horns, have recordings of their own. Pianos, organs, voices, guitars and saxophones are still the earlier sounds.
- **Playing that follows the page**: crescendos really grow, slurs join, and trills, turns, rolled chords, and "pizz." are played.
- **Opens MuseScore files** (`.mscz` and `.mscx`, from MuseScore 2, 3 and 4) and **MIDI files**, as well as MusicXML
- **Jumps**: "D.C.", "D.S.", "To Coda", "Coda", "Segno" and "Fine" can be written, and playback follows them
- **Send songs to another device** on the same network, straight and encrypted. Both people compare a six-digit number first, and nothing that arrives replaces a song.
- **Drums**: a drum set with a button for every instrument, and percussion staves in every kind of file
- Tremolos between two notes, "cresc. - - -" and "dim. - - -", slurs on small notes, and a meter for one instrument that differs from the others

**Before you start**

- The downloads are larger, about 300 MB, because of the recordings.
- They are not signed, so Windows and macOS warn before running them. `SHA256SUMS` lists their checksums.
- Songs saved by this version do not open in 0.2.0.
- Quartets are played by string sections, except for a lone violin: there are no free solo recordings of the viola and cello yet.
- Humming, MIDI keyboards and sending songs have been tried only with pretend singers, keys and devices. Reports are welcome.
- The Android app is a **test build** (`Descant-0.3.0-android-test.apk`) for 64-bit phones, tried only on an emulator. It is signed with a temporary key, so a later signed version cannot update it: send your songs to another device before you uninstall it, because uninstalling deletes them. There is no iPhone app.
- Guitar tab, figured bass, bowings and fingerings are not kept. What a file loses on opening is listed.

## 0.2.0

The computer app, for Linux, Windows and macOS.

- **Sketch**: an endless line of music. Letters write notes, numbers set lengths, arrows move them; the mouse works for everything too. The options for whatever is selected sit beside it, and one search box finds every command by its plain name.
- **Takes**: several versions of the same bars, side by side, to hear and choose between
- **Page and room**: printed pages, and players you drag around a living room, concert hall, chapel or cathedral
- **Sound**: 37 instruments, a metronome, speed from 40 to 160 percent, and any player brought out in front
- **Hum it**, or play a MIDI keyboard, step by step or in time
- Words, chords, chord suggestions you approve, and proofreading
- Saves as you write. Shares PDF, parts, MusicXML, MIDI and recordings.

**Before you start**

- The downloads are not signed, so Windows and macOS warn before running them. `SHA256SUMS` lists their checksums.
- Humming and MIDI keyboards have been tried only on Linux with pretend ones, not with real voices and keys. Reports are welcome.
- An Android app is in the source and works on the emulator, but has no download yet. There is no iPhone app.
- MIDI files can be written but not opened, and "D.S." and "D.C." print but do not play.

## 0.1.0

First pre-release: the music engine and its command-line tool. There is no app with a screen yet, and nothing plays sound; MIDI export works.

The downloads are not signed, so Windows and macOS warn before running them. `SHA256SUMS` lists their checksums.

**Works**

- Opens and writes MusicXML, prints clean PDF and SVG scores and parts, and writes MIDI
- Grace notes, cues, clef changes, numbered endings, back-to-back repeats, pedal, octave lines, rolled chords, tremolo, turns, mordents, breath marks and caesuras
- Bars that are shorter or longer than their meter, including bars split by a repeat
- Tried on 1,462 songs from the CC0 OpenScore Lieder collection and the MusicXML Test Suite: every file opens, and what Descant keeps comes back the same after export and import. Notation it cannot keep is reported.

**Known gaps**

- Tremolos between two notes, instruments in different meters at once, guitar tab, percussion maps and figured bass
- "D.S." and "D.C." print as text but playback does not follow them
- Dense piano writing can still print a few accidentals too close together
- MusicXML from Sibelius, Dorico and Finale has had little testing
