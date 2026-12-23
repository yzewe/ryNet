package dev.yzewe.rynet.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R

private const val COLUMNS = 6

@Composable
internal fun LookCard(name: String, icon: Int, icons: Int, onName: (String) -> Unit, onIcon: (Int) -> Unit, container: Color = MaterialTheme.colorScheme.inner, hint: String? = null, glyph: @Composable (Int, Color, Dp) -> Unit) {
    val c = MaterialTheme.colorScheme
    val picked = icon.mod(icons)
    var open by rememberSaveable { mutableStateOf(false) }
    val label = stringResource(R.string.rules_icon)
    Column {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Cell(Modifier.size(56.dp).semantics { contentDescription = label }, if (open) c.primary else c.secondaryContainer, { open = !open }) { glyph(picked, if (open) c.onPrimary else c.onSecondaryContainer, 24.dp) }
            Spacer(Modifier.width(8.dp))
            TextField(
                name,
                onName,
                singleLine = true,
                label = if (hint == null) ({ Text(stringResource(R.string.rules_name)) }) else null,
                placeholder = hint?.let { { Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis) } },
                shape = MaterialTheme.shapes.large,
                colors = fieldColors(container),
                modifier = Modifier.weight(1f).remoteField(MaterialTheme.shapes.large)
            )
        }
        Reveal(open) {
            Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                (0 until icons).chunked(COLUMNS).forEach { row ->
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        row.forEach { i ->
                            val on = i == picked
                            Cell(Modifier.weight(1f).aspectRatio(1f), if (on) c.primary else container, { onIcon(i) }) { glyph(i, if (on) c.onPrimary else c.onSurfaceVariant, 24.dp) }
                        }
                        repeat(COLUMNS - row.size) { Spacer(Modifier.weight(1f)) }
                    }
                }
            }
        }
    }
}

@Composable
private fun Cell(modifier: Modifier, color: Color, onClick: () -> Unit, content: @Composable () -> Unit) {
    val view = LocalView.current
    val src = remember { MutableInteractionSource() }
    val shape = MaterialTheme.shapes.large
    val bg by animateColorAsState(color, Springs.effects(), label = "iconBg")
    Box(
        modifier.clip(shape).background(bg).remoteFocus(src, shape, inward = true).clickable(src, ripple()) {
            view.haptic(Haptic.Segment)
            onClick()
        },
        contentAlignment = Alignment.Center
    ) { content() }
}
