package descant

import androidx.compose.foundation.*
import androidx.compose.foundation.interaction.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.focus.*
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.*
import androidx.compose.ui.input.key.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.*
import androidx.compose.ui.window.*
import kotlinx.coroutines.launch
import kotlinx.serialization.builtins.ListSerializer

@Composable fun Sheet(title: String?, onClose: () -> Unit, width: Dp = 560.dp, content: @Composable ColumnScope.() -> Unit) {
    Dialog(onClose, DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.padding(20.dp).widthIn(max = width).fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(Ink.ground).padding(24.dp),
            Arrangement.spacedBy(14.dp),
        ) {
            if (title != null) Row(verticalAlignment = Alignment.CenterVertically) {
                Heading(title, Modifier.weight(1f), 26)
                Key("Close", onClose, ground = Color.Transparent) { Cross(it) }
            }
            content()
        }
    }
}
@Composable fun Ask(title: String, body: String, yes: String, no: () -> Unit, go: () -> Unit) = Sheet(title, no, 440.dp) {
    Say(body, size = 16)
    Row(Modifier.align(Alignment.End), Arrangement.spacedBy(8.dp)) { Pill("Cancel", no); Pill(yes, go, filled = true) }
}
@Composable fun Dialogs(desk: Desk) {
    val close = { desk.dialog = null }
    when (desk.dialog) {
        null -> {}
        Desk.Dialog.New -> NewSong(desk, close)
        Desk.Dialog.Search -> Search(desk, close)
        Desk.Dialog.Players -> Players(desk, close)
        Desk.Dialog.Title -> TitleBox(desk, close)
        Desk.Dialog.Share -> Share(desk, close)
        Desk.Dialog.Keys -> Shortcuts(close)
        Desk.Dialog.Proof -> Sheet("Proofreading", close, 640.dp) {
            if (desk.issues.isEmpty()) Say("Nothing to fix. Ranges, voice leading, ties and words all look right.", size = 16)
            else {
                Say("${desk.issues.size} ${if (desk.issues.size == 1) "place" else "places"} worth a look. Choose one to go there.", color = Ink.soft)
                LazyColumn(Modifier.heightIn(max = 460.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    items(desk.issues) { i -> Line("Bar ${i.bar}  ${i.part}", i.message) { close(); desk.run("goto", "t" to i.t, "part" to i.id) } }
                }
            }
        }
        Desk.Dialog.Suggest -> Suggest(desk, close)
        Desk.Dialog.Near -> Near(desk)
        Desk.Dialog.Lost -> Sheet("Opened, with some things left out", close) {
            Say("Descant does not know these signs yet, so they are not in this copy. The original file has not been changed.", size = 16)
            LazyColumn(Modifier.heightIn(max = 360.dp)) { items(desk.lost) { (what, n) -> Say("$n × $what", Modifier.padding(vertical = 3.dp)) } }
            Pill("Continue", close, Modifier.align(Alignment.End), filled = true)
        }
    }
}
@Composable fun Line(a: String, b: String, right: String = "", on: Boolean = false, go: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val hover by source.collectIsHoveredAsState()
    Row(
        Modifier.fillMaxWidth().ring(source, RoundedCornerShape(9.dp)).clip(RoundedCornerShape(9.dp)).background(if (on || hover) Color.White else Color.Transparent)
            .clickable(source, null, role = Role.Button, onClick = go).padding(12.dp, 8.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Say(a, weight = FontWeight.SemiBold)
            if (b.isNotEmpty()) Say(b, color = Ink.soft, size = 14)
        }
        if (right.isNotEmpty()) Say(right, size = 13, color = Ink.soft)
    }
}
@Composable private fun Search(desk: Desk, close: () -> Unit) {
    var q by remember { mutableStateOf("") }
    var at by remember { mutableStateOf(0) }
    val found = remember(q) { at = 0; search(q) }
    val focus = remember { FocusRequester() }
    val list = rememberLazyListState()
    LaunchedEffect(Unit) { focus.requestFocus() }
    LaunchedEffect(at) { if (at > 5) list.animateScrollToItem(at - 5) else list.scrollToItem(0) }
    fun go(c: Command) { close(); c.go(desk) }
    Sheet(null, close, 620.dp) {
        Field(q, { q = it }, Modifier.fillMaxWidth(), "Find a sign, a setting or a command", size = 19, focus = focus, onDone = { found.getOrNull(at)?.let(::go) }, onKey = { e ->
            if (e.type != KeyEventType.KeyDown) false
            else when (e.key) {
                Key.DirectionDown -> { at = (at + 1).coerceAtMost(found.size - 1).coerceAtLeast(0); true }
                Key.DirectionUp -> { at = (at - 1).coerceAtLeast(0); true }
                Key.Enter, Key.NumPadEnter -> { found.getOrNull(at)?.let(::go); true }
                Key.Escape -> { close(); true }
                else -> false
            }
        })
        LazyColumn(Modifier.height(420.dp), list) {
            itemsIndexed(found) { i, c -> Line(c.name, "", c.keys, i == at) { go(c) } }
            if (found.isEmpty()) item { Say("Nothing by that name. Try a plain word, such as “louder” or “repeat”.", Modifier.padding(12.dp), color = Ink.soft) }
        }
    }
}
@Composable private fun Shortcuts(close: () -> Unit) = Sheet("Every shortcut", close, 640.dp) {
    val more = listOf(
        "A to G" to "Write a note", "Shift A to G" to "Add a note to the chord", "1 2 4 8, 16 32" to "Length of the last note, and the next ones",
        "← →" to "Move along", "Shift ← →" to "Select", "Ctrl ← →" to "Move by bar", "↑ ↓" to "Move the note", "Alt ↑ ↓" to "Move it by a half step",
        "Page Up, Page Down" to "Go to the staff above or below", "Home, End" to "Go to the start or the end", "Backspace" to "Delete the note before", "Esc" to "Stop, and select nothing", "/" to "Find anything",
        "Double click" to "Write a note there", "Drag a note" to "Move it up or down", "Drag across" to "Select a passage", "Ctrl and wheel" to "Larger or smaller",
    ) + commands.filter { it.keys.isNotEmpty() && it.keys.length > 1 || it.keys in listOf("T", "S", "L", "K", "N", "R", ".", "#", "-", "=", "~", "<", ">") }.map { it.keys to it.name }
    LazyColumn(Modifier.heightIn(max = 480.dp)) {
        items(more) { (k, n) -> Row(Modifier.fillMaxWidth().padding(vertical = 4.dp)) { Say(k, Modifier.width(180.dp), weight = FontWeight.SemiBold); Say(n) } }
    }
    Say("On a Mac, use Command instead of Ctrl.", size = 14, color = Ink.soft)
}
@Composable private fun TitleBox(desk: Desk, close: () -> Unit) {
    var t by remember { mutableStateOf(desk.state.title) }
    var c by remember { mutableStateOf(desk.state.composer) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    val go = { desk.run("title", "title" to t.trim(), "composer" to c.trim()); close() }
    Sheet("Title and composer", close, 480.dp) {
        Field(t, { t = it }, Modifier.fillMaxWidth(), "Title", focus = focus, onDone = go)
        Field(c, { c = it }, Modifier.fillMaxWidth(), "Composer, words by, or both", onDone = go)
        Pill("Done", go, Modifier.align(Alignment.End), filled = true)
    }
}
@Composable private fun Share(desk: Desk, close: () -> Unit) = Sheet("Save or share", close, 520.dp) {
    for ((ext, a, b) in listOf(
        Triple("pdf", "Pages to print or send", "PDF"), Triple("wav", "A recording, as it sounds here", "WAV"),
        Triple("musicxml", "For another music program", "MusicXML: MuseScore, Dorico, Sibelius, Finale"), Triple("mid", "For a keyboard or a studio program", "MIDI"),
        Triple("descant", "A copy with every take in it", "Descant"),
    )) Line(a, b) { close(); desk.export(ext) }
    Line("Your other computer or phone", "Straight over your own network") { close(); desk.near() }
    if (desk.state.parts.size > 1 && !desk.platform.phone) Line("Pages for every player", "A PDF for each, in a folder you choose") { close(); desk.allParts() }
}
@Composable private fun Suggest(desk: Desk, close: () -> Unit) {
    val off = remember { mutableStateListOf<Long>() }
    Sheet("Chords that fit this tune", close, 520.dp) {
        Say("Nothing is added until you say so. Click any you don’t want.", color = Ink.soft)
        @OptIn(ExperimentalLayoutApi::class)
        FlowRow(Modifier.heightIn(max = 380.dp).verticalScroll(rememberScrollState()), Arrangement.spacedBy(6.dp), Arrangement.spacedBy(6.dp)) {
            for (c in desk.suggestions) Pill("${c.bar}  ${c.chord}", { if (c.t in off) off.remove(c.t) else off.add(c.t) }, on = c.t !in off)
        }
        Row(Modifier.align(Alignment.End), Arrangement.spacedBy(8.dp)) {
            Pill("Cancel", close)
            Pill("Add these chords", { close(); desk.run("accept", "chords" to desk.suggestions.filter { it.t !in off }.map { listOf(it.t, it.chord) }) }, filled = true)
        }
    }
}
/** Side by side where there is room, one above the other on a phone. */
@Composable private fun Halves(height: Dp, first: @Composable (Modifier) -> Unit, second: @Composable (Modifier) -> Unit) = BoxWithConstraints(Modifier.height(height)) {
    if (maxWidth > 560.dp) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(24.dp)) { first(Modifier.weight(1f)); second(Modifier.weight(1.2f)) }
    else Column(Modifier.fillMaxSize(), Arrangement.spacedBy(12.dp)) { first(Modifier.weight(0.8f)); second(Modifier.weight(1f)) }
}
@Composable private fun instruments(desk: Desk): List<Instrument> =
    remember { json.decodeFromJsonElement(ListSerializer(Instrument.serializer()), desk.run("instruments")!!.answer!!) }

@OptIn(ExperimentalLayoutApi::class)
@Composable private fun Pick(all: List<Instrument>, modifier: Modifier, add: (String) -> Unit) = Column(modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
    for ((f, list) in all.groupBy { it.family }) {
        Say(mapOf("Voice" to "Voices", "Plucked" to "Guitar").getOrElse(f) { f }, size = 14, weight = FontWeight.SemiBold, color = Ink.soft)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) { for (i in list) Pill(i.name, { add(i.name) }, height = 34.dp) }
    }
}
@Composable private fun Players(desk: Desk, close: () -> Unit) {
    val all = instruments(desk)
    Sheet("Instruments", close, 860.dp) {
        val parts = desk.state.parts
        Halves(460.dp, { m ->
            LazyColumn(m, verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items(parts, key = { it.id }) { p ->
                    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(Color.White).padding(6.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                        var name by remember(p.name) { mutableStateOf(p.name) }
                        fun done() { if (name.isNotBlank() && name != p.name) desk.run("rename_part", "part" to p.id, "name" to name, "short" to if (p.short.isBlank()) "" else name.split(' ').joinToString(" ") { if (it.length > 5) it.take(3) + "." else it }) }
                        Field(name, { name = it }, Modifier.weight(1f), "Name", "Name of this instrument", onDone = ::done, onFocus = { if (!it) done() })
                        Key("Move ${p.name} up", { desk.run("move_part", "part" to p.id, "by" to -1) }, width = 32.dp) { Arrow(it, -1) }
                        Key("Move ${p.name} down", { desk.run("move_part", "part" to p.id, "by" to 1) }, width = 32.dp) { Arrow(it, 1) }
                        Key("Remove ${p.name}", { desk.run("drop_part", "part" to p.id) }, enabled = parts.size > 1, width = 32.dp) { Cross(it) }
                    }
                }
            }
        }, { m ->
            Column(m, Arrangement.spacedBy(8.dp)) {
                Say("Add", weight = FontWeight.SemiBold, size = 17)
                Pick(all, Modifier.weight(1f)) { desk.run("add_part", "name" to it) }
            }
        })
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (desk.state.transposes) Pill("Show all as they sound", { desk.run("concert", "on" to !desk.state.concert) }, on = desk.state.concert)
            Spacer(Modifier.weight(1f))
            Say("Removing a player can be undone.", size = 14, color = Ink.soft)
            Pill("Done", close, filled = true)
        }
    }
}
@Composable fun Arrow(c: Color, by: Int) = Canvas(Modifier.size(12.dp)) {
    val (a, b) = if (by < 0) size.height * 0.75f to size.height * 0.25f else size.height * 0.25f to size.height * 0.75f
    drawLine(c, Offset(0f, a), Offset(size.width / 2, b), 2 * density, StrokeCap.Round)
    drawLine(c, Offset(size.width, a), Offset(size.width / 2, b), 2 * density, StrokeCap.Round)
}
val meters = listOf(4 to 4, 3 to 4, 2 to 4, 2 to 2, 6 to 8, 9 to 8, 12 to 8, 5 to 4, 7 to 8, 3 to 8, 6 to 4, 3 to 2)
@OptIn(ExperimentalLayoutApi::class)
@Composable private fun NewSong(desk: Desk, close: () -> Unit) {
    val all = instruments(desk)
    var title by remember { mutableStateOf("") }
    var composer by remember { mutableStateOf("") }
    val chosen = remember { mutableStateListOf("Voice", "Piano") }
    var key by remember { mutableStateOf(0) }
    var meter by remember { mutableStateOf(4 to 4) }
    var tempo by remember { mutableStateOf("96") }
    var pickup by remember { mutableStateOf(0) }
    Sheet("A new song", close, 900.dp) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Field(title, { title = it }, Modifier.weight(1.4f), "Title (you can add it later)", "Title")
            Field(composer, { composer = it }, Modifier.weight(1f), "Composer")
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            Choice(key, (-7..7).sortedBy { kotlin.math.abs(it) * 2 - (if (it > 0) 1 else 0) }.map { it to keyName(it) }, { key = it }, "Key")
            Choice(meter, meters.map { it to "${it.first}/${it.second}" }, { meter = it; pickup = 0 }, "Meter")
            Choice(pickup, (0 until meter.first).map { it to if (it == 0) "Starts on the first beat" else "$it-beat pickup" }, { pickup = it }, "Pickup")
            Field(tempo, { tempo = it.filter(Char::isDigit).take(3) }, label = "Quarter notes a minute", width = 72.dp, numbers = true)
            Say("beats a minute", color = Ink.soft)
        }
        val picked = chosen.toList()
        Halves(330.dp, { m ->
            LazyColumn(m, verticalArrangement = Arrangement.spacedBy(5.dp)) {
                item { Say("Players", weight = FontWeight.SemiBold, size = 17) }
                itemsIndexed(picked) { i, n ->
                    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(9.dp)).background(Color.White).padding(start = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                        Say(n, Modifier.weight(1f), weight = FontWeight.Medium)
                        Key("Remove $n", { chosen.removeAt(i) }, width = 36.dp, height = 38.dp) { Cross(it) }
                    }
                }
            }
        }, { m ->
            Pick(all, m) { n ->
                val order = all.map { it.name }
                val at = chosen.indexOfFirst { order.indexOf(it) > order.indexOf(n) }
                chosen.add(if (at < 0) chosen.size else at, n)
            }
        })
        Row(Modifier.align(Alignment.End), Arrangement.spacedBy(8.dp)) {
            Pill("Cancel", close)
            Pill("Start writing", {
                close()
                desk.start(title.trim(), composer.trim(), chosen.toList(), key, meter, tempo.toIntOrNull() ?: 96, pickup * 40320L / meter.second)
            }, filled = true, enabled = chosen.isNotEmpty())
        }
    }
}
