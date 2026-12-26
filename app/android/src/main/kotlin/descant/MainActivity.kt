package descant

import android.Manifest
import android.app.Application
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import android.print.PrintManager
import android.provider.OpenableColumns
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.FileProvider
import kotlinx.coroutines.*
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream

class DescantApp : Application() {
    /** Lives as long as the app, so that turning the phone or switching apps loses nothing. */
    val scope = MainScope()
    lateinit var handset: Handset
    val desk by lazy { Desk(Native, handset, scope) }
    override fun onCreate() {
        super.onCreate()
        Native.attach(this)
        handset = Handset(this)
    }
}

class Handset(private val app: Application) : Platform {
    var activity: MainActivity? = null
    override val phone = true
    override val songs: String = File(app.filesDir, "songs").path
    private val kept = app.getSharedPreferences("descant", Context.MODE_PRIVATE)
    override fun recall(name: String): String? =
        kept.getString(name, null) ?: if (name == "paper" && app.resources.configuration.locales[0].country !in setOf("US", "CA", "MX", "PH", "CL", "CO")) "a4" else null
    override fun keep(name: String, value: String) = kept.edit().putString(name, value).apply()

    /** The sounds are read from a real file, so they are unpacked the first time. */
    override val sounds: String? by lazy {
        val to = File(app.filesDir, "sounds-2.sf2")
        if (!to.exists()) runCatching {
            app.filesDir.listFiles { f -> f.name.startsWith("sounds") }?.forEach { it.delete() }
            val half = File(app.filesDir, "sounds.part")
            app.assets.open("sounds.sf2").use { a -> half.outputStream().use { a.copyTo(it, 1 shl 20) } }
            half.renameTo(to)
        }
        to.path.takeIf { to.exists() }
    }
    override val device: String get() = android.provider.Settings.Global.getString(app.contentResolver, "device_name")?.ifBlank { null } ?: android.os.Build.MODEL
    /** Without this, Android keeps to itself what is sent to everyone on the network. */
    private val hearing by lazy { app.getSystemService(android.net.wifi.WifiManager::class.java).createMulticastLock("descant").apply { setReferenceCounted(false) } }
    override fun findable(on: Boolean) { if (on) hearing.acquire() else hearing.release() }
    var picked: CompletableDeferred<Uri?>? = null
    var allowed: CompletableDeferred<Boolean>? = null

    override suspend fun pickSong(): String? {
        val a = activity ?: return null
        val wait = CompletableDeferred<Uri?>().also { picked = it }
        a.open.launch(arrayOf("*/*"))
        return wait.await()?.let { copy(it) }
    }
    /** Songs from other apps come as streams; the name says what kind of file it is. */
    suspend fun copy(uri: Uri): String? = withContext(Dispatchers.IO) {
        runCatching {
            val name = app.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null } ?: "song.musicxml"
            val to = File(File(app.cacheDir, "opened").apply { mkdirs() }, name.replace('/', ' '))
            app.contentResolver.openInputStream(uri)!!.use { a -> to.outputStream().use { a.copyTo(it) } }
            to.path
        }.getOrNull()
    }
    override suspend fun pickTarget(name: String): String {
        val dir = File(app.cacheDir, "shared").apply { deleteRecursively(); mkdirs() }
        return File(dir, name).path
    }
    override suspend fun pickFolder(): String? = null
    override fun reveal(path: String) {
        val kind = when (path.substringAfterLast('.')) {
            "pdf" -> "application/pdf"; "wav" -> "audio/wav"; "mid" -> "audio/midi"; "musicxml" -> "application/vnd.recordare.musicxml+xml"; else -> "application/x-descant"
        }
        val uri = FileProvider.getUriForFile(app, "app.descant.files", File(path))
        val send = Intent(Intent.ACTION_SEND).setType(kind).putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        activity?.startActivity(Intent.createChooser(send, null))
    }
    override fun print(path: String) {
        val a = activity ?: return
        a.getSystemService(PrintManager::class.java).print("Descant", object : PrintDocumentAdapter() {
            override fun onLayout(old: PrintAttributes?, new: PrintAttributes, stop: CancellationSignal?, done: LayoutResultCallback, extras: Bundle?) =
                done.onLayoutFinished(PrintDocumentInfo.Builder("score.pdf").setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT).build(), new != old)
            override fun onWrite(pages: Array<out PageRange>, to: ParcelFileDescriptor, stop: CancellationSignal?, done: WriteResultCallback) {
                runCatching { FileInputStream(path).use { i -> FileOutputStream(to.fileDescriptor).use { i.copyTo(it) } } }
                    .onSuccess { done.onWriteFinished(arrayOf(PageRange.ALL_PAGES)) }.onFailure { done.onWriteFailed(it.message) }
            }
        }, null)
    }
    override suspend fun microphone(): Boolean {
        val a = activity ?: return false
        if (a.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) return true
        val wait = CompletableDeferred<Boolean>().also { allowed = it }
        a.ask.launch(Manifest.permission.RECORD_AUDIO)
        return wait.await()
    }
}

class MainActivity : ComponentActivity() {
    private val app get() = application as DescantApp
    val open = registerForActivityResult(ActivityResultContracts.OpenDocument()) { app.handset.picked?.complete(it) }
    val ask = registerForActivityResult(ActivityResultContracts.RequestPermission()) { app.handset.allowed?.complete(it) }

    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        enableEdgeToEdge()
        app.handset.activity = this
        val desk = app.desk
        setContent {
            BackHandler(desk.open) { if (desk.tab == Desk.Tab.Page) desk.show(Desk.Tab.Sketch) else desk.close() }
            App(desk)
        }
        if (saved == null) take(intent)
    }
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        take(intent)
    }
    private fun take(intent: Intent?) {
        val uri = intent?.takeIf { it.action == Intent.ACTION_VIEW }?.data ?: return
        app.scope.launch { app.handset.copy(uri)?.let { app.desk.openFile(it) } }
    }
    override fun onStop() {
        super.onStop()
        if (app.desk.open) {
            if (app.desk.playing) app.desk.run("stop", quiet = true)
            app.scope.launch { app.desk.saveNow() }
        }
    }
    override fun onDestroy() {
        if (app.handset.activity === this) app.handset.activity = null
        super.onDestroy()
    }
}
