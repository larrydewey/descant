package descant

/** The Rust side. Everything musical happens there; see `studio/src/lib.rs`. */
object Native : Core {
    init {
        val path = System.getProperty("descant.native")
        if (path != null) System.load(path) else System.loadLibrary("descant")
    }
    external override fun run(cmd: String): String
    external override fun picture(which: String): ByteArray
    external override fun symbols(): String
    external override fun poll(): Long
    external override fun scan()
    /** Android only: which app this is, before anything else. */
    external fun attach(app: Any)
}
