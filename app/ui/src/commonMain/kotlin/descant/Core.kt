package descant

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.*

/** What the screens need from the Rust side. */
interface Core {
    fun run(cmd: String): String
    fun picture(which: String): ByteArray
    fun symbols(): String
    fun poll(): Long
    fun scan()
}

/** What differs between a computer and a phone. */
interface Platform {
    val songs: String
    val sounds: String?
    val phone: Boolean
    /** How much larger than the system says things should be, before the person changes it. */
    val scale: Float get() = 1f
    /** Small choices kept between runs. */
    fun recall(name: String): String? = null
    fun keep(name: String, value: String) {}
    /** What other devices call this one. */
    val device: String get() = "Descant"
    /** Called around the time other devices can find this one. */
    fun findable(on: Boolean) {}
    suspend fun pickSong(): String?
    /** Somewhere to write a file of this name, or null when the person changed their mind. */
    suspend fun pickTarget(name: String): String?
    suspend fun pickFolder(): String?
    /** Show a finished file to the person. */
    fun reveal(path: String)
    fun print(path: String)
    /** Ask to use the microphone; false when refused. */
    suspend fun microphone(): Boolean = true
}

@Serializable data class Caret(val part: Int = 0, val staff: Int = 0, val voice: Int = 0, val t: Long = 0)
@Serializable data class Selection(val from: Long, val to: Long, val staves: List<List<Int>>)
@Serializable data class Lyric(val verse: Int, val text: String, val hyphen: Boolean)
@Serializable data class NoteInfo(
    val t: Long, val dur: Long, val names: List<String>, val arts: List<String>, val tie: Boolean,
    val tremolo: Int, val pair: Int = 0, val drums: List<Int> = emptyList(), val grace: Boolean, val slur: Boolean, val lyrics: List<Lyric> = emptyList(),
)
@Serializable data class MarkInfo(val kind: String, val text: String)
@Serializable data class VoiceInfo(val lane: List<Int>, val name: String)
@Serializable data class PartInfo(val id: Int, val name: String, val short: String, val staves: Int, val voices: List<VoiceInfo>)
@Serializable data class TakeInfo(val id: Int, val from: Long, val to: Long, val names: List<String>, val active: Int, val parts: List<Int>)
@Serializable data class PlayerInfo(val part: Int, val name: String, val x: Int, val y: Int)

@Serializable data class Device(val name: String, val address: String)
@Serializable data class Link(
    val name: String, val number: String, val agreed: Boolean, val ready: Boolean, val asked: Int, val sent: Int,
    val got: List<String>, val same: Int, val trouble: List<String>,
)
@Serializable data class Nearby(
    val name: String, val address: String? = null, val calling: Boolean = false, val error: String? = null,
    val seen: List<Device> = emptyList(), val link: Link? = null,
)

@Serializable data class State(
    val rev: Long = 0, val title: String = "", val composer: String = "", val path: String? = null, val dirty: Boolean = false,
    val undo: String? = null, val redo: String? = null,
    val caret: Caret = Caret(), val on: Long? = null, val fresh: Boolean = false, val sel: Selection? = null,
    val bar: Int = 0, val bars: Int = 0, val end: Long = 0, val beat: Double = 1.0,
    val key: Int = 0, val meter: List<Int> = listOf(4, 4), val tempo: Int = 96,
    val base: Int = 4, val dots: Int = 0, val triplet: Boolean = false,
    val note: NoteInfo? = null, val marks: List<MarkInfo> = emptyList(), val chord: String? = null, val rehearsal: String? = null,
    val parts: List<PartInfo> = emptyList(), val takes: List<TakeInfo> = emptyList(), val focus: Int? = null,
    val concert: Boolean = false, val transposes: Boolean = false,
    val players: List<PlayerInfo> = emptyList(), val room: Int = 1, val solo: Int? = null, val near: Int = 34,
    val speed: Int = 100, val metronome: Boolean = false, val sound: Boolean = false,
    val keyboards: List<String> = emptyList(), val listen: Boolean = true,
    val recording: Boolean = false, val humming: Boolean = false, val copied: Boolean = false,
    /** The staff with the caret is a drum set. */
    val drums: Boolean = false,
    @SerialName("near_by") val nearby: Nearby? = null,
    val error: String? = null, val answer: JsonElement? = null,
)

@Serializable data class Song(
    val path: String, val title: String, val composer: String = "", val parts: List<String> = emptyList(),
    val bars: Int = 0, val `when`: Long = 0, val broken: String? = null,
)
@Serializable data class Issue(val part: String, val id: Int? = null, val bar: Int, val t: Long, val message: String)
@Serializable data class Suggestion(val t: Long, val bar: Int, val chord: String)
@Serializable data class Instrument(val name: String, val family: String)

val json = Json { ignoreUnknownKeys = true }

fun cmd(name: String, vararg args: Pair<String, Any?>): JsonObject = buildJsonObject {
    put("do", name)
    for ((k, v) in args) put(k, toJson(v))
}
private fun toJson(v: Any?): JsonElement = when (v) {
    null -> JsonNull
    is JsonElement -> v
    is Boolean -> JsonPrimitive(v)
    is Number -> JsonPrimitive(v)
    is List<*> -> JsonArray(v.map(::toJson))
    is Map<*, *> -> JsonObject(v.entries.associate { it.key.toString() to toJson(it.value) })
    else -> JsonPrimitive(v.toString())
}
