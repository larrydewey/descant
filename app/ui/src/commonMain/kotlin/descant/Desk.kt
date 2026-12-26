package descant

import androidx.compose.runtime.*
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.Channel
import kotlinx.serialization.json.*
import kotlin.math.roundToInt

/** What is on the desk: the open song, its drawings, and everything the person does to it. */
class Desk(val core: Core, val platform: Platform, val scope: CoroutineScope, private val back: CoroutineDispatcher = Dispatchers.Default) {
    var state by mutableStateOf(State())
        private set
    var ribbon by mutableStateOf<Picture?>(null)
        private set
    var page by mutableStateOf<Picture?>(null)
        private set
    /** Previews of the takes in view, by "set:n". */
    val previews = mutableStateMapOf<String, Pair<Long, Picture>>()
    val symbols = Symbols(core.symbols())

    var open by mutableStateOf(false)
    var tab by mutableStateOf(Tab.Sketch)
    var pageOf by mutableStateOf<Int?>(null)
    var paper by mutableStateOf(platform.recall("paper") ?: "letter")
        private set
    fun choosePaper(p: String) { paper = p; platform.keep("paper", p) }
    /** The size of everything on screen. */
    var size by mutableStateOf(platform.recall("size")?.toFloatOrNull()?.coerceIn(0.6f, 3f) ?: 1f)
        private set
    fun resize(by: Int) {
        size = if (by == 0) 1f else ((size * 10).roundToInt() + by).coerceIn(6, 30) / 10f
        platform.keep("size", size.toString())
    }
    var again by mutableStateOf(false)
    var playing by mutableStateOf(false)
        private set
    var at by mutableStateOf(0L)
        private set
    /** Something to tell the person, and whether it is a problem. */
    var notice by mutableStateOf<Pair<String, Boolean>?>(null)
    var busy by mutableStateOf<String?>(null)
    var dialog by mutableStateOf<Dialog?>(null)
    var typed by mutableStateOf("")
    /** Set to put the cursor in the words or chord box. */
    var wantWords by mutableStateOf(0)
    var wantChord by mutableStateOf(0)

    enum class Tab { Sketch, Page }
    enum class Dialog { New, Search, Players, Proof, Suggest, Share, Keys, Title, Lost, Near }
    var issues by mutableStateOf<List<Issue>>(emptyList())
    var suggestions by mutableStateOf<List<Suggestion>>(emptyList())
    var lost by mutableStateOf<List<Pair<String, Int>>>(emptyList())

    private val draw = Channel<Unit>(Channel.CONFLATED)
    private var saving: Job? = null

    init {
        scope.launch { for (x in draw) redraw() }
        scope.launch {
            withContext(Dispatchers.IO) { core.run(cmd("folder", "path" to platform.songs).toString()) }
            withContext(Dispatchers.IO) { platform.sounds }?.let { path ->
                val r = withContext(Dispatchers.IO) { take(core.run(cmd("sounds", "path" to path).toString())) }
                state = now()
                r.error?.let { notice = "There will be no sound: $it" to true }
            }
        }
        scope.launch {
            while (isActive) {
                withContext(Dispatchers.IO) { core.scan() }
                delay(3000)
            }
        }
    }
    private fun take(s: String): State = json.decodeFromString(State.serializer(), s)
    private fun now(): State = take(core.run(cmd("look").toString()))
    private suspend fun redraw() {
        val s = state
        if (!open) return
        if (tab == Tab.Sketch) {
            ribbon = withContext(back) { Picture.read(core.picture("ribbon")) }
            val sets = s.takes.filter { it.id == s.focus }
            val keep = sets.flatMap { t -> t.names.indices.map { "${t.id}:$it" } }.toSet()
            previews.keys.filter { it !in keep }.forEach { previews.remove(it) }
            for (k in keep) if (previews[k]?.first != s.rev) previews[k] = s.rev to withContext(back) { Picture.read(core.picture("take:$k")) }
        } else {
            val which = pageOf?.let { "page:$it" } ?: "page"
            page = withContext(back) { Picture.read(core.picture(which)) }
        }
    }
    fun refresh() { draw.trySend(Unit) }

    /** Do something now. Returns the answer, or null when it could not be done and the person was told why. */
    fun run(name: String, vararg args: Pair<String, Any?>, quiet: Boolean = false): State? = settle(take(core.run(cmd(name, *args).toString())), quiet)

    private fun settle(s: State, quiet: Boolean = false): State? {
        val before = state
        state = s
        if (s.rev != before.rev || s.focus != before.focus) refresh()
        if (s.dirty) save()
        if (s.error != null) {
            if (!quiet) notice = s.error to true
            return null
        }
        if (notice?.second == true) notice = null
        return s
    }
    /** For things that take a while: the screen stays alive and says what is going on. */
    suspend fun slow(what: String, name: String, vararg args: Pair<String, Any?>): State? {
        busy = what
        try {
            val before = state
            val r = withContext(Dispatchers.IO) { take(core.run(cmd(name, *args).toString())) }
            // If more was done meanwhile, this result is already old; keep only its answer.
            return settle(if (state === before) r else now().copy(answer = r.answer, error = r.error))
        } finally {
            busy = null
        }
    }
    private fun save() {
        saving?.cancel()
        saving = scope.launch {
            delay(900)
            saveNow()
        }
    }
    suspend fun saveNow() {
        val s = withContext(Dispatchers.IO) { take(core.run(cmd("save").toString())) }
        if (s.error != null) notice = s.error to true
        // Only what saving changes, so that nothing done meanwhile is undone on screen.
        state = state.copy(dirty = s.dirty, path = s.path)
    }

    fun opened(s: State?) {
        if (s == null) return
        open = true
        tab = Tab.Sketch
        pageOf = null
        ribbon = null
        page = null
        typed = ""
        previews.clear()
        refresh()
        val gone = (s.answer as? JsonObject)?.get("lost") as? JsonArray
        lost = gone?.map { it.jsonArray[0].jsonPrimitive.content to it.jsonArray[1].jsonPrimitive.int }.orEmpty()
        if (lost.isNotEmpty()) dialog = Dialog.Lost
    }
    fun close() {
        run("stop", quiet = true)
        scope.launch {
            saveNow()
            open = false
            notice = null
        }
    }
    fun start(title: String, composer: String, players: List<String>, key: Int, meter: Pair<Int, Int>, tempo: Int, pickup: Long) = scope.launch {
        opened(slow("Setting up", "new", "title" to title, "composer" to composer, "instruments" to players, "key" to key, "num" to meter.first, "den" to meter.second, "tempo" to tempo, "pickup" to pickup, "bars" to 8))
    }
    fun openFile(path: String) = scope.launch { opened(slow("Opening", "open", "path" to path)) }
    fun pickFile() = scope.launch { platform.pickSong()?.let { opened(slow("Opening", "open", "path" to it)) } }

    fun togglePlay() { if (playing) run("stop") else run("play", "again" to again) }
    fun export(ext: String, part: Int? = null) = scope.launch {
        val who = part?.let { id -> state.parts.firstOrNull { it.id == id }?.name }
        val name = listOfNotNull(state.title.ifBlank { "Untitled" }, who).joinToString(" - ").replace(Regex("""[/\\:*?"<>|]"""), " ")
        val path = platform.pickTarget("$name.$ext") ?: return@launch
        val page = mapOf("part" to part, "paper" to paper, "concert" to state.concert)
        if (slow(if (ext == "wav") "Recording" else "Saving", "export", "path" to path, "page" to page) != null) {
            notice = "Saved ${path.substringAfterLast('/').substringAfterLast('\\')}" to false
            if (platform.phone) platform.reveal(path)
        }
    }
    fun printPage() = scope.launch {
        val dir = platform.songs
        val out = "$dir/.print.pdf"
        val page = mapOf("part" to pageOf, "paper" to paper, "concert" to state.concert)
        if (slow("Preparing pages", "export", "path" to out, "page" to page) != null) platform.print(out)
    }
    fun allParts() = scope.launch {
        val dir = platform.pickFolder() ?: return@launch
        val s = slow("Making parts", "parts", "folder" to dir, "page" to mapOf("paper" to paper))
        if (s != null) notice = "Saved ${(s.answer as JsonArray).size} parts" to false
    }
    fun hum() = scope.launch {
        if (state.humming) slow("Writing down what you hummed", "hum", "on" to false)?.let {
            val n = (it.answer as? JsonObject)?.get("notes")?.jsonPrimitive?.int
            notice = "Heard $n notes" to false
        } else if (platform.microphone()) run("hum", "on" to true)
        else notice = "Descant needs the microphone to hear you hum" to true
    }
    /** Let other devices find this one, for as long as the screen for it is open. */
    fun near() {
        platform.findable(true)
        if (run("near", "on" to true, "name" to platform.device) != null) dialog = Dialog.Near else platform.findable(false)
    }
    fun farAgain() {
        run("near", "on" to false, quiet = true)
        platform.findable(false)
        dialog = null
    }
    fun find(what: Dialog) {
        when (what) {
            Dialog.Near -> near()
            Dialog.Proof -> run("proofread")?.let { issues = json.decodeFromJsonElement(kotlinx.serialization.builtins.ListSerializer(Issue.serializer()), it.answer!!); dialog = what }
            Dialog.Suggest -> run("suggest")?.let { suggestions = json.decodeFromJsonElement(kotlinx.serialization.builtins.ListSerializer(Suggestion.serializer()), it.answer!!); dialog = what }
            else -> dialog = what
        }
    }

    /** Follow the sound and the keyboards. Called once a frame while playing, and often otherwise. */
    fun poll() {
        val p = core.poll()
        val now = p and 1L == 1L
        if (now || playing) at = p shr 2
        if (now != playing) {
            playing = now
            if (!now && state.recording) run("record", "on" to false)
        }
        if (p and 2L == 2L) run("look")
    }
}
