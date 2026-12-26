package descant

import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.focus.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.*
import kotlinx.coroutines.delay
import kotlin.math.roundToInt

@Composable fun App(desk: Desk, typing: Typing = remember { Typing() }) = DescantTheme {
    val usual = LocalDensity.current
    CompositionLocalProvider(LocalTyping provides typing, LocalDensity provides Density(usual.density * desk.platform.scale * desk.size, usual.fontScale)) {
        val pen = rememberPen(desk.symbols)
        val focus = typing.music
        LaunchedEffect(Unit) {
            while (true) {
                desk.poll()
                if (desk.playing) withFrameNanos {} else delay(16)
            }
        }
        // When nothing is being typed in, keys belong to the music.
        LaunchedEffect(desk.open, typing.boxes, desk.dialog) { if (typing.boxes == 0 && desk.dialog == null) runCatching { focus.requestFocus() } }
        LaunchedEffect(desk.notice) { if (desk.notice != null) { delay(if (desk.notice!!.second) 7000 else 4000); desk.notice = null } }
        Box(Modifier.fillMaxSize().background(Ink.ground).safeDrawingPadding().focusRequester(focus).focusable().onPreviewKeyEvent { desk.sizeKey(it) || typing.boxes == 0 && it.key != Key.Tab && it.key != Key.Enter && desk.key(it) }) {
            if (!desk.open) Home(desk)
            else if (desk.platform.phone) Phone(desk, pen)
            else Column(Modifier.fillMaxSize()) {
                Header(desk)
                if (desk.tab == Desk.Tab.Sketch) Sketch(desk, pen, Modifier.weight(1f)) else PageAndRoom(desk, pen, Modifier.weight(1f))
                PlayBar(desk)
            }
            Dialogs(desk)
            desk.busy?.let { Toast(it + "…", false, Modifier.align(Alignment.TopCenter)) }
            desk.notice?.let { (t, bad) -> Toast(t, bad, Modifier.align(Alignment.BottomCenter).padding(bottom = if (!desk.open) 0.dp else if (desk.platform.phone) 72.dp else 84.dp)) }
        }
    }
}
@Composable private fun Toast(text: String, bad: Boolean, modifier: Modifier) = Say(
    text.replaceFirstChar { it.uppercase() },
    modifier.padding(16.dp).shadow(8.dp, RoundedCornerShape(12.dp)).background(if (bad) Ink.danger else Ink.ink, RoundedCornerShape(12.dp)).padding(18.dp, 11.dp).semantics { liveRegion = LiveRegionMode.Polite },
    color = Color.White, weight = FontWeight.Medium,
)
@Composable private fun Header(desk: Desk) = BoxWithConstraints {
    val s = desk.state
    val narrow = maxWidth < 1060.dp
    Row(Modifier.fillMaxWidth().padding(20.dp, 12.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Key("All songs", { desk.close() }, ground = Color.Transparent) { c ->
            Canvas(Modifier.size(16.dp)) {
                val w = 2.3f * density
                drawLine(c, androidx.compose.ui.geometry.Offset(size.width * 0.7f, 0f), androidx.compose.ui.geometry.Offset(size.width * 0.2f, size.height / 2), w, StrokeCap.Round)
                drawLine(c, androidx.compose.ui.geometry.Offset(size.width * 0.7f, size.height), androidx.compose.ui.geometry.Offset(size.width * 0.2f, size.height / 2), w, StrokeCap.Round)
            }
        }
        Row(Modifier.weight(1f), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Say(
                s.title.ifBlank { "Untitled" },
                Modifier.weight(1f, fill = false).clip(RoundedCornerShape(8.dp)).clickable(onClickLabel = "Change the title") { desk.dialog = Desk.Dialog.Title }.padding(6.dp, 4.dp),
                25, weight = FontWeight.Bold, lines = 1,
            )
            Spacer(Modifier.width(10.dp))
            for ((t, name) in listOf(Desk.Tab.Sketch to "Sketch", Desk.Tab.Page to "Page and room")) {
                val on = desk.tab == t
                Text(
                    name, Modifier.clip(RoundedCornerShape(8.dp)).clickable(role = Role.Tab) { desk.show(t) }.padding(8.dp, 8.dp).semantics { selected = on }
                        .then(if (on) Modifier.drawBehind { drawRect(Ink.ink, androidx.compose.ui.geometry.Offset(0f, size.height + 3 * density), androidx.compose.ui.geometry.Size(size.width, 3 * density)) } else Modifier),
                    fontSize = 17.sp, fontWeight = if (on) FontWeight.SemiBold else FontWeight.Normal, color = if (on) Ink.ink else Ink.soft,
                )
            }
        }
        if (!narrow) Say(if (s.dirty) "Saving…" else "Saved", color = Ink.soft, lines = 1)
        Key("Undo ${s.undo?.lowercase() ?: ""}".trim(), { desk.run("undo") }, enabled = s.undo != null, shortcut = "Ctrl Z", ground = Color.Transparent) { Turn(it, false) }
        Key("Redo ${s.redo?.lowercase() ?: ""}".trim(), { desk.run("redo") }, enabled = s.redo != null, shortcut = "Ctrl Shift Z", ground = Color.Transparent) { Turn(it, true) }
        Pill("Instruments", { desk.dialog = Desk.Dialog.Players })
        if (!narrow) Pill("Proofread", { desk.find(Desk.Dialog.Proof) })
        Pill("Share", { desk.dialog = Desk.Dialog.Share }, filled = true)
    }
}
@Composable fun Turn(c: Color, flip: Boolean) = Canvas(Modifier.size(22.dp).scale(if (flip) -1f else 1f, 1f)) {
    val k = size.width / 22
    drawPath(Path().apply {
        moveTo(8 * k, 4 * k); lineTo(3 * k, 9 * k); lineTo(8 * k, 14 * k)
        moveTo(3 * k, 9 * k); lineTo(13 * k, 9 * k)
        cubicTo(19.6f * k, 9 * k, 19.6f * k, 19 * k, 13 * k, 19 * k); lineTo(9 * k, 19 * k)
    }, c, style = androidx.compose.ui.graphics.drawscope.Stroke(2.2f * k, cap = StrokeCap.Round, join = StrokeJoin.Round))
}
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable private fun PlayBar(desk: Desk) {
    val s = desk.state
    FlowRow(Modifier.fillMaxWidth().background(Ink.ink).padding(28.dp, 11.dp), Arrangement.spacedBy(14.dp), Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
        Box(
            Modifier.size(112.dp, 52.dp).clip(RoundedCornerShape(50)).background(Ink.orange).clickable(role = Role.Button) { desk.togglePlay() }, Alignment.Center,
        ) { Say(if (desk.playing) "Stop" else "Play", size = 18, color = Ink.ink, weight = FontWeight.Bold) }
        Pill(if (desk.again) "Repeating" else "Repeat", { desk.again = !desk.again; if (desk.playing) { desk.run("stop"); desk.run("play", "again" to desk.again) } }, on = desk.again, dark = true)
        Pill("Metronome", { desk.run("metronome", "on" to !s.metronome) }, on = s.metronome, dark = true)
        Say("Speed", color = Color.White, size = 16)
        val beats = (s.tempo * s.speed / 100f).roundToInt()
        SpeedSlider(s.speed, "Speed, $beats beats a minute") { desk.run("speed", "percent" to it) }
        var ask by remember { mutableStateOf(false) }
        Say("$beats", Modifier.width(34.dp).clickable(onClickLabel = "Set the speed of the song") { ask = true }, 16, Color.White)
        if (ask) TempoBox(desk) { ask = false }
        Spacer(Modifier.weight(1f))
        if (s.keyboards.isNotEmpty()) {
            Pill(if (s.listen) "Keyboard writes" else "Keyboard only plays", { desk.run("listen", "on" to !s.listen) }, on = s.listen, dark = true)
            Pill(if (s.recording) "Stop recording" else "Record", { desk.run("record", "on" to !s.recording) }, on = s.recording, dark = true)
        }
        Pill(if (s.humming) "Done humming" else "Hum it", { desk.hum() }, on = s.humming, dark = true)
    }
}
@Composable private fun TempoBox(desk: Desk, close: () -> Unit) {
    var t by remember { mutableStateOf(desk.state.tempo.toString()) }
    val go: () -> Unit = { t.toIntOrNull()?.let { desk.run("speed", "percent" to 100); desk.run("tempo", "bpm" to it) }; close() }
    Sheet("Speed of the song", close, 420.dp) {
        Say("Quarter notes a minute, from this bar on. The slider only changes how fast you hear it.")
        Field(t, { t = it.filter(Char::isDigit).take(3) }, label = "Quarter notes a minute", width = 110.dp, numbers = true, onDone = go)
        Pill("Set speed", go, Modifier.align(Alignment.End), filled = true)
    }
}
/** From 40 to 160 percent. Drag it, or use the arrow keys; it catches at 100. */
@Composable private fun SpeedSlider(value: Int, label: String, set: (Int) -> Unit) {
    val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    val change by rememberUpdatedState(set)
    Canvas(
        Modifier.size(156.dp, 40.dp).ring(source, RoundedCornerShape(12.dp), Color.White)
            .onKeyEvent { e ->
                val d = when (e.key) { Key.DirectionLeft, Key.DirectionDown -> -5; Key.DirectionRight, Key.DirectionUp -> 5; else -> return@onKeyEvent false }
                if (e.type == KeyEventType.KeyDown) change((value + d).coerceIn(40, 160))
                true
            }
            .focusable(interactionSource = source)
            .semantics {
                contentDescription = label
                progressBarRangeInfo = ProgressBarRangeInfo(value.toFloat(), 40f..160f)
                setProgress { change(it.roundToInt().coerceIn(40, 160)); true }
            }
            .pointerInput(Unit) {
                awaitEachGesture {
                    val d = awaitFirstDown()
                    fun at(x: Float) {
                        val v = (40 + 120 * (x - 12 * density) / (size.width - 24 * density)).roundToInt().coerceIn(40, 160)
                        change(if (v in 97..103) 100 else v)
                    }
                    at(d.position.x)
                    drag(d.id) { at(it.position.x); it.consume() }
                }
            },
    ) {
        val (a, b) = 12 * density to size.width - 12 * density
        val x = a + (b - a) * (value - 40) / 120f
        fun o(x: Float) = androidx.compose.ui.geometry.Offset(x, size.height / 2)
        drawLine(Color(0xFF5B6C79), o(a), o(b), 5 * density, StrokeCap.Round)
        drawLine(Ink.orange, o(a), o(x), 5 * density, StrokeCap.Round)
        drawCircle(Ink.orange, 11 * density, o(x))
    }
}
