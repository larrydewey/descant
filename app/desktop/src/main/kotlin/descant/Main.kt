package descant

import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.*
import androidx.compose.ui.window.*
import kotlinx.coroutines.*
import java.awt.Desktop
import java.awt.FileDialog
import java.awt.Frame
import java.io.File
import javax.swing.JFileChooser

/** Files the build puts beside the program: the sounds and the Rust library. */
private fun beside(name: String): File? {
    val dirs = listOfNotNull(System.getProperty("descant.files"), System.getProperty("compose.application.resources.dir"))
    return dirs.map { File(it, name) }.firstOrNull { it.exists() }
}

private val linux = System.getProperty("os.name") == "Linux"

/**
 * Java and Compose disagree about large screens on Linux, so neither is asked. The desktop says how much larger
 * things should be; whole steps can be too much for a small screen, so there is always room for the score.
 */
private fun linuxScale(): Float {
    val dpi = runCatching { (java.awt.Toolkit.getDefaultToolkit().getDesktopProperty("gnome.Xft/DPI") as? Int)?.let { it / 1024f / 96f } }.getOrNull()
    val asked = dpi?.takeIf { it > 1.05f } ?: System.getenv("GDK_SCALE")?.toFloatOrNull() ?: 1f
    val screen = java.awt.Toolkit.getDefaultToolkit().screenSize
    val most = minOf(screen.width / 1240f, screen.height / 780f)
    return (minOf(asked, most) * 4).toInt().coerceAtLeast(4) / 4f
}

class Computer : Platform {
    var frame: Frame? = null
    override val phone = false
    override val songs: String = System.getenv("DESCANT_SONGS") ?: run {
        val home = System.getProperty("user.home")
        val documents = runCatching { ProcessBuilder("xdg-user-dir", "DOCUMENTS").start().inputStream.bufferedReader().readText().trim() }.getOrNull()
            ?.takeIf { it.isNotEmpty() && it != home } ?: "$home/Documents"
        if (File(documents).isDirectory) "$documents/Descant" else "$home/Descant"
    }
    private val kept = java.util.prefs.Preferences.userRoot().node("descant")
    override fun recall(name: String): String? = kept.get(name, null) ?: when (name) {
        "paper" -> if (java.util.Locale.getDefault().country in setOf("US", "CA", "MX", "PH", "CL", "CO")) "letter" else "a4"
        else -> null
    }
    override fun keep(name: String, value: String) = kept.put(name, value)
    override val scale: Float = if (linux) linuxScale() else 1f
    override val device: String by lazy {
        val name = System.getenv("COMPUTERNAME") ?: runCatching { File("/etc/hostname").readText().trim() }.getOrNull()?.ifBlank { null }
            ?: runCatching { java.net.InetAddress.getLocalHost().hostName.substringBefore('.') }.getOrNull()
        name ?: "Computer"
    }
    override val sounds = beside("sounds.sf2")?.path

    private suspend fun ask(mode: Int, title: String, name: String? = null): String? = withContext(Dispatchers.Main) {
        val d = FileDialog(frame, title, mode)
        if (name != null) d.file = name
        d.isVisible = true
        d.file?.let { File(d.directory, it).path }
    }
    override suspend fun pickSong() = ask(FileDialog.LOAD, "Open a song: Descant, MuseScore, MusicXML or MIDI")
    override suspend fun pickTarget(name: String): String? {
        val path = ask(FileDialog.SAVE, "Save", name) ?: return null
        val ext = "." + name.substringAfterLast('.')
        return if (path.endsWith(ext, ignoreCase = true)) path else path + ext
    }
    override suspend fun pickFolder(): String? = withContext(Dispatchers.Main) {
        val c = JFileChooser().apply { fileSelectionMode = JFileChooser.DIRECTORIES_ONLY; dialogTitle = "Choose a folder for the parts" }
        if (c.showSaveDialog(frame) == JFileChooser.APPROVE_OPTION) c.selectedFile.path else null
    }
    override fun reveal(path: String) = print(path)
    /** Hand the pages to the program this computer shows PDFs with, which prints them properly. */
    override fun print(path: String) {
        CoroutineScope(Dispatchers.IO).launch {
            runCatching { Desktop.getDesktop().open(File(path)) }.onFailure { ProcessBuilder("xdg-open", path).start() }
        }
    }
}

/** As large as is comfortable, on a screen of any size. */
private fun roomy(scale: Float): DpSize {
    val screen = java.awt.GraphicsEnvironment.getLocalGraphicsEnvironment().maximumWindowBounds
    return DpSize(minOf(1440 * scale, screen.width * 0.94f).dp, minOf(960 * scale, screen.height * 0.94f).dp)
}

fun main(args: Array<String>) {
    if (linux) System.setProperty("sun.java2d.uiScale", "1")
    System.setProperty("apple.awt.application.name", "Descant")
    val lib = beside(System.mapLibraryName("descant"))
    if (lib != null) System.setProperty("descant.native", lib.path)
    application {
        val scope = rememberCoroutineScope()
        val computer = remember { Computer() }
        val desk = remember { Desk(Native, computer, scope).also { d -> args.firstOrNull()?.let { d.openFile(File(it).absolutePath) } } }
        var warned by remember { mutableStateOf(false) }
        Window(
            onCloseRequest = {
                runBlocking { desk.saveNow() }
                // If the song cannot be saved, say why instead of losing it. Closing again closes.
                if (!desk.state.dirty || warned) exitApplication() else warned = true
            },
            state = rememberWindowState(size = remember { roomy(computer.scale) }, position = WindowPosition(Alignment.Center)),
            icon = painterResource("icon.png"),
            title = if (desk.open) "${desk.state.title.ifBlank { "Untitled" }} - Descant" else "Descant",
        ) {
            window.minimumSize = java.awt.Dimension((900 * computer.scale).toInt(), (640 * computer.scale).toInt())
            computer.frame = window
            // macOS hands over files this way when one is opened from the Finder.
            LaunchedEffect(Unit) {
                if (Desktop.isDesktopSupported() && Desktop.getDesktop().isSupported(Desktop.Action.APP_OPEN_FILE))
                    Desktop.getDesktop().setOpenFileHandler { e -> e.files.firstOrNull()?.let { desk.openFile(it.path) } }
            }
            App(desk)
            System.getenv("DESCANT_TRY")?.let { LaunchedEffect(Unit) { tryOut(desk, File(it)) } }
        }
    }
}

/** For testing a finished download: opens an example in the real window, plays it, saves it and says how it went. */
private suspend fun tryOut(desk: Desk, report: File) {
    val lines = ArrayList<String>()
    fun check(what: String, ok: Boolean) { lines.add("$what: ${if (ok) "yes" else "NO"}") }
    runCatching {
        delay(2000)
        desk.opened(desk.slow("Opening", "sample", "name" to "song"))
        delay(1500)
        check("Drawn", desk.ribbon?.sheets?.isNotEmpty() == true)
        desk.run("note", "step" to 2, "chord" to false)
        desk.saveNow()
        check("Saved", desk.state.path?.let { File(it).length() > 100 } == true)
        val pdf = File(report.parentFile, "song.pdf")
        desk.slow("", "export", "path" to pdf.path)
        check("Printed", pdf.length() > 10_000)
        val wav = File(report.parentFile, "song.wav")
        // The sounds are read in the background.
        repeat(40) { if (desk.slow("", "export", "path" to wav.path) == null) delay(500) }
        check("Recorded", wav.length() > 1_000_000)
        desk.show(Desk.Tab.Page)
        delay(1000)
        check("Pages", desk.page?.sheets?.isNotEmpty() == true)
        // Test machines often have no sound card, so this is only reported.
        if (desk.run("play", quiet = true) != null) { delay(1500); lines.add("Playing aloud: ${if (desk.at > 0) "yes" else "no"}"); desk.run("stop") } else lines.add("Playing aloud: no")
        wav.delete()
    }.onFailure { lines.add("NO: $it") }
    if (lines.none { "NO" in it }) lines.add("The app works.")
    report.writeText(lines.joinToString("\n", postfix = "\n"))
    println(lines.joinToString("\n"))
    kotlin.system.exitProcess(0)
}
