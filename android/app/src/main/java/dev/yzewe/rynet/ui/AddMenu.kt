@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FloatingActionButtonMenu
import androidx.compose.material3.FloatingActionButtonMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.ToggleFloatingActionButton
import androidx.compose.material3.ToggleFloatingActionButtonDefaults.animateIcon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R

@Composable
internal fun AddMenu(open: Boolean, onOpen: (Boolean) -> Unit, items: List<Triple<ImageVector, String, () -> Unit>>) {
    val c = MaterialTheme.colorScheme
    val view = LocalView.current
    val bounds = remember { mutableStateMapOf<Int, Rect>() }
    var hovered by remember { mutableStateOf<Int?>(null) }
    var origin by remember { mutableStateOf(Offset.Zero) }
    val actions by rememberUpdatedState(items)
    val setOpen by rememberUpdatedState(onOpen)
    fun pick(i: Int) {
        setOpen(false)
        actions[i].third()
    }
    FloatingActionButtonMenu(
        expanded = open,
        button = {
            val corner by androidx.compose.animation.core.animateDpAsState(if (open) 28.dp else 16.dp, MaterialTheme.motionScheme.fastSpatialSpec(), label = "fabCorner")
            ToggleFloatingActionButton(
                checked = open,
                onCheckedChange = onOpen,
                containerSize = { 56.dp },
                containerCornerRadius = { 16.dp + 12.dp * it },
                modifier = Modifier
                    .raised(RoundedCornerShape(corner))
                    .onGloballyPositioned { origin = it.positionInRoot() }
                    .pointerInput(Unit) {
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false)
                            val long = awaitLongPressOrCancellation(down.id) ?: return@awaitEachGesture
                            long.consume()
                            view.haptic(Haptic.LongPress)
                            setOpen(true)
                            follow(down.id) { to ->
                                val at = bounds.entries.firstOrNull { it.value.contains(origin + to) }?.key
                                if (at != hovered) {
                                    hovered = at
                                    if (at != null) view.haptic(Haptic.Segment)
                                }
                            }
                            val at = hovered
                            hovered = null
                            if (at != null) {
                                view.haptic(Haptic.Confirm)
                                pick(at)
                            }
                        }
                    }
            ) {
                val icon by remember { derivedStateOf { if (checkedProgress > 0.5f) Glyph.Close else Glyph.Add } }
                Icon(rememberVectorPainter(icon), contentDescription = stringResource(R.string.rules_add), modifier = Modifier.animateIcon({ checkedProgress }))
            }
        }
    ) {
        items.forEachIndexed { i, (glyph, label) ->
            val grow by animateFloatAsState(if (hovered == i) 1.08f else 1f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "fab item")
            FloatingActionButtonMenuItem(
                onClick = { pick(i) },
                icon = { Icon(glyph, contentDescription = null) },
                text = { Text(label) },
                containerColor = c.primaryContainer,
                contentColor = c.onPrimaryContainer,
                modifier = Modifier.onGloballyPositioned { bounds[i] = it.boundsInRoot() }.graphicsLayer {
                    transformOrigin = TransformOrigin(1f, 0.5f)
                    scaleX = grow
                    scaleY = grow
                }
            )
        }
    }
}
