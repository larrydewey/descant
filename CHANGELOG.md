# Changes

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
