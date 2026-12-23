package dev.yzewe.rynet.ui

import android.content.res.Resources
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Profile

internal const val CHAIN_ITEM = "\u0000chain"

internal fun chainItem(res: Resources, d: HomeData) = SlideItem(CHAIN_ITEM, res.getString(R.string.servers_chain), d.via?.name?.let { res.getString(R.string.servers_via, it) }, icon = Glyph.Link, checked = d.chainOn)

private val FLAG_W = 56.dp * 4 / 3
private val FLAG_MID = 8.dp + FLAG_W / 2
private val VIA_INSET = 10.dp

@Composable
internal fun ViaChip(p: Profile?, running: Boolean, menu: SlideMenuState, quick: () -> List<SlideItem>, onPick: (SlideItem) -> Unit, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    Column {
        Surface(
            shape = MaterialTheme.shapes.extraLarge,
            color = c.card,
            modifier = Modifier.padding(start = FLAG_MID - 14.dp - VIA_INSET)
        ) {
            Row(
                Modifier.holdToSlide(menu, items = quick, onPick = onPick, onTap = onClick, corner = 20.dp, ring = false).height(40.dp).padding(start = VIA_INSET, end = 16.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                if (p != null) {
                    FlagIcon(p.flag, Modifier.size(width = 28.dp, height = 21.dp), MaterialTheme.shapes.extraSmall)
                    Spacer(Modifier.width(10.dp))
                    Text(stringResource(R.string.servers_via_prefix), style = MaterialTheme.typography.labelLarge, color = c.onSurfaceVariant)
                    Text(p.name, style = MaterialTheme.typography.labelLarge, color = c.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
                } else {
                    Icon(Glyph.Link, contentDescription = null, tint = c.primary, modifier = Modifier.size(width = 28.dp, height = 18.dp))
                    Spacer(Modifier.width(10.dp))
                    Text(stringResource(R.string.servers_choose_first), style = MaterialTheme.typography.labelLarge, color = c.primary)
                }
            }
        }
        ChainWave(running, c.primary, Modifier.padding(start = FLAG_MID - 12.dp).width(24.dp).height(20.dp))
    }
}

@Composable
private fun ChainWave(running: Boolean, color: Color, modifier: Modifier) {
    val moving = if (running) {
        val t = rememberInfiniteTransition(label = "chain")
        t.animateFloat(0f, 1f, infiniteRepeatable(tween(900, easing = LinearEasing)), label = "phase")
    } else {
        null
    }
    val alpha by animateFloatAsState(if (running) 1f else 0.55f, label = "alpha")
    Canvas(modifier) {
        val phase = moving?.value ?: 0f
        val amp = 3.dp.toPx()
        val len = 10.dp.toPx()
        val x0 = size.width / 2
        val path = Path()
        var y = 0f
        while (y <= size.height) {
            val x = x0 + amp * kotlin.math.sin(((y / len) - phase) * 2 * Math.PI).toFloat()
            if (y == 0f) path.moveTo(x, y) else path.lineTo(x, y)
            y += 1f
        }
        drawPath(path, color.copy(alpha = alpha), style = Stroke(width = 2.5.dp.toPx(), cap = StrokeCap.Round))
    }
}

@Composable
internal fun AlertBar(text: String, onClose: (() -> Unit)?, action: String? = null, onAction: () -> Unit = {}) {
    val c = MaterialTheme.colorScheme
    Surface(shape = MaterialTheme.shapes.large, color = c.card, modifier = Modifier.fillMaxWidth().padding(top = 8.dp)) {
        Row(Modifier.padding(start = 20.dp, end = 4.dp, top = 4.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(Glyph.Timer, contentDescription = null, tint = c.onSurfaceVariant, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(12.dp))
            Text(text, style = MaterialTheme.typography.bodyMedium, color = c.onSurface, modifier = Modifier.weight(1f))
            if (action != null) androidx.compose.material3.TextButton(onClick = onAction) { Text(action) }
            if (onClose != null) IconButton(onClick = onClose) { Icon(Glyph.Close, contentDescription = stringResource(R.string.servers_hide), tint = c.onSurfaceVariant, modifier = Modifier.size(20.dp)) }
        }
    }
}
