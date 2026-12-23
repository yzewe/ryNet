@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.material3.LocalContentColor
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Pings
import dev.yzewe.rynet.data.Profile
import dev.yzewe.rynet.data.ServerInfo
import dev.yzewe.rynet.data.Sub

@Composable
internal fun ServerTile(
    p: Profile,
    ping: Int?,
    error: String?,
    selected: Boolean,
    wide: Boolean,
    info: ServerInfo,
    modifier: Modifier,
    waiting: Boolean = false,
    onLongClick: () -> Unit = {},
    onClick: () -> Unit
) {
    val view = LocalView.current
    val src = remember { MutableInteractionSource() }
    val bg by animateColorAsState(if (selected) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.card, Springs.effects(), label = "tile")
    val content = if (selected) MaterialTheme.colorScheme.onSecondaryContainer else MaterialTheme.colorScheme.onSurface
    val shape = if (wide) MaterialTheme.shapes.largeIncreased else MaterialTheme.shapes.large
    val height = if (wide) 60.dp else 52.dp
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = height)
            .alpha(if (p.supported) 1f else 0.45f)
            .pressSquish(src, 0.96f)
            .remoteFocus(src, shape)
            .clip(shape)
            .background(bg)
            .combinedClickable(
                interactionSource = src,
                indication = PressGlow,
                onClick = {
                    view.haptic(Haptic.Tap)
                    if (p.supported) onClick() else onLongClick()
                },
                onLongClick = {
                    view.haptic(Haptic.LongPress)
                    onLongClick()
                }
            ),
        verticalAlignment = Alignment.CenterVertically
    ) {
        FlagIcon(p.flag, Modifier.padding(8.dp).size(width = if (wide) 58.67.dp else 48.dp, height = if (wide) 44.dp else 36.dp), if (wide) MaterialTheme.shapes.medium else MaterialTheme.shapes.small)
        Spacer(Modifier.width(if (wide) 6.dp else 2.dp))
        Column(Modifier.weight(1f).padding(end = if (wide) 16.dp else 10.dp, top = 8.dp, bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Text(p.name, color = content, style = if (wide) MaterialTheme.typography.titleMediumEmphasized else MaterialTheme.typography.titleSmallEmphasized, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val dim = if (selected) content.copy(alpha = 0.72f) else MaterialTheme.colorScheme.onSurfaceVariant
            val small = if (wide) MaterialTheme.typography.labelLarge else MaterialTheme.typography.labelMedium
            val broken = ping == Pings.FAILED && error != null
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1f)) {
                    when {
                        broken -> Sub(error.orEmpty().substringBefore(':').substringBefore(" — "), if (selected) content else MaterialTheme.colorScheme.error, small)
                        !p.supported -> Sub(listOf(shortKind(p.kind), stringResource(R.string.servers_not_supported_lower)).filter { it.isNotEmpty() }.joinToString(" · "), dim, small)
                        info == ServerInfo.Description -> Sub(p.description ?: tileKind(p, wide), dim, small)
                        else -> Sub(tileKind(p, wide), dim, small)
                    }
                }
                if (p.supported && waiting) {
                    Spacer(Modifier.width(6.dp))
                    LoadingIndicator(Modifier.size(if (wide) 22.dp else 20.dp), color = if (selected) content else MaterialTheme.colorScheme.primary)
                } else if (p.supported && ping != null) {
                    Spacer(Modifier.width(6.dp))
                    PingText(ping, if (wide) MaterialTheme.typography.labelLargeEmphasized else MaterialTheme.typography.labelMediumEmphasized, behind = if (selected) MaterialTheme.colorScheme.secondaryContainer to content else null)
                }
            }
        }
    }
}

internal fun adaptiveColumns(widthDp: Int, fixed: Int? = null): Int {
    if (fixed != null) return if (widthDp < 360) 1 else fixed
    return when {
        widthDp < 360 -> 1
        widthDp >= 600 -> 3
        else -> 2
    }
}

@Composable
private fun tileKind(p: Profile, wide: Boolean): String = when {
    p.members.isNotEmpty() -> stringResource(R.string.servers_balancer_count, p.members.size)
    wide -> p.kind
    else -> shortKind(p.kind)
}

private fun contrast(a: Color, b: Color): Float {
    val x = a.luminance()
    val y = b.luminance()
    return (maxOf(x, y) + 0.05f) / (minOf(x, y) + 0.05f)
}

@Composable
internal fun Sub(text: String, color: Color, style: TextStyle) {
    Text(text, color = color, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
}

fun shortKind(kind: String): String {
    val parts = kind.split(" · ")
    return if (parts.first() in setOf("Hysteria 2", "Trojan", "Shadowsocks")) parts.first() else parts.last()
}

@Composable
fun PingText(ms: Int, style: TextStyle, on: Color? = null, short: Boolean = false, behind: Pair<Color, Color>? = null) {
    val tone = on ?: when {
        ms < 0 -> MaterialTheme.colorScheme.error
        ms < 300 -> MaterialTheme.colorScheme.primary
        ms < 800 -> MaterialTheme.colorScheme.warning
        else -> MaterialTheme.colorScheme.error
    }
    val color = if (behind != null && contrast(tone, behind.first) < 3f) behind.second else tone
    if (ms == Pings.FAILED) {
        val d = with(LocalDensity.current) { style.fontSize.toDp() }
        Icon(Glyph.Close, stringResource(R.string.servers_not_working), tint = color, modifier = Modifier.size(d + 4.dp))
        return
    }
    val text = when {
        short -> if (ms >= 0) "$ms" else "—"
        ms >= 0 -> stringResource(R.string.servers_ping_ms, ms)
        else -> stringResource(R.string.servers_no_response)
    }
    Text(text, style = style, color = color, maxLines = 1)
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun PingFab(progress: Float?, onClick: () -> Unit, modifier: Modifier = Modifier, hide: FabHide? = null) {
    val c = MaterialTheme.colorScheme
    val view = androidx.compose.ui.platform.LocalView.current
    val pinging = progress != null
    val away by animateFloatAsState(if (hide == null || hide.shown || pinging) 0f else 1f, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "fabAway")
    val round by animateFloatAsState(if (pinging) 1f else 0f, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "fabRound")
    val ring by animateFloatAsState(if (pinging) 1f else 0f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "pingRing")
    val shown by animateFloatAsState(progress ?: 0f, MaterialTheme.motionScheme.slowEffectsSpec(), label = "pingProgress")
    val side = 56.dp
    val shape = androidx.compose.foundation.shape.RoundedCornerShape(16.dp + (side / 2 - 16.dp) * round)
    Surface(
        onClick = {
            view.haptic(if (pinging) Haptic.ToggleOff else Haptic.ToggleOn)
            onClick()
        },
        modifier = modifier.graphicsLayer {
            translationY = away * (side + 32.dp).toPx()
            alpha = 1f - away
        }.size(side).raised(shape),
        shape = shape,
        color = c.tertiaryContainer,
        contentColor = c.onTertiaryContainer
    ) {
        Box(contentAlignment = Alignment.Center) {
            if (ring > 0.01f) {
                androidx.compose.material3.CircularWavyProgressIndicator(
                    progress = { shown },
                    modifier = Modifier.size(46.dp).graphicsLayer {
                        scaleX = ring
                        scaleY = ring
                        alpha = ring
                    },
                    color = c.onTertiaryContainer,
                    trackColor = c.onTertiaryContainer.copy(alpha = 0.18f)
                )
            }
            val pop = MaterialTheme.motionScheme.fastSpatialSpec<Float>()
            AnimatedContent(
                pinging,
                transitionSpec = { (fadeIn(tween(160, 60)) + androidx.compose.animation.scaleIn(pop, 0.4f)) togetherWith (fadeOut(tween(90)) + androidx.compose.animation.scaleOut(tween(120), 0.4f)) },
                label = "fabIcon"
            ) { on ->
                FilledIcon(
                    if (on) Glyph.Stop else Glyph.Bolt,
                    if (on) stringResource(R.string.servers_stop_checking) else stringResource(R.string.servers_check_ping),
                    LocalContentColor.current,
                    Modifier.size(if (on) 18.dp else 24.dp)
                )
            }
        }
    }
}

class FabHide : androidx.compose.ui.input.nestedscroll.NestedScrollConnection {
    var shown by androidx.compose.runtime.mutableStateOf(true)

    override fun onPreScroll(available: androidx.compose.ui.geometry.Offset, source: androidx.compose.ui.input.nestedscroll.NestedScrollSource): androidx.compose.ui.geometry.Offset {
        if (available.y < -4f) shown = false else if (available.y > 4f) shown = true
        return androidx.compose.ui.geometry.Offset.Zero
    }
}
