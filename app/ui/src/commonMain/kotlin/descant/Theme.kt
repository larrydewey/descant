package descant

import androidx.compose.foundation.*
import androidx.compose.foundation.interaction.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.focus.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.input.key.*
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.*
import androidx.compose.ui.text.input.*
import androidx.compose.ui.unit.*
import descant.res.*
import org.jetbrains.compose.resources.Font

object Ink {
    val ground = Color(0xFFE4EAED)
    val panel = Color(0xFFD5DEE3)
    val ink = Color(0xFF14202B)
    val soft = Color(0xFF43525F)
    val line = Color(0xFF93A1AC)
    val blue = Color(0xFF1D5FD1)
    val orange = Color(0xFFFF8A4C)
    val hot = Color(0xFFD9480F)
    val onDark = Color(0xFFD3DDE3)
    val danger = Color(0xFFB3261E)
    /** Each take keeps its colour: the notes, and the light behind them. */
    val takes = listOf(
        Color(0xFF1D5FD1) to Color(0xFFEDF3FD), Color(0xFFA83E08) to Color(0xFFFDF1E9),
        Color(0xFF0A5F55) to Color(0xFFE8F5F2), Color(0xFF5B3FA6) to Color(0xFFF2EEFB),
        Color(0xFF8A2455) to Color(0xFFFBEDF3), Color(0xFF5D5200) to Color(0xFFF7F4DF),
    )
    fun take(n: Int) = takes[n % takes.size]
}

class Fonts(val sans: FontFamily, val serif: FontFamily)
val LocalFonts = staticCompositionLocalOf<Fonts> { error("no fonts") }

@Composable fun DescantTheme(content: @Composable () -> Unit) {
    val sans = FontFamily(
        Font(Res.font.instrument_regular, FontWeight.Normal), Font(Res.font.instrument_medium, FontWeight.Medium),
        Font(Res.font.instrument_semibold, FontWeight.SemiBold), Font(Res.font.instrument_bold, FontWeight.Bold),
    )
    val serif = FontFamily(
        Font(Res.font.serif_regular, FontWeight.Normal), Font(Res.font.serif_italic, FontWeight.Normal, FontStyle.Italic),
        Font(Res.font.serif_semibold, FontWeight.SemiBold),
    )
    val base = TextStyle(fontFamily = sans, color = Ink.ink, fontSize = 15.sp, lineHeight = 21.sp)
    MaterialTheme(
        colorScheme = lightColorScheme(
            primary = Ink.ink, onPrimary = Color.White, surface = Color.White, onSurface = Ink.ink, background = Ink.ground,
            surfaceContainer = Color.White, secondaryContainer = Ink.panel, outline = Ink.line, onSurfaceVariant = Ink.soft,
        ),
        typography = Typography().run { copy(bodyLarge = base, bodyMedium = base, labelLarge = base.copy(fontWeight = FontWeight.SemiBold)) },
    ) {
        CompositionLocalProvider(LocalFonts provides Fonts(sans, serif), LocalTextStyle provides base, content = content)
    }
}

@Composable fun Say(
    s: String, modifier: Modifier = Modifier, size: Int = 15, color: Color = Color.Unspecified,
    weight: FontWeight = FontWeight.Normal, lines: Int = Int.MAX_VALUE,
) = Text(
    s, modifier, color = color, fontSize = size.sp, fontWeight = weight, maxLines = lines, overflow = TextOverflow.Ellipsis,
    lineHeight = (size * if (size > 24) 1.12 else 1.42).sp, letterSpacing = if (size > 24) (-0.025).em else TextUnit.Unspecified,
)
@Composable fun Heading(s: String, modifier: Modifier = Modifier, size: Int = 34, color: Color = Color.Unspecified) =
    Say(s, modifier.semantics { heading() }, size, color, FontWeight.SemiBold)

private typealias TextOverflow = androidx.compose.ui.text.style.TextOverflow

/** A ring that shows only when moving by keyboard. */
@Composable fun Modifier.ring(source: InteractionSource, shape: Shape, color: Color = Ink.blue): Modifier {
    val on by source.collectIsFocusedAsState()
    return if (on) border(3.dp, color, shape) else this
}

@Composable fun Pill(
    text: String, onClick: () -> Unit, modifier: Modifier = Modifier, filled: Boolean = false, on: Boolean? = null,
    dark: Boolean = false, enabled: Boolean = true, height: Dp = 40.dp,
) {
    val shape = RoundedCornerShape(50)
    val source = remember { MutableInteractionSource() }
    val hover by source.collectIsHoveredAsState()
    val fore = if (dark) Color.White else Ink.ink
    val solid = filled || on == true
    val back = when {
        solid && hover -> if (dark) Ink.onDark else Color(0xFF2B3B49)
        solid -> fore
        hover -> fore.copy(alpha = 0.1f)
        else -> Color.Transparent
    }
    Box(
        modifier.heightIn(min = height).alpha(if (enabled) 1f else 0.4f).ring(source, shape, if (dark) Ink.orange else Ink.blue)
            .clip(shape).background(back)
            .then(if (solid) Modifier else Modifier.border(1.5.dp, if (dark) Color(0xFF8FA1AE) else Ink.ink, shape))
            .then(
                if (on != null) Modifier.selectable(source, on, enabled, onClick)
                else Modifier.clickable(source, null, enabled, role = Role.Button, onClick = onClick)
            )
            .padding(horizontal = 18.dp),
        Alignment.Center,
    ) { Say(text, color = if (solid) (if (dark) Ink.ink else Color.White) else fore, weight = FontWeight.SemiBold, lines = 1) }
}
private fun Modifier.selectable(source: MutableInteractionSource, on: Boolean, enabled: Boolean, click: () -> Unit) =
    clickable(source, null, enabled, role = Role.Button, onClick = click).semantics { this.selected = on; stateDescription = if (on) "on" else "off" }

/** The size of a sign button: smaller where there is less room. */
val LocalKey = compositionLocalOf { 42.dp }

/** A square button holding a drawing. Its name shows when the pointer rests on it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable fun Key(
    name: String, onClick: () -> Unit, modifier: Modifier = Modifier, on: Boolean = false, enabled: Boolean = true,
    shortcut: String? = null, width: Dp = LocalKey.current, height: Dp = LocalKey.current, ground: Color = Color.White, stretch: Boolean = false, content: @Composable BoxScope.(Color) -> Unit,
) {
    val shape = RoundedCornerShape(9.dp)
    val source = remember { MutableInteractionSource() }
    val hover by source.collectIsHoveredAsState()
    Box(modifier) { TooltipBox(
        TooltipDefaults.rememberTooltipPositionProvider(TooltipAnchorPosition.Above),
        tooltip = { PlainTooltip(containerColor = Ink.ink) { Say(name + (shortcut?.let { "   $it" } ?: ""), size = 13, color = Color.White) } },
        state = rememberTooltipState(),
        focusable = false, enableUserInput = true,
    ) {
        Box(
            Modifier.then(if (stretch) Modifier.fillMaxWidth().height(height) else Modifier.size(width, height)).alpha(if (enabled) 1f else 0.35f).ring(source, shape).clip(shape)
                .background(if (on) Ink.ink else if (hover) Ink.panel else ground)
                .clickable(source, null, enabled, role = Role.Button, onClick = onClick)
                .semantics { contentDescription = name; selected = on },
            Alignment.Center,
        ) { content(if (on) Color.White else Ink.ink) }
    } }
}

/** Counts the text boxes being typed in, so that letters go there and not into the music. */
class Typing {
    var boxes by mutableStateOf(0)
    /** Where keys go when they are meant for the music. */
    val music = FocusRequester()
}
val LocalTyping = staticCompositionLocalOf { Typing() }

@Composable fun Field(
    value: TextFieldValue, onChange: (TextFieldValue) -> Unit, modifier: Modifier = Modifier, hint: String = "", label: String = hint,
    size: Int = 16, width: Dp = Dp.Unspecified, onKey: (KeyEvent) -> Boolean = { false }, onDone: () -> Unit = {}, numbers: Boolean = false,
    focus: FocusRequester? = null, onFocus: (Boolean) -> Unit = {},
) {
    val typing = LocalTyping.current
    var here by remember { mutableStateOf(false) }
    DisposableEffect(Unit) { onDispose { if (here) typing.boxes-- } }
    val manager = LocalFocusManager.current
    val shape = RoundedCornerShape(9.dp)
    BasicTextField(
        value, onChange,
        modifier.then(if (width != Dp.Unspecified) Modifier.width(width) else Modifier)
            .then(if (focus != null) Modifier.focusRequester(focus) else Modifier)
            .onFocusChanged {
                if (it.isFocused != here) { here = it.isFocused; typing.boxes += if (here) 1 else -1; onFocus(here) }
            }
            .onPreviewKeyEvent { e ->
                if (e.type == KeyEventType.KeyDown && e.key == Key.Escape) { manager.clearFocus(); true } else onKey(e)
            }
            .semantics { contentDescription = label },
        singleLine = true,
        textStyle = LocalTextStyle.current.copy(fontSize = size.sp, fontWeight = FontWeight.Medium),
        cursorBrush = SolidColor(Ink.blue),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done, keyboardType = if (numbers) KeyboardType.Number else KeyboardType.Text, autoCorrectEnabled = false),
        keyboardActions = KeyboardActions(onAny = { onDone() }),
        decorationBox = { inner ->
            Box(
                Modifier.heightIn(min = 42.dp).background(Color.White, shape).border(if (here) 2.5.dp else 1.5.dp, if (here) Ink.blue else Ink.ink, shape).padding(horizontal = 12.dp),
                Alignment.CenterStart,
            ) {
                if (value.text.isEmpty()) Say(hint, size = size, color = Color(0xFF566673), lines = 1)
                inner()
            }
        },
    )
}
@Composable fun Field(
    value: String, onChange: (String) -> Unit, modifier: Modifier = Modifier, hint: String = "", label: String = hint, size: Int = 16,
    width: Dp = Dp.Unspecified, onKey: (KeyEvent) -> Boolean = { false }, onDone: () -> Unit = {}, numbers: Boolean = false,
    focus: FocusRequester? = null, onFocus: (Boolean) -> Unit = {},
) {
    var v by remember { mutableStateOf(TextFieldValue(value, TextRange(value.length))) }
    if (v.text != value) v = TextFieldValue(value, TextRange(value.length))
    Field(v, { v = it; if (it.text != value) onChange(it.text) }, modifier, hint, label, size, width, onKey, onDone, numbers, focus, onFocus)
}

/** A choice from a list, shown as a pill with the current value. */
@Composable fun <T> Choice(
    value: T, options: List<Pair<T, String>>, onPick: (T) -> Unit, label: String, modifier: Modifier = Modifier, dark: Boolean = false,
) {
    var open by remember { mutableStateOf(false) }
    Box(modifier) {
        Pill((options.firstOrNull { it.first == value }?.second ?: "Choose") + "  ▾", { open = true }, Modifier.semantics { contentDescription = "$label: ${options.firstOrNull { it.first == value }?.second}" }, dark = dark)
        DropdownMenu(open, { open = false }, containerColor = Color.White) {
            for ((v, name) in options) {
                DropdownMenuItem(
                    { Say(name, weight = if (v == value) FontWeight.Bold else FontWeight.Normal) },
                    onClick = { open = false; onPick(v) },
                )
            }
        }
    }
}
