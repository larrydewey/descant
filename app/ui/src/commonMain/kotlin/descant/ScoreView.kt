package descant

import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.input.pointer.*
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.*
import androidx.compose.ui.unit.*
import kotlin.math.abs
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.roundToInt

/** Draws music. Keeps measured words, which are slow to make. */
class Pen(val symbols: Symbols, private val measurer: TextMeasurer, private val fonts: Fonts) {
    private val words = HashMap<Triple<String, Int, Int>, TextLayoutResult>()
    private val path = Path()

    private fun word(s: String, face: Int, px: Float): TextLayoutResult {
        if (words.size > 6000) words.clear()
        return words.getOrPut(Triple(s, face, (px * 8).roundToInt())) {
            val size = TextUnit(px, TextUnitType.Sp)
            val style = when (face) {
                1 -> TextStyle(fontFamily = fonts.serif, fontWeight = FontWeight.SemiBold, fontSize = size)
                2 -> TextStyle(fontFamily = fonts.serif, fontStyle = FontStyle.Italic, fontSize = size)
                3 -> TextStyle(fontFamily = fonts.sans, fontWeight = FontWeight.SemiBold, fontSize = size)
                else -> TextStyle(fontFamily = fonts.serif, fontSize = size)
            }
            measurer.measure(s, style, softWrap = false, density = Density(1f))
        }
    }
    /** Everything between two edges, in staff spaces; `k` is pixels per space. */
    fun DrawScope.sheet(sheet: Sheet, k: Float, x0: Float, x1: Float, color: (Piece) -> Color) = with(drawContext.canvas) {
        sheet.visible(x0, x1) { s ->
            val c = color(s)
            when (s) {
                is Glyph -> symbols[s.id]?.let { p ->
                    withTransform({
                        translate(s.x * k, s.y * k)
                        // Braces grow in height and only a little in width.
                        val sx = if (symbols.isBrace(s.id)) 1 + max(ln(s.k), 0f) * 0.75f else s.k
                        scale(sx * k / 10, s.k * k / 10, Offset.Zero)
                    }) { drawPath(p, c) }
                }
                is Line -> drawLine(if (s.staff) Ink.line else c, Offset(s.a * k, s.b * k), Offset(s.c * k, s.d * k), max(s.w * k, 0.8f))
                is Poly -> {
                    path.rewind()
                    path.moveTo(s.p[0] * k, s.p[1] * k)
                    for (i in 2 until s.p.size step 2) path.lineTo(s.p[i] * k, s.p[i + 1] * k)
                    path.close()
                    drawPath(path, c)
                }
                is Arc -> {
                    val dx = (s.c - s.a) * 0.25f
                    val t = if (s.h < 0) -0.22f else 0.22f
                    val (y1, y2) = (s.b + (s.d - s.b) * 0.25f + s.h) to (s.b + (s.d - s.b) * 0.75f + s.h)
                    path.rewind()
                    path.moveTo(s.a * k, s.b * k)
                    path.cubicTo((s.a + dx) * k, y1 * k, (s.c - dx) * k, y2 * k, s.c * k, s.d * k)
                    path.cubicTo((s.c - dx) * k, (y2 - t) * k, (s.a + dx) * k, (y1 - t) * k, s.a * k, s.b * k)
                    path.close()
                    drawPath(path, c)
                }
                is Words -> {
                    val w = word(s.s, s.face, s.size * k)
                    val x = s.x * k - when (s.anchor) { 1 -> w.size.width / 2f; 2 -> w.size.width.toFloat(); else -> 0f }
                    drawText(w, c, Offset(x, s.y * k - w.firstBaseline))
                }
            }
        }
    }
}
@Composable fun rememberPen(symbols: Symbols): Pen {
    val m = rememberTextMeasurer(64)
    val f = LocalFonts.current
    return remember(symbols, f) { Pen(symbols, m, f) }
}
/** A bit of music that is only looked at. */
@Composable fun Snippet(p: Picture, pen: Pen, color: Color, modifier: Modifier = Modifier) {
    val sheet = p.sheets.firstOrNull() ?: return
    Canvas(modifier.clipToBounds()) {
        val k = minOf(size.height / sheet.h, 9.5f * density)
        translate(0f, (size.height - sheet.h * k) / 2) { with(pen) { sheet(sheet, k, 0f, size.width / k) { color } } }
    }
}

/** Colours for one moment: what is playing, what is selected, and which bars belong to a take. */
class Look(desk: Desk) {
    private val s = desk.state
    private val at = if (desk.playing) desk.at else null
    private val set = s.takes.firstOrNull { it.id == s.focus }
    val tint = set?.let { Ink.take(it.active) }
    val from = set?.from ?: 0
    val to = set?.to ?: 0
    /** The selection, unless it is just the take, which has its own colour. */
    val sel = s.sel?.takeIf { set == null || it.from != set.from || it.to != set.to }
    private val picked = sel?.staves?.map { it[0] to it[1] }?.toSet()

    fun of(o: Owner?): Color {
        if (o == null) return Ink.ink
        if (at != null) { if (at >= o.t && at < o.t + max(o.dur, 1)) return Ink.hot }
        else {
            if (sel != null && o.t >= sel.from && o.t < sel.to && (o.part to o.staff) in picked!!) return Ink.blue
            if (s.sel == null && s.on == o.t && s.caret.part == o.part && s.caret.staff == o.staff && s.caret.voice == o.voice) return Ink.blue
        }
        if (tint != null && o.t >= from && o.t < to && o.part in set!!.parts) return tint.first
        return Ink.ink
    }
}

/** The endless line of music that is written on. */
@Composable fun Ribbon(desk: Desk, pen: Pen, modifier: Modifier = Modifier) {
    val picture = desk.ribbon
    val sheet = picture?.sheets?.firstOrNull()
    val across = rememberScrollState()
    val down = rememberScrollState()
    val density = LocalDensity.current
    var zoom by remember { mutableStateOf(1f) }
    BoxWithConstraints(modifier.background(Color.White).clipToBounds()) {
        if (sheet == null) return@BoxWithConstraints
        val wide = constraints.maxWidth.toFloat()
        val high = constraints.maxHeight.toFloat()
        // As large as is comfortable to read, unless there are many staves to fit in.
        val fit = (high / (sheet.h + 1f)).coerceIn(5.2f * density.density, 11.5f * density.density)
        val k = fit * zoom
        // Keep the place being played, or written, in view.
        LaunchedEffect(sheet, desk.playing, k) {
            if (!desk.playing) return@LaunchedEffect
            snapshotFlow { desk.at }.collect { t ->
                val x = (sheet.system(t)?.x(t) ?: 0f) * k
                val here = x - across.value
                if (here > wide * 0.72f || here < 0) across.animateScrollTo((x - wide * 0.2f).roundToInt())
            }
        }
        LaunchedEffect(sheet, desk.state.caret.t, desk.state.sel) {
            if (desk.playing) return@LaunchedEffect
            val s = sheet.systems.firstOrNull() ?: return@LaunchedEffect
            val x = s.x(desk.state.caret.t) * k
            val here = x - across.value
            if (here > wide - 90 * density.density || here < 60 * density.density) across.animateScrollTo((x - wide * 0.35f).roundToInt().coerceAtLeast(0))
            val y = sheet.staves.firstOrNull { it.part == desk.state.caret.part && it.staff == desk.state.caret.staff }?.y ?: return@LaunchedEffect
            val v = y * k - down.value
            if (v < 0 || v + 6 * k > high) down.animateScrollTo((y * k - high * 0.35f).roundToInt().coerceAtLeast(0))
        }
        val w = with(density) { max(sheet.w * k + wide * 0.4f, wide).toDp() }
        val h = with(density) { max(sheet.h * k, high).toDp() }
        val top = max(0f, (high - sheet.h * k) / 2)
        val look = Look(desk)
        val state = desk.state
        Box(
            Modifier.fillMaxSize().zoomWheel { zoom = (zoom * it).coerceIn(0.4f, 3f) }.wheelAcross(across, down)
                .verticalScroll(down).horizontalScroll(across)
                .semantics { contentDescription = describe(state) }
        ) {
            Canvas(Modifier.size(w, h).scoreInput(desk, "ribbon", 0, k) { Offset(it.x / k, (it.y - top) / k) }) {
                val x0 = across.value / k - 2
                val x1 = (across.value + wide) / k + 2
                translate(0f, top) {
                    val sys = sheet.systems.firstOrNull() ?: return@translate
                    if (look.tint != null) band(sys.x(look.from), sys.x(look.to), -20f, sheet.h + 20, k, look.tint.second)
                    look.sel?.let { s ->
                        for (l in sheet.staves) if (s.staves.any { it[0] == l.part && it[1] == l.staff })
                            band(sys.x(s.from), sys.x(s.to), l.y - 1.6f, l.y + 5.6f, k, Ink.blue.copy(alpha = 0.13f))
                    }
                    with(pen) { sheet(sheet, k, x0, x1) { look.of(it.owner) } }
                    if (desk.playing) {
                        val x = (sys.x(desk.at) + 0.6f) * k
                        drawLine(Ink.hot, Offset(x, (sys.y0 - 2.5f) * k), Offset(x, (sys.y1 + 2.5f) * k), 2.5f * density.density)
                    } else caret(sheet, state, sys, k)
                }
            }
        }
        if (w > maxWidth) Bar(across, Modifier.align(Alignment.BottomCenter))
    }
}
private fun DrawScope.band(a: Float, b: Float, y0: Float, y1: Float, k: Float, c: Color) =
    drawRect(c, Offset((a - 0.6f) * k, y0 * k), Size((b - a) * k, (y1 - y0) * k))

fun DrawScope.caret(sheet: Sheet, s: State, sys: SystemLine, k: Float) {
    val l = sheet.staves.firstOrNull { it.part == s.caret.part && it.staff == s.caret.staff && sheet.systems.getOrNull(it.system) === sys } ?: return
    val x = (sys.x(s.caret.t) - 0.75f) * k
    val w = 2.5f * density
    drawLine(Ink.blue, Offset(x, (l.y - 1.2f) * k), Offset(x, (l.y + 5.2f) * k), w)
    for (y in listOf(l.y - 1.2f, l.y + 5.2f)) drawLine(Ink.blue, Offset(x - 0.45f * k, y * k), Offset(x + 0.45f * k, y * k), w)
}
/** What a screen reader says about where you are. */
fun describe(s: State): String {
    val who = s.parts.firstOrNull { it.id == s.caret.part }?.name ?: return "Empty score"
    val what = s.note?.let { it.names.joinToString(" and ") { n -> n.replace("#", " sharp ").replace("b", " flat ") } + ", " + length(it.dur) } ?: "rest"
    return "$who, bar ${s.bar}, beat ${beat(s.beat)}: $what"
}
fun beat(b: Double): String = if (abs(b - b.roundToInt()) < 0.01) b.roundToInt().toString() else ((b * 100).roundToInt() / 100.0).toString()
fun length(d: Long): String {
    val q = 10080L
    val names = listOf(4 * q to "whole note", 2 * q to "half note", q to "quarter note", q / 2 to "eighth note", q / 4 to "sixteenth note", q / 8 to "thirty-second note")
    for ((n, name) in names) {
        if (d == n) return name
        if (d == n + n / 2) return "dotted $name"
        if (d == n * 2 / 3) return "$name in a triplet"
    }
    return "${(d * 100 / q) / 100.0} beats"
}

/** Clicks, drags along the music to select, and drags up or down to move a note. */
@Composable fun Modifier.scoreInput(desk: Desk, view: String, page: Int, k: Float, place: (Offset) -> Offset): Modifier {
    val toPlace by rememberUpdatedState(place)
    val scale by rememberUpdatedState(k)
    val music = LocalTyping.current.music
    return pointerInput(desk, view, page) {
        var last = 0L
        var where = Offset.Zero
        awaitEachGesture {
            val touch = desk.platform.phone
            val d = awaitFirstDown()
            val p = toPlace(d.position)
            val e = currentEvent
            val extend = e.keyboardModifiers.isShiftPressed
            val twice = d.uptimeMillis - last < 400 && (d.position - where).getDistance() < 14 * density
            last = if (twice) 0 else d.uptimeMillis
            where = d.position
            var hit = ""
            fun click() {
                music.requestFocus()
                val r = desk.run("click", "view" to view, "page" to page, "x" to p.x, "y" to p.y, "extend" to extend, "write" to twice, quiet = true)
                hit = (r?.answer as? kotlinx.serialization.json.JsonObject)?.get("hit")?.toString()?.trim('"') ?: ""
            }
            // On a phone the same finger scrolls, so wait to see what it wants.
            if (!touch) click()
            var mode = 0
            var moved = 0
            while (true) {
                val ev = awaitPointerEvent()
                val c = ev.changes.firstOrNull { it.id == d.id } ?: break
                if (touch && c.isConsumed) return@awaitEachGesture
                val by = c.position - d.position
                if (mode == 0 && by.getDistance() > viewConfiguration.touchSlop.coerceAtMost(8 * density)) {
                    if (touch) return@awaitEachGesture
                    mode = if (hit == "note" && !extend && abs(by.y) > abs(by.x)) 1 else 2
                }
                if (mode == 1) {
                    val steps = -(by.y / scale * 2).roundToInt()
                    if (steps != moved) {
                        desk.run("shift", "steps" to steps - moved, "merge" to true, quiet = true)
                        moved = steps
                    }
                } else if (mode == 2) {
                    val q = toPlace(c.position)
                    desk.run("sweep", "view" to view, "page" to page, "x0" to p.x, "y0" to p.y, "x1" to q.x, "y1" to q.y, quiet = true)
                }
                if (mode != 0) c.consume()
                if (!c.pressed) {
                    if (touch && mode == 0) click()
                    break
                }
            }
        }
    }
}
