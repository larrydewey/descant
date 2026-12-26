package descant

import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.vector.PathParser
import kotlin.math.max
import kotlin.math.min

/** Reads the little-endian drawings that `studio/src/view.rs` writes. */
private class Reader(val b: ByteArray) {
    var at = 0
    fun u8() = b[at++].toInt() and 0xFF
    fun u16() = u8() or (u8() shl 8)
    fun i32() = u16() or (u16() shl 16)
    fun i64() = (i32().toLong() and 0xFFFFFFFFL) or (i32().toLong() shl 32)
    fun f() = Float.fromBits(i32())
    fun text(n: Int) = b.decodeToString(at, at + n).also { at += n }
}

/** The note or chord a shape belongs to. */
class Owner(val part: Int, val staff: Int, val voice: Int, val t: Long, val dur: Long)

sealed class Piece(val x0: Float, val x1: Float, val y0: Float, val y1: Float) {
    var owner: Owner? = null
}
class Glyph(val id: Int, val x: Float, val y: Float, val k: Float) : Piece(x - 1, x + 6 * k, y - 6 * max(k, 1f), y + 4 * max(k, 1f))
class Line(val a: Float, val b: Float, val c: Float, val d: Float, val w: Float) : Piece(min(a, c), max(a, c), min(b, d), max(b, d)) {
    var staff = false
}
class Poly(val p: FloatArray) : Piece(p.even { a, b -> min(a, b) }, p.even { a, b -> max(a, b) }, p.odd { a, b -> min(a, b) }, p.odd { a, b -> max(a, b) })
class Arc(val a: Float, val b: Float, val c: Float, val d: Float, val h: Float) : Piece(min(a, c), max(a, c), min(b, d) - 9, max(b, d) + 9)
class Words(val x: Float, val y: Float, val size: Float, val anchor: Int, val face: Int, val s: String) :
    Piece(x - s.length * size, x + s.length * size, y - size, y + size)

private fun FloatArray.even(f: (Float, Float) -> Float): Float = indices.step(2).map { this[it] }.reduce(f)
private fun FloatArray.odd(f: (Float, Float) -> Float): Float = indices.step(2).map { this[it + 1] }.reduce(f)

class StaffLine(val part: Int, val staff: Int, val x0: Float, val x1: Float, val y: Float, val system: Int)
class SystemLine(val y0: Float, val y1: Float) {
    val times = ArrayList<Pair<Long, Float>>()
    val from get() = times.firstOrNull()?.first ?: 0
    val to get() = times.lastOrNull()?.first ?: 0
    fun x(t: Long): Float {
        if (times.isEmpty()) return 0f
        var i = times.binarySearchBy(t) { it.first }
        if (i >= 0) return times[i].second
        i = -i - 1
        if (i == 0) return times[0].second
        if (i == times.size) return times.last().second
        val (a, b) = times[i - 1] to times[i]
        return a.second + (b.second - a.second) * (t - a.first) / (b.first - a.first).toFloat()
    }
}

/** One page, or the whole ribbon, with its shapes sorted into strips so that only what shows is drawn. */
class Sheet(val w: Float, val h: Float, val shapes: List<Piece>, val staves: List<StaffLine>, val systems: List<SystemLine>) {
    private val strips = HashMap<Int, MutableList<Piece>>()
    private val wide = ArrayList<Piece>()
    init {
        for (s in shapes) {
            if (s.x1 - s.x0 > STRIP) wide.add(s) else strips.getOrPut((s.x0 / STRIP).toInt()) { ArrayList() }.add(s)
        }
    }
    fun visible(x0: Float, x1: Float, draw: (Piece) -> Unit) {
        for (s in wide) if (s.x1 >= x0 && s.x0 <= x1) draw(s)
        for (i in ((x0 / STRIP).toInt() - 1)..(x1 / STRIP).toInt()) strips[i]?.forEach { if (it.x1 >= x0 && it.x0 <= x1) draw(it) }
    }
    fun system(t: Long): SystemLine? = systems.firstOrNull { t >= it.from && t < it.to } ?: systems.lastOrNull { t >= it.from && t <= it.to }

    companion object { private const val STRIP = 60f }
}
class Picture(val mm: Float, val sheets: List<Sheet>) {
    companion object {
        fun read(b: ByteArray): Picture {
            if (b.size < 8) return Picture(1f, emptyList())
            val r = Reader(b)
            val mm = r.f()
            return Picture(mm, List(r.i32()) {
                val (w, h) = r.f() to r.f()
                val shapes = ArrayList<Piece>()
                val staves = ArrayList<StaffLine>()
                val systems = ArrayList<SystemLine>()
                var owner: Owner? = null
                fun add(s: Piece) { s.owner = owner; shapes.add(s) }
                repeat(r.i32()) {
                    when (val kind = r.u8()) {
                        0 -> add(Glyph(r.u16(), r.f(), r.f(), r.f()))
                        1 -> add(Line(r.f(), r.f(), r.f(), r.f(), r.f()))
                        2 -> { val n = r.u16(); add(Poly(FloatArray(n * 2) { r.f() })) }
                        3 -> add(Arc(r.f(), r.f(), r.f(), r.f(), r.f()))
                        4 -> { val (x, y, size) = Triple(r.f(), r.f(), r.f()); val a = r.u8(); val f = r.u8(); add(Words(x, y, size, a, f, r.text(r.u16()))) }
                        5 -> owner = Owner(r.i32(), r.u8(), r.u8(), r.i64(), r.i64())
                        6 -> owner = null
                        7 -> {
                            // The five lines come just before the staff that names them.
                            for (i in 1..5) (shapes.getOrNull(shapes.size - i) as? Line)?.staff = true
                            staves.add(StaffLine(r.i32(), r.u8(), r.f(), r.f(), r.f(), systems.size - 1))
                        }
                        8 -> { val t = r.i64(); systems.last().times.add(t to r.f()) }
                        9 -> systems.add(SystemLine(r.f(), r.f()))
                        else -> error("drawing step $kind")
                    }
                }
                Sheet(w, h, shapes, staves, systems)
            })
        }
    }
}

/** Outlines of the music symbols, ten units to a staff space. */
class Symbols(text: String) {
    private val names = ArrayList<String>()
    private val paths = ArrayList<Path>()
    init {
        for (l in text.lines()) {
            val i = l.indexOf(' ')
            names.add(l.take(i))
            paths.add(PathParser().parsePathString(l.substring(i + 1)).toPath())
        }
    }
    private val brace = names.indexOf("brace")
    fun isBrace(id: Int) = id == brace
    operator fun get(id: Int): Path? = paths.getOrNull(id)
    operator fun get(name: String): Path = paths[names.indexOf(name)]
}
