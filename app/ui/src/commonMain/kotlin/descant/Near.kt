package descant

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.*
import kotlinx.serialization.builtins.ListSerializer

/** Sending songs straight to another computer or phone. Being found ends when this closes. */
@Composable fun Near(desk: Desk) = Sheet("Send songs to another device", { desk.farAgain() }, 600.dp) {
    val n = desk.state.nearby ?: return@Sheet
    val link = n.link
    n.error?.let { Say(it, color = Ink.danger, size = 16) }
    when {
        link == null -> Find(desk, n)
        !link.ready -> Compare(desk, link)
        else -> Give(desk, link)
    }
}
@Composable private fun Find(desk: Desk, n: Nearby) {
    Say("Open this same screen on the other device. Both need to be on the same network, such as your Wi-Fi at home.", size = 16)
    if (n.calling) Say("Connecting…", weight = FontWeight.SemiBold, size = 17)
    else {
        if (n.seen.isEmpty()) Say("Looking for devices…", color = Ink.soft, size = 16)
        for (d in n.seen) Line(d.name, d.address.substringBefore(':'), "Connect") { desk.run("near_call", "address" to d.address) }
        var to by remember { mutableStateOf("") }
        val go = { if (to.isNotBlank()) desk.run("near_call", "address" to to.trim()); Unit }
        Say("Not in the list? Type the address the other device shows:", color = Ink.soft)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Field(to, { to = it }, Modifier.weight(1f), "192.168.1.20", "Address of the other device", onDone = go)
            Pill("Connect", go, enabled = to.isNotBlank())
        }
    }
    Say(n.address?.let { "This device is “${n.name}”, at $it" } ?: "This device is not on a network.", color = Ink.soft)
}
@Composable private fun Compare(desk: Desk, link: Link) {
    Say("Does ${link.name} show this number too?", size = 17)
    Heading(link.number, Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(Color.White).padding(24.dp, 18.dp), 44)
    Say("If the numbers differ, somebody else may be listening in. Stop, and try again.", color = Ink.soft)
    if (link.agreed) Say("Waiting for ${link.name} to say the same…", weight = FontWeight.SemiBold)
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Pill("Stop", { desk.run("near_leave") })
        if (!link.agreed) Pill("Yes, the same", { desk.run("near_agree") }, filled = true)
    }
}
@Composable private fun ColumnScope.Give(desk: Desk, link: Link) {
    var songs by remember { mutableStateOf<List<Song>>(emptyList()) }
    val chosen = remember { mutableStateListOf<String>().apply { if (desk.open) desk.state.path?.let(::add) } }
    LaunchedEffect(link.got.size) {
        val s = desk.slow("Looking for songs", "songs")?.answer
        if (s != null) songs = json.decodeFromJsonElement(ListSerializer(Song.serializer()), s).filter { it.broken == null }
    }
    Say("Connected to ${link.name}. Choose what to send; songs already there are kept.", size = 16)
    val list = songs
    val picked = chosen.toList()
    LazyColumn(Modifier.heightIn(max = 300.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        items(list, key = { it.path }) { s ->
            val on = s.path in picked
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(9.dp)).background(if (on) Color.White else Color.Transparent)
                    .clickable(role = Role.Checkbox) { if (on) chosen.remove(s.path) else chosen.add(s.path) }.semantics { selected = on }.padding(12.dp, 9.dp),
                Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
            ) {
                Box(Modifier.size(20.dp).border(2.dp, Ink.ink, RoundedCornerShape(5.dp)).padding(5.dp).background(if (on) Ink.ink else Color.Transparent, RoundedCornerShape(2.dp)))
                Say(s.title.ifBlank { "Untitled" }, Modifier.weight(1f), 16, weight = FontWeight.Medium, lines = 1)
                Say("${s.bars} bars", color = Ink.soft, size = 14)
            }
        }
    }
    if (link.asked > 0) Say(if (link.sent + link.trouble.size < link.asked) "Sending: ${link.sent} of ${link.asked} there" else "Sent ${link.sent} ${if (link.sent == 1) "song" else "songs"}", weight = FontWeight.SemiBold)
    if (link.got.isNotEmpty()) Say("Arrived here: ${link.got.joinToString(", ")}", weight = FontWeight.SemiBold)
    if (link.same > 0) Say("${link.same} that came ${if (link.same == 1) "was" else "were"} here already.", color = Ink.soft)
    for (t in link.trouble) Say("Not taken by ${link.name}: $t", color = Ink.danger)
    Row(Modifier.align(Alignment.End), Arrangement.spacedBy(8.dp)) {
        val all = list.isNotEmpty() && picked.size == list.size
        Pill(if (all) "Choose none" else "Choose all", { chosen.clear(); if (!all) chosen.addAll(list.map { it.path }) })
        Pill(if (picked.isEmpty()) "Send" else "Send ${picked.size}", { if (desk.run("near_send", "paths" to picked) != null) chosen.clear() }, filled = true, enabled = picked.isNotEmpty())
    }
}

/** The drum set, a button for each instrument. */
@OptIn(ExperimentalLayoutApi::class)
@Composable fun Pads(desk: Desk, modifier: Modifier) {
    var together by remember { mutableStateOf(false) }
    val on = desk.state.note?.drums.orEmpty()
    FlowRow(modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(5.dp), Arrangement.spacedBy(5.dp)) {
        Pill("At the same time", { together = !together }, on = together)
        for ((k, name) in pads) Pill(name, { desk.run("drum", "key" to k, "chord" to together) }, on = if (k in on) true else null)
    }
}
