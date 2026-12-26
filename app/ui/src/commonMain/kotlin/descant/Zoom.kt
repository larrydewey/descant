package descant

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.*
import kotlin.math.abs
import kotlin.math.pow
import kotlinx.coroutines.launch

/** Ctrl or Command and the wheel makes things larger or smaller. */
fun Modifier.zoomWheel(by: (Float) -> Unit): Modifier = pointerInput(Unit) {
    awaitPointerEventScope {
        while (true) {
            val e = awaitPointerEvent(PointerEventPass.Initial)
            if (e.type == PointerEventType.Scroll && (e.keyboardModifiers.isCtrlPressed || e.keyboardModifiers.isMetaPressed)) {
                by(1.12f.pow(-e.changes[0].scrollDelta.y))
                e.changes.forEach { it.consume() }
            }
        }
    }
}
/** An ordinary mouse wheel moves along the ribbon, unless there are more staves than fit. */
@Composable fun Modifier.wheelAcross(across: ScrollState, down: ScrollState): Modifier {
    val scope = rememberCoroutineScope()
    return pointerInput(across, down) {
        awaitPointerEventScope {
            while (true) {
                val e = awaitPointerEvent(PointerEventPass.Initial)
                if (e.type != PointerEventType.Scroll || e.changes.any { it.isConsumed }) continue
                val d = e.changes[0].scrollDelta
                val sideways = abs(d.x) > abs(d.y) || e.keyboardModifiers.isShiftPressed || down.maxValue == 0
                val amount = if (abs(d.x) > abs(d.y)) d.x else d.y
                scope.launch { (if (sideways) across else down).scrollBy(amount * 64) }
                e.changes.forEach { it.consume() }
            }
        }
    }
}
