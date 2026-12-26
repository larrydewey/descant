package descant

import androidx.compose.ui.input.key.*

/** Something that can be done, by its plain name. The search box, the buttons and the keys all use these. */
class Command(val name: String, val keys: String = "", val also: String = "", val go: Desk.() -> Unit)

private fun art(name: String, id: String, also: String = "", keys: String = "") = Command(name, keys, also) { run("art", "name" to id) }
private fun simple(name: String, id: String, keys: String = "", also: String = "") = Command(name, keys, also) { run(id) }

val lengths = listOf(1 to "Whole note", 2 to "Half note", 4 to "Quarter note", 8 to "Eighth note", 16 to "Sixteenth note", 32 to "Thirty-second note")
val dynamics = listOf("ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "sfz", "fp")
val keyNames = listOf("C♭", "G♭", "D♭", "A♭", "E♭", "B♭", "F", "C", "G", "D", "A", "E", "B", "F♯", "C♯")
val minorNames = listOf("A♭", "E♭", "B♭", "F", "C", "G", "D", "A", "E", "B", "F♯", "C♯", "G♯", "D♯", "A♯")
fun keyName(k: Int) = "${keyNames[k + 7]} major, ${minorNames[k + 7]} minor"
val clefs = listOf("Treble" to "Treble clef", "Bass" to "Bass clef", "Alto" to "Alto clef", "Tenor" to "Tenor clef", "Treble8" to "Treble clef, octave lower", "Treble8Up" to "Treble clef, octave higher", "Bass8" to "Bass clef, octave lower")

val jumps = listOf(
    "Segno" to "the sign to go back to", "Coda" to "where the ending begins", "To Coda" to "leave from here for the ending", "Fine" to "the end, after going back",
    "D.C." to "back to the start", "D.C. al Fine" to "back to the start, then until Fine", "D.C. al Coda" to "back to the start, then the coda",
    "D.S." to "back to the sign", "D.S. al Fine" to "back to the sign, then until Fine", "D.S. al Coda" to "back to the sign, then the coda",
)
/** The instruments of a drum set, and some that stand beside it. */
val pads = listOf(
    36 to "Bass drum", 38 to "Snare", 42 to "Hi-hat", 46 to "Open hi-hat", 44 to "Hi-hat foot", 51 to "Ride", 49 to "Crash", 37 to "Side stick",
    50 to "High tom", 47 to "Middle tom", 45 to "Low tom", 43 to "Floor tom", 53 to "Ride bell", 54 to "Tambourine", 56 to "Cowbell", 81 to "Triangle",
)

val commands: List<Command> = buildList {
    add(Command("Play or stop", "Space", "listen hear") { togglePlay() })
    add(Command("Play from the start", "Shift Space", "beginning") { run("play", "from_start" to true) })
    add(Command("Repeat what is selected while playing", "", "loop") { again = !again })
    add(Command("Metronome", "", "click beat") { run("metronome", "on" to !state.metronome) })
    add(Command("Try another version of these bars", "T", "new take alternative idea") { run("new_take") })
    add(Command("Hum a tune", "", "sing microphone voice record") { hum() })
    add(Command("Record from a keyboard in time", "", "midi play live") { run("record", "on" to !state.recording) })
    add(simple("Undo", "undo", "Ctrl Z"))
    add(simple("Redo", "redo", "Ctrl Shift Z"))
    add(simple("Copy", "copy", "Ctrl C"))
    add(simple("Cut", "cut", "Ctrl X"))
    add(simple("Paste", "paste", "Ctrl V"))
    add(simple("Select everything", "all", "Ctrl A"))
    add(Command("Delete", "Delete", "remove clear erase") { run("delete") })
    for ((b, n) in lengths) add(Command(n, b.toString(), "length duration") { run("length", "base" to b) })
    add(simple("Dotted note", "dot", ".", "length longer"))
    add(simple("Triplet", "triplet", "N", "tuplet three"))
    add(simple("Rest", "rest", "R", "silence"))
    add(Command("Sharp", "#", "raise accidental") { run("alter", "by" to 1) })
    add(Command("Flat", "-", "lower accidental") { run("alter", "by" to -1) })
    add(Command("Natural", "=", "accidental") { run("alter", "by" to 0) })
    add(simple("Tie", "tie", "~", "hold join"))
    add(simple("Slur", "slur", "S", "smooth legato phrase"))
    add(art("Staccato", "Staccato", "short dot"))
    add(art("Very short", "Staccatissimo", "staccatissimo wedge"))
    add(art("Tenuto", "Tenuto", "hold line"))
    add(art("Accent", "Accent", "louder"))
    add(art("Strong accent", "Marcato", "marcato"))
    add(art("Hold", "Fermata", "fermata pause"))
    add(art("Trill", "Trill", "ornament"))
    add(art("Turn", "Turn", "ornament"))
    add(art("Upside-down turn", "InvertedTurn", "ornament"))
    add(art("Mordent", "Mordent", "ornament"))
    add(art("Short trill", "ShortTrill", "ornament"))
    add(art("Rolled chord", "Arpeggio", "arpeggio"))
    add(art("Breath mark", "Breath", "comma"))
    add(art("Break", "Caesura", "caesura railroad tracks"))
    add(simple("Grace note", "grace", "", "small ornament acciaccatura"))
    for (n in 1..3) add(Command("Tremolo, $n ${if (n == 1) "stroke" else "strokes"}", "", "shake repeat") { run("tremolo", "n" to n) })
    for (n in 1..3) add(Command("Tremolo with the next note, $n ${if (n == 1) "stroke" else "strokes"}", "", "back and forth shake two notes") { run("pair", "n" to n) })
    for ((d, n) in dynamics.zip(listOf("Softest", "Very soft", "Soft", "Medium soft", "Medium loud", "Loud", "Very loud", "Loudest", "Sudden accent", "Loud then soft")))
        add(Command("$n ($d)", "", "dynamic volume") { run("dynamic", "text" to d) })
    add(Command("Get louder", "<", "crescendo hairpin") { run("hairpin", "grow" to true) })
    add(Command("Get softer", ">", "decrescendo diminuendo hairpin") { run("hairpin", "grow" to false) })
    add(Command("Get louder, in words (cresc.)", "", "crescendo dashes") { run("hairpin", "grow" to true, "words" to true) })
    add(Command("Get softer, in words (dim.)", "", "diminuendo dashes") { run("hairpin", "grow" to false, "words" to true) })
    add(simple("Pedal", "pedal", "", "piano sustain"))
    add(Command("Octave higher (8va)", "", "line") { run("octave", "shift" to 1) })
    add(Command("Octave lower (8vb)", "", "line") { run("octave", "shift" to -1) })
    add(Command("Words under the notes", "L", "lyrics sing text") { wantWords++ })
    add(Command("Chord name", "K", "harmony symbol guitar") { wantChord++ })
    add(Command("Suggest chords", "", "harmony accompany") { find(Desk.Dialog.Suggest) })
    add(Command("Move up an octave", "Ctrl ↑", "transpose") { run("shift", "steps" to 7) })
    add(Command("Move down an octave", "Ctrl ↓", "transpose") { run("shift", "steps" to -7) })
    for ((name, i) in listOf("a half step" to (1 to 1), "a whole step" to (1 to 2), "a minor third" to (2 to 3), "a major third" to (2 to 4), "a fourth" to (3 to 5), "a fifth" to (4 to 7))) {
        add(Command("Transpose up $name, key and all", "", "higher") { run("transpose", "steps" to i.first, "semis" to i.second, "with_key" to true) })
        add(Command("Transpose down $name, key and all", "", "lower") { run("transpose", "steps" to -i.first, "semis" to -i.second, "with_key" to true) })
    }
    for (k in -7..7) add(Command("Key: ${keyName(k)}", "", "signature sharps flats") { run("key", "fifths" to k) })
    for ((n, d) in listOf(4 to 4, 3 to 4, 2 to 4, 2 to 2, 6 to 8, 9 to 8, 12 to 8, 3 to 8, 5 to 4, 7 to 8, 5 to 8, 6 to 4, 3 to 2))
        add(Command("Meter: $n/$d", "", "time signature beats") { run("meter", "num" to n, "den" to d) })
    for ((n, d) in listOf(4 to 4, 3 to 4, 2 to 4, 2 to 2, 6 to 8, 9 to 8, 12 to 8))
        add(Command("Meter for this instrument only: $n/$d", "", "time signature own different polymeter") { run("meter", "num" to n, "den" to d, "own" to true) })
    add(Command("Meter of the others again", "", "time signature own remove") { run("meter", "num" to 0, "den" to 0, "own" to true) })
    for ((sign, about) in jumps) add(Command("$sign: $about", "", "jump go back repeat sign") { run("jump", "text" to sign) })
    add(Command("Remove the jumps at these bars", "", "segno coda fine ds dc") { run("jump", "text" to "") })
    for ((k, n) in pads) add(Command("Strike: $n", "", "drum percussion") { run("drum", "key" to k) })
    for ((id, n) in clefs) add(Command(n, "", "change") { run("clef", "name" to id) })
    add(Command("Repeat these bars", "", "repeat sign barline") { run("barline", "kind" to "repeat") })
    add(Command("Double barline", "", "section") { run("barline", "kind" to "double") })
    add(Command("Plain barline", "", "remove repeat") { run("barline", "kind" to "none") })
    add(Command("First ending", "", "volta bracket") { run("ending", "numbers" to listOf(1)) })
    add(Command("Second ending", "", "volta bracket") { run("ending", "numbers" to listOf(2)) })
    add(Command("Remove ending", "", "volta bracket") { run("ending", "numbers" to emptyList<Int>()) })
    add(Command("Add a bar after this one", "", "measure insert") { run("add_bars", "n" to 1) })
    add(Command("Add a bar before this one", "", "measure insert") { run("add_bars", "n" to 1, "before" to true) })
    add(Command("Add 8 bars after this one", "", "measures insert") { run("add_bars", "n" to 8) })
    add(Command("Delete these bars", "", "measure remove") { run("delete_bars") })
    add(Command("Instruments", "", "players parts add remove voices staff") { dialog = Desk.Dialog.Players })
    add(Command("Show every instrument as it sounds", "", "concert pitch transposing") { run("concert", "on" to !state.concert) })
    add(Command("Proofread", "", "check mistakes range parallels") { find(Desk.Dialog.Proof) })
    add(Command("Title and composer", "", "name rename") { dialog = Desk.Dialog.Title })
    add(Command("Print", "Ctrl P", "paper pdf") { printPage() })
    add(Command("Save as PDF", "", "export print share") { export("pdf") })
    add(Command("Save as MusicXML", "", "export share musescore finale sibelius dorico") { export("musicxml") })
    add(Command("Save as MIDI", "", "export share") { export("mid") })
    add(Command("Save a recording (WAV)", "", "export audio sound share") { export("wav") })
    add(Command("Save a copy", "", "export descant file backup") { export("descant") })
    add(Command("Send songs to another device", "", "transfer share phone computer wifi") { near() })
    add(Command("Sketch", "Ctrl 1", "view ribbon write") { show(Desk.Tab.Sketch) })
    add(Command("Page and room", "Ctrl 2", "view print layout mixer players sound") { show(Desk.Tab.Page) })
    add(Command("Make everything larger", "Ctrl +", "zoom bigger text size") { resize(1) })
    add(Command("Make everything smaller", "Ctrl -", "zoom text size") { resize(-1) })
    add(Command("Usual size", "Ctrl 0", "zoom reset text") { resize(0) })
    add(Command("Every shortcut", "F1", "help keys keyboard") { dialog = Desk.Dialog.Keys })
}
fun Desk.show(t: Desk.Tab) { tab = t; refresh() }

fun search(q: String): List<Command> {
    val words = q.lowercase().split(' ').filter { it.isNotBlank() }
    if (words.isEmpty()) return commands
    return commands.mapNotNull { c ->
        val name = c.name.lowercase()
        val all = "$name ${c.also}"
        if (words.all { it in all }) c to when { name.startsWith(words[0]) -> 0; words.all { it in name } -> 1; else -> 2 } else null
    }.sortedBy { it.second }.map { it.first }
}

private fun digit(k: Key): Int? = when (k) {
    Key.One, Key.NumPad1 -> 1; Key.Two, Key.NumPad2 -> 2; Key.Three, Key.NumPad3 -> 3; Key.Four, Key.NumPad4 -> 4
    Key.Six, Key.NumPad6 -> 6; Key.Eight, Key.NumPad8 -> 8; else -> null
}
private val letters = listOf(Key.C, Key.D, Key.E, Key.F, Key.G, Key.A, Key.B)

/** Keys that work on every screen, even while typing. */
fun Desk.sizeKey(e: KeyEvent): Boolean {
    if (e.type != KeyEventType.KeyDown || !(e.isCtrlPressed || e.isMetaPressed)) return false
    when (e.key) {
        Key.Equals, Key.Plus, Key.NumPadAdd -> resize(1)
        Key.Minus, Key.NumPadSubtract -> resize(-1)
        Key.Zero, Key.NumPad0 -> resize(0)
        else -> return false
    }
    return true
}
/** Keys work at any time; there is no mode to enter first. */
fun Desk.key(e: KeyEvent): Boolean {
    if (e.type != KeyEventType.KeyDown || !open || dialog != null) return false
    val ctrl = e.isCtrlPressed || e.isMetaPressed
    val shift = e.isShiftPressed
    if (ctrl) {
        when (e.key) {
            Key.Z -> run(if (shift) "redo" else "undo")
            Key.Y -> run("redo")
            Key.C -> run("copy")
            Key.X -> run("cut")
            Key.V -> run("paste")
            Key.A -> run("all")
            Key.K, Key.F -> dialog = Desk.Dialog.Search
            Key.P -> printPage()
            Key.S -> notice = "Everything is saved as you go" to false
            Key.One -> show(Desk.Tab.Sketch)
            Key.Two -> show(Desk.Tab.Page)
            Key.DirectionUp -> run("shift", "steps" to 7)
            Key.DirectionDown -> run("shift", "steps" to -7)
            Key.DirectionLeft -> run("move", "by" to -1, "unit" to "bar", "extend" to shift)
            Key.DirectionRight -> run("move", "by" to 1, "unit" to "bar", "extend" to shift)
            Key.MoveHome -> run("move", "by" to -1, "unit" to "end", "extend" to shift)
            Key.MoveEnd -> run("move", "by" to 1, "unit" to "end", "extend" to shift)
            else -> return false
        }
        return true
    }
    when (e.key) {
        Key.Spacebar -> if (shift) run("play", "from_start" to true) else togglePlay()
        Key.DirectionLeft -> run("move", "by" to -1, "extend" to shift)
        Key.DirectionRight -> run("move", "by" to 1, "extend" to shift)
        Key.DirectionUp -> if (e.isAltPressed) run("shift", "steps" to 0, "semis" to 1) else run("shift", "steps" to 1)
        Key.DirectionDown -> if (e.isAltPressed) run("shift", "steps" to 0, "semis" to -1) else run("shift", "steps" to -1)
        Key.PageUp -> run("staff", "by" to -1)
        Key.PageDown -> run("staff", "by" to 1)
        Key.MoveHome -> run("move", "by" to -1, "unit" to "end", "extend" to shift)
        Key.MoveEnd -> run("move", "by" to 1, "unit" to "end", "extend" to shift)
        Key.Backspace -> run("delete", "back" to true)
        Key.Delete -> run("delete")
        Key.Escape -> { if (playing) run("stop"); run("clear") }
        Key.F1 -> dialog = Desk.Dialog.Keys
        else -> {
            // Where the letter typed is unknown, go by the key.
            val typed = e.utf16CodePoint.takeIf { it in 33..126 }?.toChar() ?: when (e.key) {
                Key.Slash -> '/'; Key.Period -> if (shift) '>' else '.'; Key.Comma -> if (shift) '<' else ','
                Key.Minus, Key.NumPadSubtract -> '-'; Key.Equals -> if (shift) '+' else '='; Key.Grave -> '~'; else -> ' '
            }
            when (typed) {
                '#', '+' -> { run("alter", "by" to 1); return true }
                '-', '_' -> { run("alter", "by" to -1); return true }
                '=' -> { run("alter", "by" to 0); return true }
                '~', '`' -> { run("tie"); return true }
                '<' -> { run("hairpin", "grow" to true); return true }
                '>' -> { run("hairpin", "grow" to false); return true }
                '.' -> { run("dot"); return true }
                '/', '?' -> { dialog = Desk.Dialog.Search; return true }
            }
            if (e.isAltPressed) return false
            val step = letters.indexOf(e.key)
            val n = digit(e.key)
            when {
                step >= 0 -> run("note", "step" to step, "chord" to shift)
                n != null && !shift -> run("digit", "n" to n)
                e.key == Key.R -> run("rest")
                e.key == Key.N -> run("triplet")
                e.key == Key.S -> run("slur")
                e.key == Key.T -> run("new_take")
                e.key == Key.L -> wantWords++
                e.key == Key.K -> wantChord++
                else -> return false
            }
        }
    }
    return true
}
