package descant

import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.*
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.*
import kotlin.math.roundToInt

/** The printed pages on the left, and the room they are played in on the right. */
@Composable fun PageAndRoom(desk: Desk, pen: Pen, modifier: Modifier = Modifier) {
    LaunchedEffect(desk.pageOf, desk.paper) { desk.refresh() }
    BoxWithConstraints(modifier) {
        if (maxWidth > 1000.dp) Row(Modifier.fillMaxSize()) {
            PageList(desk, pen, Modifier.weight(1f).fillMaxHeight())
            Room(desk, Modifier.weight(1f).fillMaxHeight())
        } else Column(Modifier.fillMaxSize()) {
            PageList(desk, pen, Modifier.weight(1.2f).fillMaxWidth())
            Room(desk, Modifier.weight(1f).fillMaxWidth(), small = true)
        }
    }
}
@OptIn(ExperimentalLayoutApi::class)
@Composable fun PageList(desk: Desk, pen: Pen, modifier: Modifier) {
    val list = rememberLazyListState()
    var zoom by remember { mutableStateOf(1f) }
    val picture = desk.page
    LaunchedEffect(desk.playing, picture) {
        if (!desk.playing || picture == null) return@LaunchedEffect
        snapshotFlow { picture.sheets.indexOfFirst { it.system(desk.at) != null } }.collect { if (it >= 0 && list.firstVisibleItemIndex != it) list.animateScrollToItem(it) }
    }
    Column(modifier) {
        FlowRow(Modifier.padding(start = 24.dp, end = 24.dp, bottom = 10.dp), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
            Choice(desk.pageOf, listOf(null to "Full score") + desk.state.parts.map { it.id to it.name }, { desk.pageOf = it }, "Show")
            Choice(desk.paper, listOf("letter" to "Letter paper", "a4" to "A4 paper", "tabloid" to "Tabloid paper"), { desk.choosePaper(it) }, "Paper")
            Pill("Print", { desk.printPage() })
            if (desk.state.parts.size > 1 && !desk.platform.phone) Pill("Save every part", { desk.allParts() })
        }
        LazyColumn(
            Modifier.fillMaxSize().zoomWheel { zoom = (zoom * it).coerceIn(0.4f, 2.5f) }, list,
            contentPadding = PaddingValues(24.dp, 4.dp, 24.dp, 32.dp), verticalArrangement = Arrangement.spacedBy(20.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            items(picture?.sheets?.size ?: 0) { i ->
                val sheet = picture!!.sheets[i]
                BoxWithConstraints(Modifier.fillMaxWidth(), Alignment.Center) {
                    val w = minOf(maxWidth, 900.dp) * zoom
                    val k = with(LocalDensity.current) { w.toPx() } / sheet.w
                    val look = Look(desk)
                    val view = desk.pageOf?.let { "page:$it" } ?: "page"
                    Canvas(
                        Modifier.requiredWidth(w).aspectRatio(sheet.w / sheet.h).shadow(10.dp, ambientColor = Ink.ink, spotColor = Ink.ink).background(Color.White)
                            .semantics { contentDescription = "Page ${i + 1} of ${picture.sheets.size}" }
                            .scoreInput(desk, view, i, k) { it / k }
                    ) {
                        with(pen) { sheet(sheet, k, -5f, sheet.w + 5) { if (desk.playing) look.of(it.owner) else Ink.ink } }
                        if (desk.playing) sheet.system(desk.at)?.let {
                            val x = (it.x(desk.at) + 0.6f) * k
                            drawLine(Ink.hot, Offset(x, (it.y0 - 2) * k), Offset(x, (it.y1 + 2) * k), 2 * density)
                        } else sheet.system(desk.state.caret.t)?.let { caret(sheet, desk.state, it, k) }
                    }
                }
            }
        }
    }
}

private val family = listOf(Color(0xFFFFC46B), Color(0xFFFF9E7A), Color(0xFF8FC7FF), Color(0xFF8ED9C4), Color(0xFFD9B8F5), Color(0xFFF3A9C4))
val rooms = listOf("Living room", "Concert hall", "Chapel", "Cathedral")

@OptIn(ExperimentalLayoutApi::class)
@Composable fun Room(desk: Desk, modifier: Modifier, small: Boolean = false) {
    val s = desk.state
    Column(modifier.background(Ink.ink).padding(horizontal = if (small) 20.dp else 36.dp, vertical = if (small) 14.dp else 26.dp), Arrangement.spacedBy(12.dp)) {
        if (!small) {
            Heading("Put the players where you want them", color = Color.White, size = 30)
            Say("Drag a player closer to make them louder, or to one side to hear them from there. This replaces the mixer.", size = 16, color = Ink.onDark)
        }
        Stage(desk, Modifier.weight(1f).fillMaxWidth())
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            Say("Playing in", Modifier.width(80.dp), color = Ink.onDark)
            rooms.forEachIndexed { i, r -> Pill(r, { desk.run("room", "kind" to i) }, on = s.room == i, dark = true) }
        }
        if (s.players.size > 1) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                Say("Bring out", Modifier.width(80.dp), color = Ink.onDark)
                if (s.players.size <= 6) {
                    Pill("Everyone", { desk.run("solo", "player" to null) }, on = s.solo == null, dark = true)
                    s.players.forEachIndexed { i, p -> Pill(p.name, { desk.run("solo", "player" to i) }, on = s.solo == i, dark = true) }
                } else Choice(s.solo, listOf<Pair<Int?, String>>(null to "Everyone") + s.players.mapIndexed { i, p -> i to p.name }, { desk.run("solo", "player" to it) }, "Bring out", dark = true)
            }
        }
    }
}
@Composable private fun Stage(desk: Desk, modifier: Modifier) {
    BoxWithConstraints(modifier) {
        val density = LocalDensity.current
        val (w, h) = constraints.maxWidth.toFloat() to constraints.maxHeight.toFloat()
        Canvas(Modifier.fillMaxSize()) {
            fun hall(top: Float, side: Float, c: Color) = drawPath(Path().apply {
                moveTo(w / 2, h * 0.99f)
                lineTo(w * side, h * (top + 0.14f))
                quadraticTo(w / 2, h * (top - 0.13f), w * (1 - side), h * (top + 0.14f))
                close()
            }, c)
            hall(0.02f, 0f, Color(0xFF22323F))
            hall(0.36f, 0.19f, Color(0xFF2E4150))
        }
        val many = desk.state.players.size
        val colors = desk.state.parts.mapIndexed { i, p -> p.id to family[i % family.size] }.toMap()
        desk.state.players.forEachIndexed { i, p ->
            // While a player is being dragged it stays under the pointer, wherever the last saved place was.
            var held by remember(i, p.part) { mutableStateOf<Offset?>(null) }
            val at = held ?: Offset(p.x / 100f, p.y / 100f)
            val size = ((if (many > 14) 56 else if (many > 7) 60 else 84) * (1.18f - 0.42f * at.y)).dp
            val px = with(density) { size.toPx() }
            val cx = w / 2 + at.x * w * 0.43f
            val cy = h * 0.8f - at.y * h * 0.66f
            fun send(o: Offset, done: Boolean) = desk.run("place", "player" to i, "x" to (o.x * 100).roundToInt(), "y" to (o.y * 100).roundToInt(), "done" to done, quiet = true)
            fun hold(o: Offset) = Offset(o.x.coerceIn(-1f, 1f), o.y.coerceIn(0f, 1f))
            var focused by remember { mutableStateOf(false) }
            Box(
                Modifier.offset { IntOffset((cx - px / 2).roundToInt(), (cy - px / 2).roundToInt()) }.size(size)
                    .clip(CircleShape).background(if (many <= 6 && desk.state.parts.size == 1) family[i % family.size] else colors[p.part] ?: family[0])
                    .then(if (focused) Modifier.border(3.dp, Color.White, CircleShape) else Modifier)
                    .onFocusChanged { focused = it.isFocused }
                    .onKeyEvent { e ->
                        val d = when (e.key) { Key.DirectionLeft -> Offset(-0.05f, 0f); Key.DirectionRight -> Offset(0.05f, 0f); Key.DirectionUp -> Offset(0f, 0.05f); Key.DirectionDown -> Offset(0f, -0.05f); else -> return@onKeyEvent false }
                        if (e.type == KeyEventType.KeyDown) send(hold(at + d), true)
                        true
                    }
                    .focusable()
                    .semantics { contentDescription = "${p.name}, drag or use the arrow keys" }
                    .pointerInput(i, p.part, w, h) {
                        detectDragGestures(
                            onDragStart = { val q = desk.state.players[i]; held = Offset(q.x / 100f, q.y / 100f) },
                            onDragEnd = { held?.let { send(it, true) }; held = null }, onDragCancel = { held = null },
                        ) { c, by ->
                            c.consume()
                            held = hold((held ?: Offset.Zero) + Offset(by.x / (w * 0.43f), -by.y / (h * 0.66f)))
                            send(held!!, false)
                        }
                    },
                Alignment.Center,
            ) {
                val name = if (many > 7) desk.state.parts.firstOrNull { it.id == p.part }?.short?.ifBlank { p.name } ?: p.name else p.name
                Say(name, Modifier.padding(horizontal = 4.dp), size = if (many > 7 || name.length > 9) 12 else 15, color = Ink.ink, weight = FontWeight.Bold, lines = 2)
            }
        }
        Say("You", Modifier.align(Alignment.BottomCenter).background(Color.White, CircleShape).padding(horizontal = 14.dp, vertical = 4.dp), color = Ink.ink, weight = FontWeight.SemiBold)
    }
}
