package dev.yzewe.rynet.ui

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.CoreProc
import dev.yzewe.rynet.data.CoreStats
import dev.yzewe.rynet.data.Diag
import dev.yzewe.rynet.data.Reports
import dev.yzewe.rynet.data.Root
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.vpn.RynetService
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun DiagScreen(settings: Settings, vpnOn: Boolean, onChange: (Settings) -> Unit, onBack: () -> Unit) {
    val ctx = LocalContext.current
    val res = LocalResources.current
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var note by remember { mutableStateOf<String?>(null) }
    var refresh by remember { mutableStateOf(0) }
    var confirmClear by remember { mutableStateOf(false) }
    var confirmSend by remember { mutableStateOf(false) }
    if (confirmSend) SendLogsDialog(onConfirm = { onChange(settings.sendingLogs(true)) }, onDismiss = { confirmSend = false })
    if (confirmClear) {
        DeleteDialog(
            stringResource(R.string.settings_diag_clear_title),
            stringResource(R.string.settings_diag_clear_text),
            stringResource(R.string.settings_diag_clear),
            onConfirm = {
                scope.launch(Dispatchers.IO) {
                    Diag.clear(ctx)
                    refresh++
                }
            },
            onDismiss = { confirmClear = false }
        )
    }

    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val size by produceState(0L, refresh, settings.debugLog) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                value = withContext(Dispatchers.IO) { Diag.size(ctx) }
                delay(2000)
            }
        }
    }
    val sentAt by produceState(0L, refresh, settings.sendLogs) { value = withContext(Dispatchers.IO) { Reports.sentAt(ctx) } }
    val live by produceState<Pair<CoreStats.Snapshot?, CoreProc?>>(null to null, vpnOn) {
        if (!vpnOn) return@produceState
        val stats = withContext(Dispatchers.IO) { CoreStats.open(ctx) }
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                RynetService.probe(ctx)
                delay(300)
                value = withContext(Dispatchers.IO) { stats?.read() to CoreProc.load(ctx) }
                delay(1700)
            }
        }
    }
    val tail by produceState(emptyList<String>(), refresh) {
        value = withContext(Dispatchers.IO) { Diag.tail(ctx).takeLast(80) }
    }

    val root by produceState(false) { value = withContext(Dispatchers.IO) { Root.available() } }

    fun toggleLog() {
        val on = !settings.debugLog
        onChange(if (on) settings.copy(debugLog = true) else settings.sendingLogs(false))
        note = if (on) ctx.getString(R.string.settings_diag_recording_note) else null
        if (on && root) scope.launch(Dispatchers.IO) { Root.run("dumpsys batterystats --reset") }
    }

    fun share() {
        busy = true
        scope.launch {
            if (vpnOn) {
                RynetService.flushLog(ctx)
                delay(400)
            }
            val zip = withContext(Dispatchers.IO) { runCatching { Diag.export(ctx, root) } }
            busy = false
            zip.onSuccess { ctx.shareFiles(listOf(it), ctx.getString(R.string.settings_diag_log_chooser), "application/zip") }.onFailure { note = it.message }
        }
    }

    PageScaffold(stringResource(R.string.settings_diag), onBack = onBack) {
        item {
            Header(stringResource(R.string.settings_diag_recording))
            Group(
                listOf(
                    Item(
                        Glyph.Pulse,
                        stringResource(R.string.settings_diag_verbose),
                        if (size > 0) bytes(res, size) else null,
                        settings.debugLog
                    ) { toggleLog() },
                    Item(
                        Glyph.Upload,
                        stringResource(R.string.settings_app_send_logs),
                        sentAt.takeIf { settings.sendLogs && it > 0 }?.let { stringResource(R.string.settings_diag_sent, time(it)) },
                        settings.sendLogs
                    ) { if (settings.sendLogs) onChange(settings.sendingLogs(false)) else confirmSend = true },
                    Item(
                        Glyph.Share,
                        stringResource(R.string.settings_diag_share),
                        null,
                        action = true,
                        busy = busy,
                        enabled = size > 0,
                        onClick = ::share
                    ),
                    Item(
                        Glyph.Delete,
                        stringResource(R.string.settings_diag_clear_log),
                        null,
                        action = true,
                        enabled = size > 0
                    ) { confirmClear = true }
                )
            )
            NoteText(note)
        }
        item {
            ProfilingSection(
                vpnOn,
                extra = listOf(
                    Item(
                        Glyph.Grid,
                        stringResource(R.string.settings_diag_ui_debug),
                        null,
                        settings.uiDebug
                    ) { onChange(settings.copy(uiDebug = !settings.uiDebug)) }
                )
            )
        }
        item {
            Header(stringResource(R.string.settings_diag_core))
            val (s, p) = live
            if (!vpnOn || s == null) {
                Group(listOf(Item(Glyph.Power, stringResource(R.string.settings_diag_state), stringResource(R.string.settings_diag_vpn_off), onClick = null)))
            } else {
                Group(
                    emptyList(),
                    top = {
                        GroupCard {
                            Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                Metric(stringResource(R.string.settings_diag_memory), p?.let { bytes(res, it.rssKb * 1024) } ?: "—")
                                p?.pssKb?.let { pss ->
                                    Metric(
                                        stringResource(R.string.settings_diag_own),
                                        listOfNotNull(
                                            "PSS ${bytes(res, pss * 1024)}",
                                            p.nativeKb?.let { "native ${bytes(res, it * 1024)}" },
                                            p.javaKb?.let { "Java ${bytes(res, it * 1024)}" }
                                        ).joinToString(" · ")
                                    )
                                }
                                Metric(stringResource(R.string.settings_diag_cpu), p?.let { stringResource(R.string.settings_diag_cpu_value, it.cpuMs / 1000.0) } ?: "—")
                                val perSecond = stringResource(R.string.settings_diag_per_second)
                                Metric(
                                    stringResource(R.string.settings_diag_wakeups),
                                    p?.wakeups?.let { w -> listOfNotNull("$w", p.wakeRate?.let { perSecond.format(it) }).joinToString(" · ") } ?: "—"
                                )
                                Metric(stringResource(R.string.settings_diag_connections), stringResource(R.string.settings_diag_connections_value, s.tcpActive, s.udpActive, s.tcpTotal))
                                Metric(stringResource(R.string.settings_diag_dns), s.dns.toString())
                                if (s.errors.any { it > 0 }) {
                                    val (t, tls, reset, refused, other) = s.errors
                                    Metric(stringResource(R.string.settings_diag_errors), stringResource(R.string.settings_diag_errors_value, t, tls, reset, refused, other))
                                }
                                Metric(stringResource(R.string.settings_diag_traffic), "↓ ${bytes(res, s.down)} · ↑ ${bytes(res, s.up)}")
                            }
                        }
                    }
                )
            }
        }
        if (tail.isNotEmpty()) {
            item {
                Header(stringResource(R.string.settings_diag_log))
                Surface(shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.card, modifier = Modifier.fillMaxWidth()) {
                    Text(
                        tail.joinToString("\n") { it.substringAfter('T').replace(Regex("^(\\d\\d:\\d\\d:\\d\\d)\\.\\d+Z"), "$1") },
                        style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                        softWrap = false,
                        modifier = Modifier.horizontalScroll(rememberScrollState()).padding(16.dp)
                    )
                }
            }
        }
    }
    LaunchedEffect(settings.debugLog) { refresh++ }
}

@Composable
private fun Metric(label: String, value: String) {
    Row {
        Text(label, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, softWrap = false)
        Spacer(Modifier.width(16.dp))
        Text(value.replace(Regex("(?<!·) (?!·)"), "\u00A0"), style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.End, modifier = Modifier.weight(1f))
    }
}
