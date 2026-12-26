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

private class Bench(override val songs: String) : Platform {
    override val sounds: String? = System.getenv("DESCANT_SOUNDS")
    override val phone = false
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

    private fun app(w: Int = 1440, h: Int = 960, body: ComposeUiTest.(Desk) -> Unit) = runDesktopComposeUiTest(w, h) {
        val scope = CoroutineScope(Dispatchers.Unconfined + SupervisorJob())
        lateinit var desk: Desk
        mainClock.autoAdvance = false
        setContent { desk = androidx.compose.runtime.remember { Desk(Native, bench, scope) }; App(desk) }
        fun settle() = step(this)
        settle()
        try { body(desk) } finally { scope.cancel() }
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
