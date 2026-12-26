package descant

import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.interaction.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.focus.*
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.*
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.*
import kotlin.math.roundToInt

/** A thin handle for a long ribbon. */
@Composable fun Bar(scroll: ScrollState, modifier: Modifier = Modifier) {
    BoxWithConstraints(modifier.fillMaxWidth().height(14.dp).padding(3.dp)) {
        val wide = constraints.maxWidth.toFloat()
        if (scroll.maxValue <= 0 || scroll.maxValue == Int.MAX_VALUE) return@BoxWithConstraints
        val size = (wide * wide / (wide + scroll.maxValue)).coerceAtLeast(48f)
        val source = remember { MutableInteractionSource() }
        val hover by source.collectIsHoveredAsState()
        Box(
            Modifier.offset { IntOffset(((wide - size) * scroll.value / scroll.maxValue).roundToInt(), 0) }
                .width(with(androidx.compose.ui.platform.LocalDensity.current) { size.toDp() }).fillMaxHeight()
                .hoverable(source).background(if (hover) Ink.soft else Ink.line.copy(alpha = 0.7f), RoundedCornerShape(50))
                .draggable(rememberDraggableState { scroll.dispatchRawDelta(it * scroll.maxValue / (wide - size)) }, Orientation.Horizontal)
        )
    }
}

/** A note as it is written, for buttons. */
@Composable fun NoteIcon(symbols: Symbols, base: Int, color: Color, modifier: Modifier = Modifier.size(26.dp, 32.dp)) = Canvas(modifier) {
    val k = size.height / 48f
    translate(size.width / 2 - 6f * k, size.height * if (base == 1) 0.5f else 0.86f) {
        scale(k, k, Offset.Zero) {
            drawPath(symbols[when (base) { 1 -> "head1"; 2 -> "head2"; else -> "head4" }], color)
            if (base > 1) drawLine(color, Offset(11.2f, -1.5f), Offset(11.2f, -34f), 1.4f)
            if (base >= 8) translate(10.6f, -34f) { drawPath(symbols["fu$base"], color) }
        }
    }
}
/** Any music symbol in the middle of a button. */
@Composable fun SymbolIcon(symbols: Symbols, name: String, color: Color, scale: Float = 1f, modifier: Modifier = Modifier.size(26.dp)) = Canvas(modifier) {
    val p = symbols[name]
    val b = p.getBounds()
    val k = 0.85f * density * scale
    translate(size.width / 2 - b.center.x * k, size.height / 2 - b.center.y * k) { scale(k, k, Offset.Zero) { drawPath(p, color) } }
}

@Composable fun Sketch(desk: Desk, pen: Pen, modifier: Modifier = Modifier) = BoxWithConstraints(modifier) {
    val below = minOf(348.dp, maxHeight * 0.52f)
    Column(Modifier.fillMaxSize()) {
        Ribbon(desk, pen, Modifier.fillMaxWidth().weight(1f))
        Row(Modifier.fillMaxWidth().height(below)) {
            CompositionLocalProvider(LocalKey provides if (this@BoxWithConstraints.maxWidth < 1380.dp) 36.dp else 42.dp) { Beside(desk, Modifier.weight(1f).fillMaxHeight()) }
            Takes(desk, pen, Modifier.weight(1f).fillMaxHeight())
        }
    }
}

/** Options for whatever is selected. */
@OptIn(ExperimentalLayoutApi::class)
@Composable fun Beside(desk: Desk, modifier: Modifier) {
    val s = desk.state
    val y = desk.symbols
    Column(modifier.verticalScroll(rememberScrollState()).padding(start = 32.dp, end = 24.dp, top = 18.dp, bottom = 16.dp), Arrangement.spacedBy(10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Where(desk)
        }
        val has = s.note != null || s.sel != null
        // The buttons show the selected note, or else what the next one will be.
        val (base, dots, triplet) = s.note?.takeIf { s.sel == null }?.let { shape(it.dur) } ?: Triple(s.base, s.dots, s.triplet)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Group {
            for ((b, n) in lengths) Key(n, { desk.run("length", "base" to b) }, on = base == b, shortcut = "$b") { NoteIcon(y, b, it) }
            Key("Dotted", { desk.run("dot") }, on = dots > 0, shortcut = ".") { SymbolIcon(y, "dot", it, 1.3f) }
            Key("Triplet", { desk.run("triplet") }, on = triplet, shortcut = "N") { Say("3", size = 20, color = it, weight = FontWeight.Bold) }
            Key("Rest", { desk.run("rest") }, shortcut = "R") { SymbolIcon(y, "rest4", it, 0.95f) }
            }
            Group {
            Key("Sharp", { desk.run("alter", "by" to 1) }, enabled = has, shortcut = "#") { SymbolIcon(y, "acc1", it) }
            Key("Flat", { desk.run("alter", "by" to -1) }, enabled = has, shortcut = "-") { SymbolIcon(y, "accm1", it) }
            Key("Natural", { desk.run("alter", "by" to 0) }, enabled = has, shortcut = "=") { SymbolIcon(y, "acc0", it) }
            Key("Tie", { desk.run("tie") }, on = s.note?.tie == true, enabled = has, shortcut = "~") { c -> Curve(c, 0.5f) }
            Key("Slur", { desk.run("slur") }, on = s.note?.slur == true, enabled = has, shortcut = "S") { c -> Curve(c, 0.9f) }
            }
            Group {
            for ((id, name, sign) in listOf(Triple("Staccato", "Short", "stacc"), Triple("Tenuto", "Full length", "ten"), Triple("Accent", "Accent", "accent"), Triple("Marcato", "Strong accent", "marc"), Triple("Fermata", "Hold", "fermata"), Triple("Trill", "Trill", "trill"), Triple("Arpeggio", "Rolled chord", "arp")))
                Key(name, { desk.run("art", "name" to id) }, on = s.note?.arts?.contains(id) == true, enabled = has) { SymbolIcon(y, sign, it, if (sign in listOf("stacc", "ten")) 1.9f else if (sign == "fermata") 0.9f else 1.35f) }
            }
            Group {
            for (d in listOf("pp", "p", "mp", "mf", "f", "ff"))
                Key("Play it $d", { desk.run("dynamic", "text" to d) }, on = s.marks.any { it.kind == "dynamic" && it.text == d }) { DynamicIcon(y, d, it) }
            Key("Get louder", { desk.run("hairpin", "grow" to true) }, on = false, shortcut = "<") { c -> Hairpin(c, true) }
            Key("Get softer", { desk.run("hairpin", "grow" to false) }, on = false, shortcut = ">") { c -> Hairpin(c, false) }
            }
        }
        if (s.drums && !desk.platform.phone) Pads(desk, Modifier.fillMaxWidth().height(96.dp))
        else if (!desk.platform.phone) Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.Bottom) {
            WordsBox(desk, Modifier.weight(1.3f))
            ChordBox(desk, Modifier.weight(1f))
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Pill("Find anything", { desk.dialog = Desk.Dialog.Search })
            Say("Letters write notes. Press / to find any sign or command.", size = 14, color = Ink.soft)
        }
    }
}
@OptIn(ExperimentalLayoutApi::class)
@Composable private fun Group(content: @Composable FlowRowScope.() -> Unit) =
    FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalArrangement = Arrangement.spacedBy(4.dp), content = content)
/** The written length: 4 for a quarter note, how many dots, and whether it is in a triplet. */
private fun shape(d: Long): Triple<Int, Int, Boolean>? {
    for ((b, _) in lengths) {
        val n = 40320L / b
        when (d) {
            n -> return Triple(b, 0, false)
            n * 3 / 2 -> return Triple(b, 1, false)
            n * 7 / 4 -> return Triple(b, 2, false)
            n * 2 / 3 -> return Triple(b, 0, true)
        }
    }
    return null
}
@Composable fun Curve(c: Color, high: Float) = Canvas(Modifier.size(26.dp)) {
    drawPath(Path().apply {
        moveTo(size.width * 0.08f, size.height * 0.62f)
        quadraticTo(size.width / 2, size.height * (0.6f - high * 0.72f), size.width * 0.92f, size.height * 0.62f)
        quadraticTo(size.width / 2, size.height * (0.74f - high * 0.72f), size.width * 0.08f, size.height * 0.62f)
    }, c)
}
@Composable private fun Hairpin(c: Color, grow: Boolean) = Canvas(Modifier.size(26.dp)) {
    val (a, b) = if (grow) 0f to size.width else size.width to 0f
    for (d in listOf(-1, 1)) drawLine(c, Offset(a, size.height / 2), Offset(b, size.height / 2 + d * size.height * 0.26f), 1.8f * density)
}
@Composable fun DynamicIcon(symbols: Symbols, text: String, c: Color) = Canvas(Modifier.size(38.dp, 26.dp)) {
    val wide = mapOf('p' to 12.7f, 'm' to 16.5f, 'f' to 10f)
    val k = 0.95f * density
    val total = text.sumOf { wide[it]!!.toDouble() }.toFloat() * k
    var x = (size.width - total) / 2
    for (ch in text) {
        translate(x, size.height * 0.62f) { scale(k, k, Offset.Zero) { drawPath(symbols["dyn$ch"], c) } }
        x += wide[ch]!! * k
    }
}
@Composable private fun Where(desk: Desk) {
    val s = desk.state
    val part = s.parts.firstOrNull { it.id == s.caret.part }
    val title = when {
        part == null -> "No instruments"
        s.sel != null -> "Selected passage"
        s.note != null && s.note.drums.isNotEmpty() -> s.note.names.singleOrNull() ?: "${s.note.names.size} together"
        s.note != null -> s.note.names.joinToString(" ") { it.dropLastWhile(Char::isDigit).replace("#", "♯").replace("b", "♭") }
        else -> "Ready to write"
    }
    Heading(title, size = 24)
    val place = if (part == null) "" else if (s.sel != null) part.name else "${part.name}, bar ${s.bar}, beat ${beat(s.beat)}"
    Say(place, color = Ink.soft, lines = 1)
    Spacer(Modifier.width(4.dp))
    if (part != null && part.voices.size > 1 || s.caret.voice > 0) {
        val now = listOf(s.caret.staff, s.caret.voice)
        Choice(now, part!!.voices.map { it.lane to it.name }, { l ->
            if (l[0] != s.caret.staff) desk.run("staff", "by" to l[0] - s.caret.staff)
            desk.run("voice", "n" to l[1])
        }, "Writing for")
    }
    if (part != null && part.name != "Choir" && s.caret.voice == 0 && part.voices.none { it.lane == listOf(s.caret.staff, 1) })
        Pill("Second line", { desk.run("voice", "n" to 1) })
}

/**
 * What was typed since the last word was taken. A fast typist gets the next letter in before the box has been
 * redrawn empty, and it then still holds the word before.
 */
private class Since {
    private var taken = ""
    fun last(t: String): String {
        if (taken.isNotEmpty() && t.startsWith(taken)) return t.drop(taken.length)
        taken = ""
        return t
    }
    fun take(all: String) { taken = all }
}

/** Words go under one note after another; a space or a hyphen moves on. */
@Composable fun WordsBox(desk: Desk, modifier: Modifier) {
    val s = desk.state
    var verse by remember { mutableStateOf(1) }
    val here = s.note?.lyrics?.firstOrNull { it.verse == verse }
    val since = remember { Since() }
    val written = here?.let { it.text + if (it.hyphen) "-" else "" } ?: ""
    var text by remember(s.on, s.caret.part, s.caret.staff, s.caret.voice, verse, here) { mutableStateOf(written) }
    val focus = remember { FocusRequester() }
    val manager = LocalFocusManager.current
    LaunchedEffect(desk.wantWords) {
        if (desk.wantWords > 0) {
            if (desk.state.note == null) desk.run("move", "by" to -1)
            focus.requestFocus()
        }
    }
    fun put(go: Int, hyphen: Boolean = text.trimEnd().endsWith("-")) =
        desk.run("lyric", "verse" to verse, "text" to text.trim().trimEnd('-'), "hyphen" to hyphen, "go" to go)
    Column(modifier, Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Say("Words", size = 14, weight = FontWeight.SemiBold)
            val last = (s.note?.lyrics?.maxOfOrNull { it.verse } ?: 1).coerceAtLeast(verse)
            for (v in 1..(last + 1).coerceAtMost(8)) Say(
                "verse $v", Modifier.clickable { verse = v }.padding(horizontal = 3.dp), 13,
                if (v == verse) Ink.blue else Ink.soft, if (v == verse) FontWeight.Bold else FontWeight.Normal,
            )
        }
        Field(
            text,
            { all ->
                val t = since.last(all)
                // A space ends a word; a hyphen ends a syllable.
                if (t.endsWith(" ") && t.length > 1) { text = t; since.take(all); put(1) }
                else if (t.endsWith("-") && t.length > 1 && !text.endsWith("-")) { text = t; since.take(all); put(1, true) }
                else text = t.trimStart()
            },
            hint = if (s.note == null) "Select a note first" else "Type, space for the next note", label = "Words for this note",
            modifier = Modifier.fillMaxWidth(), focus = focus, onDone = { put(0); manager.clearFocus() }, onFocus = { if (!it && s.note != null && text.trim() != written) put(0) },
            onKey = { e ->
                if (e.type != KeyEventType.KeyDown) false
                else if (e.key == Key.Backspace && text.isEmpty()) { desk.run("lyric", "verse" to verse, "text" to "", "go" to -1); true }
                else if (e.key == Key.Tab) { put(if (e.isShiftPressed) -1 else 1); true }
                else false
            },
        )
    }
}
@Composable fun ChordBox(desk: Desk, modifier: Modifier) {
    val since = remember { Since() }
    val s = desk.state
    var text by remember(s.on, s.caret.t, s.chord) { mutableStateOf(s.chord ?: "") }
    val focus = remember { FocusRequester() }
    val manager = LocalFocusManager.current
    LaunchedEffect(desk.wantChord) { if (desk.wantChord > 0) focus.requestFocus() }
    fun put(go: Int) = desk.run("chord", "text" to text, "go" to go)
    Column(modifier, Arrangement.spacedBy(4.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Say("Chord", size = 14, weight = FontWeight.SemiBold)
            Say("suggest", Modifier.clickable { desk.find(Desk.Dialog.Suggest) }, 13, Ink.blue, FontWeight.SemiBold)
        }
        Field(
            text, { all -> val t = since.last(all); if (t.endsWith(" ")) { text = t.trim(); since.take(all); put(1) } else text = t },
            hint = "G, Am7, D/F#", label = "Chord here", modifier = Modifier.fillMaxWidth(), focus = focus, onDone = { if (put(0) != null) manager.clearFocus() },
            onKey = { e ->
                if (e.type == KeyEventType.KeyDown && e.key == Key.Tab) { put(if (e.isShiftPressed) -1 else 1); true } else false
            },
        )
    }
}

/** Versions of a passage, stacked under it. */
@Composable fun Takes(desk: Desk, pen: Pen, modifier: Modifier) {
    val s = desk.state
    val set = s.takes.firstOrNull { it.id == s.focus }
    Column(modifier.background(if (set == null) Ink.ground else Ink.panel)) {
        if (set == null) Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(start = 24.dp, end = 32.dp, top = 18.dp), Arrangement.spacedBy(10.dp)) {
            Heading("Not sure about these bars?", size = 24)
            Say("Try another version of them. What is there now is kept as take A, and you can switch between takes at any time.", size = 16, color = Color(0xFF35444F))
            Say("Type a version below as letters and lengths, or copy these bars and change them.", size = 16, color = Color(0xFF35444F))
        } else Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            set.names.forEachIndexed { i, name -> TakeRow(desk, pen, set, i, name) }
        }
        // One box for both, so that typing goes on while the first letters make a take.
        Row(Modifier.fillMaxWidth().padding(if (set == null) 24.dp else 14.dp, 10.dp), Arrangement.spacedBy(8.dp), Alignment.Bottom) {
            TypedBox(desk, Modifier.weight(1f))
            Pill(if (set == null) "Copy these bars" else "Another take", { desk.run("new_take") }, filled = true)
            if (set != null) Pill("Keep only ${set.names[set.active]}", { desk.run("keep_take", "id" to set.id) })
        }
    }
}
@Composable fun TypedBox(desk: Desk, modifier: Modifier = Modifier) {
    val manager = LocalFocusManager.current
    Column(modifier, Arrangement.spacedBy(4.dp)) {
        Field(
            desk.typed, { desk.typed = it; desk.run("typed", "text" to it, quiet = it.isNotBlank() && !it.endsWith(" ")) },
            Modifier.fillMaxWidth(), "e8 d8 e4 d8 b8 a4", "Type a version as letters", 17,
            onDone = { desk.typed = ""; desk.run("look"); manager.clearFocus() }, onFocus = { if (!it) desk.typed = "" },
        )
    }
}
@Composable private fun TakeRow(desk: Desk, pen: Pen, set: TakeInfo, i: Int, name: String) {
    val on = i == set.active
    val (color, _) = Ink.take(i)
    val source = remember { MutableInteractionSource() }
    val hover by source.collectIsHoveredAsState()
    var naming by remember { mutableStateOf<String?>(null) }
    val staves = desk.previews["${set.id}:$i"]?.second?.sheets?.firstOrNull()?.staves?.size ?: 1
    Row(
        Modifier.fillMaxWidth().height((40 + 42 * staves).coerceAtMost(190).dp).ring(source, RectangleShape).background(if (on) Color.White else if (hover) Color(0xFFDFE7EB) else Color.Transparent)
            .clickable(source, null) { desk.run("take", "id" to set.id, "n" to i, "play" to desk.state.sound) }
            .semantics { contentDescription = "Take $name"; selected = on; role = Role.Button },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(if (name.length > 2) 104.dp else 56.dp).padding(start = 10.dp), Alignment.Center) {
            val n = naming
            if (n == null) Say(name, size = if (name.length > 2) 15 else 28, color = color, weight = FontWeight.Bold, lines = 2)
            else Field(n, { naming = it }, onDone = { if (n.isNotBlank()) desk.run("name_take", "id" to set.id, "n" to i, "name" to n.trim()); naming = null }, label = "Name of this take", width = 92.dp)
        }
        Box(Modifier.weight(1f).fillMaxHeight()) { desk.previews["${set.id}:$i"]?.let { Snippet(it.second, pen, color, Modifier.fillMaxSize()) } }
        var menu by remember { mutableStateOf(false) }
        Box {
            Key("More for take $name", { menu = true }, ground = Color.Transparent) { c -> Canvas(Modifier.size(20.dp)) { for (d in -1..1) drawCircle(c, 1.9f * density, Offset(size.width / 2, size.height / 2 + d * 6 * density)) } }
            DropdownMenu(menu, { menu = false }, containerColor = Color.White) {
                DropdownMenuItem({ Say("Name this take") }, onClick = { menu = false; naming = name })
                DropdownMenuItem({ Say("Delete this take") }, onClick = { menu = false; desk.run("drop_take", "id" to set.id, "n" to i) })
            }
        }
    }
    HorizontalDivider(thickness = 2.dp, color = Ink.ground)
}
