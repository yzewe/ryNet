package dev.yzewe.rynet.ui

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.text.format.DateUtils
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.relocation.BringIntoViewResponder
import androidx.compose.foundation.relocation.bringIntoViewResponder
import androidx.compose.material3.CircularWavyProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import dev.yzewe.rynet.Lang
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Profile
import dev.yzewe.rynet.data.SpeedResult
import dev.yzewe.rynet.data.SpeedRun
import dev.yzewe.rynet.data.SpeedTest
import kotlin.math.ln

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun SpeedScreen(profile: Profile?, onStart: () -> Unit, onCancel: () -> Unit, onBack: () -> Unit) {
    val ctx = LocalContext.current
    var run by remember { mutableStateOf(SpeedRun()) }
    var history by remember { mutableStateOf(SpeedTest.history(ctx)) }
    DisposableEffect(Unit) {
        val r = object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) {
                run = SpeedTest.read(i)
                if (run.phase == SpeedRun.Phase.Done) history = SpeedTest.history(ctx)
            }
        }
        ContextCompat.registerReceiver(ctx, r, IntentFilter(SpeedTest.ACTION), ContextCompat.RECEIVER_NOT_EXPORTED)
        onDispose {
            ctx.unregisterReceiver(r)
            if (run.running) onCancel()
        }
    }
    var confirmClear by remember { mutableStateOf(false) }
    if (confirmClear) {
        DeleteDialog(
            stringResource(R.string.speed_clear_title),
            if (history.size == 1) stringResource(R.string.speed_clear_one) else pluralStringResource(R.plurals.speed_clear_tests, history.size, history.size),
            stringResource(R.string.speed_clear),
            onConfirm = {
                SpeedTest.clear(ctx)
                history = emptyList()
            },
            onDismiss = { confirmClear = false }
        )
    }
    PageScaffold(
        stringResource(R.string.speed_title),
        onBack,
    ) {
        item(key = "speed") {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Ring(run, profile, onStart = {
                    run = SpeedRun(SpeedRun.Phase.Servers)
                    onStart()
                }, onCancel = onCancel)
                AnimatedVisibility(run.phase == SpeedRun.Phase.Error) {
                    NoticeBlock(Glyph.Close, run.error.orEmpty(), error = true)
                }
                if (history.isNotEmpty()) {
                    Column {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.weight(1f)) { Header(stringResource(R.string.speed_history)) }
                            androidx.compose.material3.TextButton(onClick = { confirmClear = true }, enabled = !run.running) {
                                Text(stringResource(R.string.speed_clear), style = MaterialTheme.typography.labelLarge)
                            }
                        }
                        Column(verticalArrangement = Arrangement.spacedBy(Segments.Gap)) {
                            history.forEachIndexed { i, h -> HistoryRow(h, Segments.shape(i, history.size)) }
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalFoundationApi::class)
@Composable
private fun Ring(run: SpeedRun, profile: Profile?, onStart: () -> Unit, onCancel: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val target = when (run.phase) {
        SpeedRun.Phase.Download, SpeedRun.Phase.Upload -> scale(run.value / 1e6)
        SpeedRun.Phase.Ping -> run.fraction.toFloat()
        SpeedRun.Phase.Done -> scale((run.download ?: 0.0) / 1e6)
        else -> 0f
    }
    val progress by animateFloatAsState(target, MaterialTheme.motionScheme.slowSpatialSpec(), label = "gauge")
    val color by animateColorAsState(if (run.phase == SpeedRun.Phase.Upload) c.tertiary else c.primary, label = "color")
    val stroke = with(LocalDensity.current) { Stroke(8.dp.toPx(), cap = StrokeCap.Round) }
    val gauge = (LocalConfiguration.current.screenHeightDp * 0.30f).dp.coerceIn(192.dp, 248.dp)
    val side = with(LocalDensity.current) { gauge.toPx() }
    val whole = remember(side) {
        object : BringIntoViewResponder {
            override fun calculateRectForParent(localRect: Rect) = Rect(0f, 0f, side, side)
            override suspend fun bringChildIntoView(localRect: () -> Rect?) = Unit
        }
    }
    var held by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().padding(top = 12.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(gauge).bringIntoViewResponder(whole).onFocusChanged { held = it.hasFocus }, contentAlignment = Alignment.Center) {
            CircularWavyProgressIndicator(
                progress = { progress },
                modifier = Modifier.fillMaxSize(),
                color = color,
                trackColor = c.secondaryContainer,
                stroke = stroke,
                trackStroke = stroke,
                amplitude = { if (run.running) 0.7f else 0f },
                wavelength = 32.dp
            )
            AnimatedContent(
                if (run.running || run.phase == SpeedRun.Phase.Done) run.running else null,
                transitionSpec = { (fadeIn(Springs.effects()) + scaleIn(Springs.bouncy(), 0.8f)) togetherWith (fadeOut(Springs.effects()) + scaleOut(targetScale = 0.8f)) },
                contentAlignment = Alignment.Center,
                label = "center"
            ) { running ->
                val focus = remember { FocusRequester() }
                LaunchedEffect(Unit) {
                    if (held) {
                        withFrameNanos { }
                        runCatching { focus.requestFocus() }
                    }
                }
                if (running == null) {
                    PillButton(
                        stringResource(R.string.speed_start),
                        onStart,
                        Modifier.focusRequester(focus),
                        enabled = profile?.supported == true,
                        leading = { Icon(Glyph.Speed, null, Modifier.size(22.dp)) }
                    )
                } else {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Reading(run)
                        Spacer(Modifier.height(8.dp))
                        CircleIconButton(
                            if (running) Glyph.Close else Glyph.Refresh,
                            stringResource(if (running) R.string.speed_stop else R.string.speed_retry),
                            if (running) onCancel else onStart,
                            Modifier.focusRequester(focus)
                        )
                    }
                }
            }
        }
        Spacer(Modifier.height(20.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            profile?.let {
                FlagIcon(it.flag, Modifier.size(width = 22.dp, height = 16.dp), outline = false)
                Spacer(Modifier.width(8.dp))
                Text(it.name, style = PageType.rowTitle, color = c.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        val place = run.server ?: run.result?.let { listOf(it.sponsor, it.target).filter { s -> s.isNotBlank() }.joinToString(" · ") }
        AnimatedContent(
            place ?: if (run.phase == SpeedRun.Phase.Servers) stringResource(R.string.speed_finding) else profile?.kind.orEmpty(),
            Modifier.padding(top = 4.dp),
            transitionSpec = { fadeIn() togetherWith fadeOut() },
            contentAlignment = Alignment.Center,
            label = "place"
        ) {
            Text(it, style = PageType.rowSummary, color = c.onSurfaceVariant, textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Row(Modifier.padding(top = 20.dp, bottom = 4.dp)) {
            Metric(stringResource(R.string.speed_ping), Glyph.Pulse, run.ping?.let { "${it.toInt()}" }, stringResource(R.string.speed_ms), run.phase == SpeedRun.Phase.Ping)
            Metric(stringResource(R.string.speed_download), Glyph.Down, run.download?.let(::mbps), stringResource(R.string.speed_mbps), run.phase == SpeedRun.Phase.Download)
            Metric(stringResource(R.string.speed_upload), Glyph.Up, run.upload?.let(::mbps), stringResource(R.string.speed_mbps), run.phase == SpeedRun.Phase.Upload)
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Reading(run: SpeedRun) {
    val c = MaterialTheme.colorScheme
    val shown by animateFloatAsState((if (run.phase == SpeedRun.Phase.Done) run.download ?: 0.0 else run.value).toFloat(), spring(stiffness = Spring.StiffnessMediumLow), label = "value")
    AnimatedContent(run.phase == SpeedRun.Phase.Servers, transitionSpec = { fadeIn(Springs.effects()) togetherWith fadeOut(Springs.effects()) }, contentAlignment = Alignment.Center, label = "reading") { finding ->
        if (finding) {
            LoadingIndicator(Modifier.padding(vertical = 10.dp).size(72.dp), color = c.primary)
        } else {
            val ping = run.phase == SpeedRun.Phase.Ping
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(
                    stringResource(if (ping) R.string.speed_ping else if (run.phase == SpeedRun.Phase.Upload) R.string.speed_upload else R.string.speed_download),
                    style = MaterialTheme.typography.labelLarge,
                    color = c.onSurfaceVariant
                )
                Text(
                    if (ping) shown.toInt().toString() else mbps(shown.toDouble()),
                    style = MaterialTheme.typography.displayMediumEmphasized.merge(TextStyle(fontFeatureSettings = "tnum")),
                    color = c.onSurface,
                    maxLines = 1
                )
                Text(stringResource(if (ping) R.string.speed_ms else R.string.speed_mbps), style = MaterialTheme.typography.labelLarge, color = c.onSurfaceVariant)
            }
        }
    }
}

internal fun mbps(bps: Double): String {
    val m = bps / 1e6
    return if (m < 100) String.format(Lang.locale, "%.1f", m) else m.toInt().toString()
}

private fun scale(mbps: Double): Float = (ln(1 + mbps.coerceAtLeast(0.0)) / ln(1 + 1000.0)).toFloat().coerceIn(0f, 1f)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun RowScope.Metric(title: String, icon: ImageVector, value: String?, unit: String, active: Boolean) {
    val c = MaterialTheme.colorScheme
    Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, tint = if (active || value != null) c.primary else c.onSurfaceVariant, modifier = Modifier.size(16.dp))
            Spacer(Modifier.width(4.dp))
            Text(title, style = PageType.header, color = c.onSurfaceVariant, maxLines = 1)
        }
        Row(Modifier.padding(top = 4.dp).height(32.dp), verticalAlignment = Alignment.Bottom) {
            Text(value ?: "—", style = MaterialTheme.typography.titleLargeEmphasized.merge(TextStyle(fontFeatureSettings = "tnum")), color = if (value != null) c.onSurface else c.outline, maxLines = 1)
            if (value != null) Text(" $unit", style = MaterialTheme.typography.labelMedium, color = c.onSurfaceVariant, modifier = Modifier.padding(bottom = 3.dp), maxLines = 1)
        }
    }
}

@Composable
private fun HistoryRow(h: SpeedResult, shape: Shape) {
    val ctx = LocalContext.current
    Surface(shape = shape, color = MaterialTheme.colorScheme.card, modifier = Modifier.fillMaxWidth()) {
        Row(Modifier.padding(horizontal = 16.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            FlagIcon(h.flag, Modifier.size(width = 36.dp, height = 27.dp), MaterialTheme.shapes.small)
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f)) {
                Text(h.name, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    DateUtils.formatDateTime(ctx, h.at, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME or DateUtils.FORMAT_ABBREV_MONTH) +
                        stringResource(R.string.speed_history_ping, h.ping.toInt()),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1
                )
            }
            Column(horizontalAlignment = Alignment.End) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Glyph.Down, null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(16.dp))
                    Text(mbps(h.download), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Glyph.Up, null, tint = MaterialTheme.colorScheme.tertiary, modifier = Modifier.size(16.dp))
                    Text(mbps(h.upload), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
                }
            }
        }
    }
}
