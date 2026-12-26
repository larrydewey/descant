package descant

import androidx.compose.ui.*
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.input.key.*
import androidx.compose.ui.test.*
import kotlinx.coroutines.*
import org.jetbrains.skia.EncodedImageFormat
import org.jetbrains.skia.Image
import java.io.File
import java.nio.file.Files
import kotlin.test.*

private class Bench(override val songs: String, override val phone: Boolean = false) : Platform {
    override val sounds: String? = System.getenv("DESCANT_SOUNDS")
    val written = File(songs, "out").apply { mkdirs() }
    override suspend fun pickSong(): String? = null
    override suspend fun pickTarget(name: String) = File(written, name).path
    override suspend fun pickFolder() = written.path
    override fun reveal(path: String) {}
    override fun print(path: String) {}
}

/** The whole app, screens and Rust side together, without a window. Pictures go to DESCANT_SHOTS when set. */
@OptIn(ExperimentalTestApi::class)
class AppTest {
    private val folder = Files.createTempDirectory("descant").toFile()
    private val bench = Bench(folder.path)

    private fun app(w: Int = 1440, h: Int = 960, phone: Boolean = false, body: ComposeUiTest.(Desk) -> Unit) = runDesktopComposeUiTest(w, h) {
        lateinit var desk: Desk
        mainClock.autoAdvance = false
        setContent { val scope = androidx.compose.runtime.rememberCoroutineScope(); desk = androidx.compose.runtime.remember { Desk(Native, if (phone) Bench(folder.path, true) else bench, scope) }; App(desk) }
        fun settle() = step(this)
        settle()
        body(desk)
    }
    private fun step(t: ComposeUiTest, n: Int = 25) = repeat(n) { t.mainClock.advanceTimeBy(32); Thread.sleep(12) }
    private fun ComposeUiTest.shot(name: String) {
        step(this)
        val dir = System.getenv("DESCANT_SHOTS") ?: return
        val image = onAllNodes(isRoot()).let { all -> all[all.fetchSemanticsNodes().size - 1].captureToImage() }
        File(dir, "$name.png").writeBytes(Image.makeFromBitmap(image.asSkiaBitmap()).encodeToData(EncodedImageFormat.PNG)!!.bytes)
    }
    private fun ComposeUiTest.type(desk: Desk, keys: List<Key>, shift: Boolean = false, ctrl: Boolean = false) {
        onAllNodes(isRoot())[0].performKeyInput {
            if (shift) keyDown(Key.ShiftLeft)
            if (ctrl) keyDown(Key.CtrlLeft)
            for (k in keys) pressKey(k)
            if (shift) keyUp(Key.ShiftLeft)
            if (ctrl) keyUp(Key.CtrlLeft)
        }
        step(this, 6)
        assertNull(desk.state.error)
    }

    @Test fun writes_a_song_with_the_keyboard() = app { desk ->
        shot("home")
        onAllNodesWithText("A song")[0].performClick()
        step(this)
        assertTrue(desk.open)
        shot("blank")
        type(desk, listOf(Key.E, Key.Eight, Key.D, Key.E, Key.Four, Key.G, Key.G, Key.Two))
        assertEquals(1, desk.state.bar - 1)
        assertNotNull(desk.ribbon)
        type(desk, listOf(Key.K))
        step(this)
        onNodeWithContentDescription("Chord here").performTextInput("Am7 ")
        step(this)
        assertNull(desk.state.error)
        shot("written")
        type(desk, listOf(Key.Escape))
        step(this)
        type(desk, listOf(Key.A), ctrl = true)
        type(desk, listOf(Key.T))
        step(this)
        assertEquals(2, desk.state.takes.single().names.size)
        shot("takes")
        type(desk, listOf(Key.Slash))
        step(this)
        assertEquals(Desk.Dialog.Search, desk.dialog)
        onNodeWithContentDescription("Find a sign, a setting or a command").performTextInput("louder")
        shot("search")
        onNodeWithText("Get louder").performClick()
        step(this)
        assertNull(desk.dialog)
        repeat(4) { desk.resize(1) }
        desk.dialog = Desk.Dialog.Share
        shot("large")
    }

    @Test fun every_kind_of_song_can_be_started() = app { desk ->
        for (t in templates) {
            runBlocking { assertNotNull(desk.slow("", "new", "title" to "", "instruments" to t.players, "bars" to 8), t.name) }
            assertEquals(t.players.size, desk.state.parts.size, t.name)
        }
        assertTrue(commands.map { it.name }.toSet().size == commands.size)
    }

    @Test fun words_mouse_and_takes() = app { desk ->
        runBlocking { desk.slow("", "new", "title" to "", "instruments" to listOf("Voice"), "bars" to 4).also { desk.opened(it) } }
        step(this)
        type(desk, listOf(Key.C, Key.D, Key.E, Key.F, Key.G, Key.F, Key.E, Key.D))
        type(desk, listOf(Key.MoveHome))
        type(desk, listOf(Key.L))
        val words = onNodeWithContentDescription("Words for this note")
        for (w in listOf("One ", "lit-", "tle ", "song ")) { words.performTextInput(w); step(this, 4) }
        desk.run("goto", "t" to 10080)
        assertEquals(listOf("lit" to true), desk.state.note!!.lyrics.map { it.text to it.hyphen })
        desk.run("goto", "t" to 30240)
        assertEquals("song", desk.state.note!!.lyrics.single().text)
        // Leaving the box changes nothing that was not typed.
        val before = desk.state.rev
        type(desk, listOf(Key.Escape))
        step(this)
        assertEquals(before, desk.state.rev)

        // Click a note, drag it up two steps, then select a passage by dragging across.
        val sheet = desk.ribbon!!.sheets[0]
        val head = sheet.shapes.filterIsInstance<Glyph>().first { it.owner?.t == 10080L }
        val music = onNode(hasContentDescription("Voice, bar", substring = true))
        val k = minOf((onAllNodes(isRoot())[0].fetchSemanticsNode().size.height - 66 - 348 - 74) / (sheet.h + 1f), 11.5f)
        val high = music.fetchSemanticsNode().size.height
        val at = Offset((head.x + 0.6f) * k, head.y * k + (high - sheet.h * k) / 2)
        music.performMouseInput { moveTo(at); press(); moveBy(Offset(0f, -k * 0.6f)); moveBy(Offset(0f, -k * 0.4f)); release() }
        step(this)
        assertEquals("F5", desk.state.note!!.names.single())
        type(desk, listOf(Key.Z), ctrl = true)
        assertEquals("D5", desk.state.note!!.names.single())
        val x = sheet.systems[0].x(40320) * k
        music.performMouseInput { moveTo(Offset(at.x - k, at.y + 9 * k)); press(); moveTo(Offset(x / 2, at.y)); moveTo(Offset(x, at.y - 3 * k)); release() }
        step(this)
        assertNotNull(desk.state.sel)

        // Type another version, then go back to the first.
        onNodeWithContentDescription("Type a version as letters").let { box ->
            for (part in listOf("e", "8", " d8 e4", " d8 b8", " a4")) { box.performTextInput(part); step(this, 8); box.assertIsFocused() }
        }
        step(this)
        assertEquals("e8 d8 e4 d8 b8 a4", desk.typed)
        assertEquals(2, desk.state.takes.single().names.size)
        shot("typed-take")
        onNodeWithContentDescription("Take A").performClick()
        step(this)
        assertEquals(0, desk.state.takes.single().active)

        // Move a player in the room.
        onNodeWithText("Page and room").performClick()
        step(this)
        onNodeWithContentDescription("drag or use", substring = true).performMouseInput { moveTo(center); press(); moveBy(Offset(60f, 0f)); moveBy(Offset(60f, 40f)); release() }
        step(this)
        assertTrue(desk.state.players[0].x > 20)
        onNodeWithText("Cathedral").performClick()
        assertEquals(3, desk.state.room)
        assertNull(desk.state.error)
        onNodeWithContentDescription("All songs").performClick()
        step(this)
        shot("home-songs")
        waitUntil(timeoutMillis = 10_000) { step(this, 2); onAllNodesWithText("Untitled").fetchSemanticsNodes().isNotEmpty() }
        onNodeWithText("Untitled").assertExists()
    }

    @Test fun songs_go_to_another_device() = app { desk ->
        runBlocking { desk.slow("", "sample", "name" to "hymn"); desk.saveNow() }
        onNodeWithText("Send or receive songs").performClick()
        step(this)
        assertEquals(Desk.Dialog.Near, desk.dialog)
        shot("near")
        // The other device is a second program, built from studio/examples/other.rs.
        val other = System.getenv("DESCANT_OTHER") ?: return@app desk.farAgain()
        val there = Files.createTempDirectory("descant-other").toFile()
        val address = desk.state.nearby!!.address!!
        val to = if (':' in address) address else "$address:47474"
        val run = ProcessBuilder(other, there.path, to, "25").redirectErrorStream(true).redirectOutput(File(there, "log.txt")).start()
        fun wait(what: String, f: () -> Boolean) { repeat(100) { if (!f()) step(this, 4) }; assertTrue(f(), what + ": " + desk.state.nearby) }
        wait("connected") { desk.state.nearby?.link != null }
        shot("near-number")
        onNodeWithText("Yes, the same").performClick()
        wait("agreed") { desk.state.nearby?.link?.ready == true }
        step(this)
        onNodeWithText("Choose all").performClick()
        step(this)
        shot("near-choose")
        onNodeWithText("Send 1").performClick()
        wait("sent") { desk.state.nearby?.link?.sent == 1 }
        assertEquals(1, there.listFiles { f -> f.extension == "descant" }!!.size)
        shot("near-sent")
        run.destroy()
        wait("left") { desk.state.nearby?.link == null }
        desk.farAgain()
        assertNull(desk.state.nearby)
        there.deleteRecursively()
    }
    @Test fun drums_have_pads() {
        for (phone in listOf(false, true)) app(if (phone) 411 else 1200, 860, phone) { desk ->
            runBlocking { desk.slow("", "new", "title" to "", "instruments" to listOf("Drum Set"), "bars" to 4).also { desk.opened(it) } }
            step(this)
            onNodeWithText("Hi-hat").performClick()
            step(this)
            onNodeWithText("At the same time").performClick()
            step(this)
            onNodeWithText("Bass drum").performClick()
            step(this)
            assertEquals(setOf(36, 42), desk.state.note!!.drums.toSet())
            search("cresc").first().go(desk)
            desk.run("jump", "text" to "D.C. al Fine")
            assertNull(desk.state.error)
            shot(if (phone) "drums-phone" else "drums")
        }
    }
    @Test fun works_on_a_phone() = app(411, 860, phone = true) { desk ->
        shot("phone-home")
        onAllNodesWithText("A tune")[0].performClick()
        step(this)
        onNodeWithContentDescription("Eighth note").performClick()
        step(this)
        shot("phone-first")
        assertEquals(8, desk.state.base)
        for (n in listOf("G4", "A4", "B4", "C5")) { onNodeWithContentDescription("Higher steps").assertExists(); onAllNodesWithContentDescription("Write $n").fetchSemanticsNodes().size.let { if (it == 0) onNodeWithContentDescription("Lower steps").performClick() }; step(this, 4); onNodeWithContentDescription("Write $n").performClick(); step(this, 4) }
        assertNull(desk.state.error)
        shot("phone-write")
        assertEquals(3.0, desk.state.beat)
        onNodeWithText("Signs").performClick()
        shot("phone-signs")
        onNodeWithText("Words").performClick()
        shot("phone-words")
        onNodeWithText("Takes").performClick()
        step(this)
        onNodeWithText("Copy these bars").performClick()
        shot("phone-takes")
        onNodeWithText("Page").performClick()
        shot("phone-page")
        desk.dialog = Desk.Dialog.Players
        shot("phone-players")
        desk.dialog = Desk.Dialog.New
        shot("phone-new")
        desk.dialog = null
        step(this)
        // A tap on the music selects it; a finger drag scrolls instead.
        onNodeWithText("Sketch").performClick()
        step(this)
        onNode(hasContentDescription("Voice, bar", substring = true)).let { music ->
            val before = desk.state
            music.performTouchInput { swipeLeft() }
            step(this)
            assertEquals(before, desk.state)
            music.performTouchInput { click(Offset(centerX, centerY)) }
            step(this)
            assertNull(desk.state.sel)
        }
    }

    @Test fun fits_a_laptop() = app(1200, 732) { desk ->
        runBlocking { desk.opened(desk.slow("Opening", "sample", "name" to "song")) }
        shot("laptop")
        onNodeWithContentDescription("Words for this note").assertIsDisplayed()
        onNodeWithText("Find anything").assertIsDisplayed()
    }

    @Test fun players_come_and_go() = app { desk ->
        onNodeWithText("Choose players, key and meter").performClick()
        step(this)
        onNodeWithText("Flute").performClick()
        step(this)
        onNodeWithContentDescription("Remove Voice").performClick()
        step(this)
        onNodeWithContentDescription("Remove Voice").assertDoesNotExist()
        onNodeWithText("Start writing").performClick()
        step(this)
        assertEquals(listOf("Flute", "Piano"), desk.state.parts.map { it.name })
        onNodeWithText("Instruments").performClick()
        step(this)
        onNodeWithText("Oboe").performClick()
        step(this)
        onNodeWithContentDescription("Remove Oboe").assertExists()
        onNodeWithContentDescription("Move Oboe up").performClick()
        step(this)
        onNodeWithContentDescription("Remove Flute").performClick()
        step(this)
        assertEquals(listOf("Oboe", "Piano"), desk.state.parts.map { it.name })
        onNodeWithContentDescription("Remove Flute").assertDoesNotExist()
    }

    @Test fun words_typed_fast_are_not_lost() = repeat(6) { n ->
        app { desk ->
            runBlocking { desk.slow("", "new", "title" to "", "instruments" to listOf("Voice"), "bars" to 4).also { desk.opened(it) } }
            step(this)
            type(desk, listOf(Key.C, Key.D, Key.E, Key.F, Key.G, Key.F, Key.E, Key.D))
            type(desk, listOf(Key.MoveHome, Key.L))
            // One letter at a time, with less and less time for the screen to keep up.
            for (c in "One lit-tle song to sing-ing ") { onNodeWithContentDescription("Words for this note").performTextInput("$c"); step(this, (5 - n).coerceAtLeast(0)) }
            step(this)
            val got = List(6) { i -> desk.run("goto", "t" to i * 10080L)!!.note!!.lyrics.joinToString { it.text + if (it.hyphen) "-" else "" } }
            assertEquals(listOf("One", "lit-", "tle", "song", "to", "sing-"), got, "with ${5 - n} steps")
        }
    }

    @Test fun fits_a_small_window() = app(900, 640) { desk ->
        runBlocking { desk.opened(desk.slow("Opening", "sample", "name" to "hymn")) }
        shot("small-sketch")
        onNodeWithText("Share").assertIsDisplayed()
        onNodeWithText("Play").assertIsDisplayed()
        desk.show(Desk.Tab.Page)
        step(this, 40)
        shot("small-page")
    }

    /** An orchestra for some 250 bars: writing a note must not feel slow. */
    @Test fun keeps_up_with_a_long_score() = app { desk ->
        runBlocking { desk.slow("", "sample", "name" to "orchestra") }
        repeat(3) {
            desk.run("all")
            desk.run("copy")
            desk.run("move", "by" to 1, "unit" to "end")
            val end = desk.state.end
            desk.run("add_bars", "n" to desk.state.bars)
            desk.run("goto", "t" to end)
            desk.run("paste")
            assertNull(desk.state.error)
        }
        desk.open = true
        desk.run("move", "by" to -1, "unit" to "end")
        repeat(3) { Picture.read(Native.picture("ribbon")) }
        fun ms(f: () -> Unit): Long { val t = System.nanoTime(); f(); return (System.nanoTime() - t) / 1_000_000 }
        var bytes = ByteArray(0)
        val note = ms { desk.run("note", "step" to 2, "chord" to false) }
        val draw = ms { bytes = Native.picture("ribbon") }
        val read = ms { Picture.read(bytes) }
        val page = ms { Native.picture("page") }
        println("TIMES bars ${desk.state.bars}: note $note ms, ribbon $draw ms, ${bytes.size / 1000} kB read in $read ms, pages $page ms")
        assertTrue(note + draw + read < 2000)
    }

    /** Needs a microphone that hears DESCANT_TUNE when it is played: C, E, G, G, A, C, in quarters and eighths at 96. */
    @Test fun writes_down_a_hummed_tune() = app { desk ->
        val tune = System.getenv("DESCANT_TUNE") ?: return@app
        runBlocking { desk.slow("", "new", "title" to "", "instruments" to listOf("Voice"), "bars" to 4).also { desk.opened(it) } }
        step(this)
        onNodeWithText("Hum it").performClick()
        step(this)
        assertTrue(desk.state.humming, "${desk.notice}")
        ProcessBuilder("paplay", tune).start().waitFor()
        onNodeWithText("Done humming").performClick()
        step(this, 60)
        shot("hummed")
        desk.run("move", "by" to -1, "unit" to "end")
        val heard = List(6) { desk.state.note?.let { n -> n.names.single() + " " + length(n.dur) }.also { desk.run("move", "by" to 1) } }
        assertEquals(listOf("C4 quarter note", "E4 quarter note", "G4 quarter note", "G4 eighth note", "A4 eighth note", "C5 half note"), heard)
    }

    /** Only where there is a sound file and somewhere to play it. */
    @Test fun plays_aloud() = app { desk ->
        if (System.getenv("DESCANT_SOUNDS") == null) return@app
        repeat(100) { if (!desk.state.sound) { desk.run("look"); step(this, 5) } }
        assertTrue(desk.state.sound)
        runBlocking { desk.opened(desk.slow("Opening", "sample", "name" to "song")) }
        step(this)
        onNodeWithText("Play").performClick()
        val from = System.nanoTime()
        while (System.nanoTime() - from < 3_000_000_000) { mainClock.advanceTimeByFrame(); Thread.sleep(10) }
        assertTrue(desk.playing)
        assertTrue(desk.at in 30_000..70_000, "${desk.at}")
        shot("playing")
        onNodeWithText("Stop").performClick()
        step(this)
        assertFalse(desk.playing)
    }

    @Test fun shows_the_examples() = app { desk ->
        for (name in listOf("song", "hymn", "orchestra")) {
            runBlocking { desk.opened(desk.slow("Opening", "sample", "name" to name)) }
            step(this)
            shot("$name-sketch")
            onNodeWithText("Page and room").performClick()
            step(this, 40)
            assertTrue(desk.page!!.sheets.isNotEmpty())
            shot("$name-page")
        }
        desk.dialog = Desk.Dialog.Players
        shot("players")
        desk.dialog = Desk.Dialog.Share
        shot("share")
        desk.dialog = Desk.Dialog.New
        shot("new")
        desk.find(Desk.Dialog.Proof)
        shot("proof")
        desk.dialog = Desk.Dialog.Keys
        shot("keys")
    }
}
