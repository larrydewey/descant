package descant

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.*

private enum class Drawer(val title: String) { Write("Write"), Signs("Signs"), Words("Words"), Takes("Takes") }

/** The same music and the same commands, laid out for one thumb. */
@Composable fun Phone(desk: Desk, pen: Pen) = Column(Modifier.fillMaxSize()) {
    val s = desk.state
    Row(Modifier.fillMaxWidth().padding(start = 4.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Key("All songs", { desk.close() }, ground = Color.Transparent, width = 44.dp, height = 48.dp) { c ->
            Canvas(Modifier.size(16.dp)) {
                val w = 2.3f * density
                drawLine(c, Offset(size.width * 0.7f, 0f), Offset(size.width * 0.2f, size.height / 2), w, StrokeCap.Round)
                drawLine(c, Offset(size.width * 0.7f, size.height), Offset(size.width * 0.2f, size.height / 2), w, StrokeCap.Round)
            }
        }
        Say(
            s.title.ifBlank { "Untitled" }, Modifier.weight(1f).clickable(onClickLabel = "Change the title") { desk.dialog = Desk.Dialog.Title }.padding(vertical = 10.dp),
            20, weight = FontWeight.Bold, lines = 1,
        )
        Key("Undo", { desk.run("undo") }, enabled = s.undo != null, ground = Color.Transparent, width = 44.dp, height = 48.dp) { Turn(it, false) }
        Key("Redo", { desk.run("redo") }, enabled = s.redo != null, ground = Color.Transparent, width = 44.dp, height = 48.dp) { Turn(it, true) }
        var more by remember { mutableStateOf(false) }
        Box {
            Key("More", { more = true }, ground = Color.Transparent, width = 40.dp, height = 48.dp) { c -> Canvas(Modifier.size(20.dp)) { for (d in -1..1) drawCircle(c, 2f * density, Offset(size.width / 2, size.height / 2 + d * 6 * density)) } }
            DropdownMenu(more, { more = false }, containerColor = Color.White) {
                for ((name, what) in listOf("Save or share" to Desk.Dialog.Share, "Send to another device" to Desk.Dialog.Near, "Instruments" to Desk.Dialog.Players, "Proofread" to Desk.Dialog.Proof, "Suggest chords" to Desk.Dialog.Suggest, "Find anything" to Desk.Dialog.Search))
                    DropdownMenuItem({ Say(name) }, onClick = { more = false; desk.find(what) })
            }
        }
    }
    if (desk.tab == Desk.Tab.Page) PageAndRoom(desk, pen, Modifier.weight(1f))
    else {
        var drawer by remember { mutableStateOf(Drawer.Write) }
        LaunchedEffect(desk.wantWords, desk.wantChord) { if (desk.wantWords + desk.wantChord > 0) drawer = Drawer.Words }
        Ribbon(desk, pen, Modifier.fillMaxWidth().weight(1f))
        Row(Modifier.fillMaxWidth().padding(12.dp, 8.dp), Arrangement.spacedBy(6.dp)) {
            for (d in Drawer.entries) Pill(d.title, { drawer = d }, Modifier.weight(1f), on = drawer == d)
        }
        val part = s.parts.firstOrNull { it.id == s.caret.part }
        Box(Modifier.fillMaxWidth().height(286.dp)) {
            when (drawer) {
                Drawer.Write -> Write(desk, part)
                Drawer.Signs -> CompositionLocalProvider(LocalKey provides 46.dp) { Beside(desk, Modifier.fillMaxSize()) }
                Drawer.Words -> Column(Modifier.verticalScroll(rememberScrollState()).padding(16.dp, 6.dp), Arrangement.spacedBy(14.dp)) {
                    WordsBox(desk, Modifier.fillMaxWidth())
                    ChordBox(desk, Modifier.fillMaxWidth())
                }
                Drawer.Takes -> Takes(desk, pen, Modifier.fillMaxSize())
            }
        }
    }
    Row(Modifier.fillMaxWidth().background(Ink.ink).padding(12.dp, 8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Box(Modifier.size(92.dp, 48.dp).clip(RoundedCornerShape(50)).background(Ink.orange).clickable(role = Role.Button) { desk.togglePlay() }, Alignment.Center) {
            Say(if (desk.playing) "Stop" else "Play", size = 17, color = Ink.ink, weight = FontWeight.Bold)
        }
        Pill(if (s.humming) "Done" else "Hum", { desk.hum() }, on = s.humming, dark = true, height = 48.dp)
        Spacer(Modifier.weight(1f))
        Pill("Sketch", { desk.show(Desk.Tab.Sketch) }, on = desk.tab == Desk.Tab.Sketch, dark = true, height = 48.dp)
        Pill("Page", { desk.show(Desk.Tab.Page) }, on = desk.tab == Desk.Tab.Page, dark = true, height = 48.dp)
    }
}

private val steps = listOf("C", "D", "E", "F", "G", "A", "B")
private const val SHARPS = "FCGDAEB"

/** The name of a step in this key, with its sharp or flat. */
fun stepName(d: Int, key: Int): String {
    val n = steps[d.mod(7)]
    val i = SHARPS.indexOf(n)
    return n + if (key > 0 && i < key) "♯" else if (key < 0 && 6 - i < -key) "♭" else ""
}

/** Eight steps that rise like the tune does, and the lengths above them. */
@Composable private fun Write(desk: Desk, part: PartInfo?) {
    val s = desk.state
    val home = (s.key * 4).mod(7)
    // The bottom step is the home note at or below what is being written.
    var low by remember(s.caret.part, s.caret.staff, s.key) { mutableStateOf(s.near - (s.near - home).mod(7)) }
    Column(Modifier.fillMaxSize().padding(horizontal = 12.dp), Arrangement.spacedBy(8.dp)) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp)) {
            for ((b, n) in lengths.dropLast(1)) Key(n, { desk.run("length", "base" to b) }, Modifier.weight(1f), on = s.base == b, height = 46.dp, stretch = true) { NoteIcon(desk.symbols, b, it) }
            Key("Dotted", { desk.run("dot") }, Modifier.weight(1f), on = s.dots > 0, height = 46.dp, stretch = true) { SymbolIcon(desk.symbols, "dot", it, 1.3f) }
            Key("Triplet", { desk.run("triplet") }, Modifier.weight(1f), on = s.triplet, height = 46.dp, stretch = true) { Say("3", size = 20, color = it, weight = FontWeight.Bold) }
        }
        if (s.drums) Pads(desk, Modifier.fillMaxWidth().weight(1f))
        else Row(Modifier.fillMaxWidth().weight(1f), Arrangement.spacedBy(5.dp), Alignment.Bottom) {
            for (i in 0..7) {
                val d = low + i
                val name = stepName(d, s.key)
                val strong = i == 0 || i == 7
                Box(
                    Modifier.weight(1f).fillMaxHeight(0.42f + 0.58f * i / 7).clip(RoundedCornerShape(10.dp)).background(if (strong) Ink.ink else Color.White)
                        .clickable(role = Role.Button) { desk.run("note", "step" to d.mod(7), "exact" to d) }.semantics { contentDescription = "Write $name${d / 7}" },
                    Alignment.TopCenter,
                ) { Say(name, Modifier.padding(top = 12.dp), 18, if (strong) Color.White else Ink.ink, FontWeight.Bold) }
            }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp)) {
            Key("Lower steps", { low -= 7 }, Modifier.weight(1f), height = 46.dp, stretch = true) { Arrow(it, 1) }
            Key("Higher steps", { low += 7 }, Modifier.weight(1f), height = 46.dp, stretch = true) { Arrow(it, -1) }
            Key("Flat", { desk.run("alter", "by" to -1) }, Modifier.weight(1f), enabled = s.note != null, height = 46.dp, stretch = true) { SymbolIcon(desk.symbols, "accm1", it) }
            Key("Sharp", { desk.run("alter", "by" to 1) }, Modifier.weight(1f), enabled = s.note != null, height = 46.dp, stretch = true) { SymbolIcon(desk.symbols, "acc1", it) }
            Key("Tie", { desk.run("tie") }, Modifier.weight(1f), on = s.note?.tie == true, enabled = s.note != null, height = 46.dp, stretch = true) { Curve(it, 0.5f) }
            Key("Rest", { desk.run("rest") }, Modifier.weight(1f), height = 46.dp, stretch = true) { SymbolIcon(desk.symbols, "rest4", it, 0.95f) }
            Key("Delete the last note", { desk.run("delete", "back" to true) }, Modifier.weight(1f), height = 46.dp, stretch = true) { Cross(it) }
        }
        val here = if (part == null) "" else "${part.name}, bar ${s.bar}, beat ${beat(s.beat)}"
        Row(Modifier.fillMaxWidth().padding(bottom = 6.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            Say(here, Modifier.weight(1f), 14, Ink.soft, lines = 1)
            Key("Back", { desk.run("move", "by" to -1) }, height = 34.dp) { Side(it, -1) }
            Key("Forward", { desk.run("move", "by" to 1) }, height = 34.dp) { Side(it, 1) }
        }
    }
}
@Composable private fun Side(c: Color, by: Int) = Box(Modifier.rotate(90f)) { Arrow(c, by.let { -it }) }
