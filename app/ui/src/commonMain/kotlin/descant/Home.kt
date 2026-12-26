package descant

import androidx.compose.foundation.*
import androidx.compose.foundation.interaction.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.*
import androidx.compose.ui.window.Dialog
import kotlinx.coroutines.launch
import kotlinx.serialization.builtins.ListSerializer

class Template(val name: String, val about: String, val players: List<String>, val choir: Boolean = false)
val templates = listOf(
    Template("A tune", "One singer or player", listOf("Voice")),
    Template("A song", "Voice, words, chords and piano", listOf("Voice", "Piano")),
    Template("Piano", "Two staves for two hands", listOf("Piano")),
    Template("Hymn or choir", "Soprano, alto, tenor and bass", listOf("Choir")),
    Template("Guitar song", "Voice and guitar", listOf("Voice", "Guitar")),
    Template("String quartet", "Two violins, viola and cello", listOf("Violin I", "Violin II", "Viola", "Cello")),
    Template("Concert band", "Winds, brass and percussion", listOf("Piccolo", "Flute", "Flute", "Oboe", "Bassoon", "Clarinet in Bb", "Clarinet in Bb", "Clarinet in Bb", "Bass Clarinet", "Alto Saxophone", "Alto Saxophone", "Tenor Saxophone", "Baritone Saxophone", "Horn in F", "Horn in F", "Trumpet in Bb", "Trumpet in Bb", "Trumpet in Bb", "Trombone", "Trombone", "Bass Trombone", "Euphonium", "Tuba", "Timpani", "Glockenspiel")),
    Template("Orchestra", "Strings, winds, brass and timpani", listOf("Flute", "Flute", "Oboe", "Oboe", "Clarinet in Bb", "Clarinet in Bb", "Bassoon", "Bassoon", "Horn in F", "Horn in F", "Trumpet in Bb", "Trumpet in Bb", "Trombone", "Trombone", "Bass Trombone", "Tuba", "Timpani", "Harp", "Violin I", "Violin II", "Viola", "Cello", "Double Bass")),
)

@Composable fun Home(desk: Desk) {
    var songs by remember { mutableStateOf<List<Song>?>(null) }
    var gone by remember { mutableStateOf<Song?>(null) }
    val scope = rememberCoroutineScope()
    suspend fun look() { songs = desk.slow("Looking for songs", "songs")?.answer?.let { json.decodeFromJsonElement(ListSerializer(Song.serializer()), it) }.orEmpty() }
    LaunchedEffect(desk.open, desk.state.nearby == null) { if (!desk.open) look() }
    val small = desk.platform.phone
    // Lists are given plain values: a list that watches for changes by itself can miss one.
    val shown = songs
    LazyColumn(Modifier.fillMaxSize().background(Ink.ground), contentPadding = PaddingValues(if (small) 20.dp else 56.dp, if (small) 28.dp else 44.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        item {
            Column(Modifier.widthIn(max = 1080.dp).fillMaxWidth(), Arrangement.spacedBy(14.dp)) {
                Say("Descant", size = 20, weight = FontWeight.Bold)
                Heading("Got a tune in your head?", size = if (small) 34 else 46)
                Say("Start with whoever will play it. You can add, change and remove players later.", size = 17, color = Color(0xFF35444F))
                Spacer(Modifier.height(4.dp))
                Tiles(templates.map { t -> Triple(t.name, t.about) { scope.launch { desk.opened(desk.slow("Setting up", "new", "title" to "", "instruments" to t.players, "bars" to 8)) }; Unit } }, small)
                @OptIn(ExperimentalLayoutApi::class)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Pill("Choose players, key and meter", { desk.dialog = Desk.Dialog.New }, filled = true, height = 46.dp)
                    Pill("Open a file", { desk.pickFile() }, height = 46.dp)
                    Pill("Send or receive songs", { desk.near() }, height = 46.dp)
                }
                Spacer(Modifier.height(22.dp))
                Heading("Your songs", size = 26)
                if (shown?.isEmpty() == true) {
                    Say("Nothing here yet. Songs save themselves as you write. To see what a finished score looks like, open an example:", color = Ink.soft, size = 16)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        for ((id, n) in listOf("song" to "A song", "hymn" to "A hymn", "orchestra" to "An orchestra")) Pill(n, { scope.launch { desk.opened(desk.slow("Opening", "sample", "name" to id)) } })
                    }
                }
            }
        }
        items(shown.orEmpty(), key = { it.path }) { s ->
            val source = remember { MutableInteractionSource() }
            val hover by source.collectIsHoveredAsState()
            Row(
                Modifier.widthIn(max = 1080.dp).fillMaxWidth().padding(top = 8.dp).ring(source, RoundedCornerShape(12.dp)).clip(RoundedCornerShape(12.dp))
                    .background(if (hover) Color.White else Color(0xFFF2F5F7)).clickable(source, null, role = Role.Button) {
                        if (s.broken == null) desk.openFile(s.path) else desk.notice = "This song could not be opened: ${s.broken}. An earlier copy may be beside it, ending in .bak." to true
                    }.padding(start = 20.dp, end = 10.dp, top = 12.dp, bottom = 12.dp),
                Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Say(s.title.ifBlank { "Untitled" }, size = 18, weight = FontWeight.SemiBold, lines = 1)
                    val who = s.parts.let { if (it.size > 4) "${it.size} players" else it.joinToString(", ") }
                    Say(if (s.broken != null) "Damaged" else listOf(s.composer, who, "${s.bars} bars").filter { it.isNotBlank() }.joinToString("  ·  "), color = if (s.broken != null) Ink.danger else Ink.soft, lines = 1)
                }
                Key("Delete ${s.title.ifBlank { "Untitled" }}", { gone = s }, ground = Color.Transparent) { Cross(it) }
            }
        }
    }
    gone?.let { s ->
        Ask("Delete “${s.title.ifBlank { "Untitled" }}”?", "It moves to the Deleted folder beside your songs, so you can still get it back.", "Delete", { gone = null }) {
            gone = null
            scope.launch { desk.slow("Deleting", "delete_song", "path" to s.path); look() }
        }
    }
}
@Composable fun Cross(c: Color) = Canvas(Modifier.size(14.dp)) {
    val w = 2 * density
    drawLine(c, androidx.compose.ui.geometry.Offset.Zero, androidx.compose.ui.geometry.Offset(size.width, size.height), w, StrokeCap.Round)
    drawLine(c, androidx.compose.ui.geometry.Offset(size.width, 0f), androidx.compose.ui.geometry.Offset(0f, size.height), w, StrokeCap.Round)
}
@Composable private fun Tiles(tiles: List<Triple<String, String, () -> Unit>>, small: Boolean) = BoxWithConstraints {
    val n = if (small) 2 else if (maxWidth > 900.dp) 4 else 3
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for (row in tiles.chunked(n)) Row(Modifier.height(IntrinsicSize.Max), Arrangement.spacedBy(10.dp)) {
            for ((name, about, go) in row) {
                val source = remember { MutableInteractionSource() }
                val hover by source.collectIsHoveredAsState()
                Column(
                    Modifier.weight(1f).fillMaxHeight().ring(source, RoundedCornerShape(14.dp)).clip(RoundedCornerShape(14.dp)).background(if (hover) Color(0xFF2B3B49) else Ink.ink)
                        .clickable(source, null, role = Role.Button, onClick = go).padding(18.dp, 16.dp), Arrangement.spacedBy(4.dp),
                ) {
                    Say(name, size = 18, color = Color.White, weight = FontWeight.SemiBold)
                    Say(about, size = 14, color = Ink.onDark)
                }
            }
            repeat(n - row.size) { Spacer(Modifier.weight(1f)) }
        }
    }
}
