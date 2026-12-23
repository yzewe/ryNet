package dev.yzewe.rynet.ui

import android.content.Context
import android.content.pm.PackageManager
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Hwid
import dev.yzewe.rynet.data.Local
import dev.yzewe.rynet.data.Sub
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.TvLink
import dev.yzewe.rynet.data.hostOf
import dev.yzewe.rynet.data.isHttp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

fun isTv(ctx: Context): Boolean = ctx.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)

private enum class Receive { Waiting, Busy, NoNetwork }

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun TvReceivePanel(onPayload: suspend (TvLink.Payload) -> String?) {
    val c = MaterialTheme.colorScheme
    val scope = rememberCoroutineScope()
    var offer by remember { mutableStateOf<TvLink.Offer?>(null) }
    var state by remember { mutableStateOf(Receive.Waiting) }
    val latest by rememberUpdatedState(onPayload)
    val ctx = LocalContext.current
    DisposableEffect(Unit) {
        val server = TvLink.Server { p ->
            withContext(Dispatchers.Main) { state = Receive.Busy }
            val err = withContext(Dispatchers.Main) { latest(p) }
            withContext(Dispatchers.Main) { state = Receive.Waiting }
            err
        }
        val job = scope.launch {
            offer = withContext(Dispatchers.IO) {
                val (host, port) = TvLink.debugEndpoint(ctx)
                runCatching { server.open(host ?: TvLink.lanAddress(), port) }.getOrNull()
            }
            if (offer == null) state = Receive.NoNetwork else server.serve()
        }
        onDispose {
            server.close()
            job.cancel()
        }
    }
    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        AnimatedContent(offer, transitionSpec = { fadeIn() togetherWith fadeOut() }, label = "tvQr") { o ->
            if (o != null) {
                QrCode(o.url, Modifier.size(220.dp))
            } else {
                Spacer(Modifier.size(220.dp))
            }
        }
        AnimatedContent(state, transitionSpec = { fadeIn() togetherWith fadeOut() }, label = "tvState") { st ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (st == Receive.Busy) {
                    LoadingIndicator(Modifier.size(24.dp))
                    Spacer(Modifier.width(8.dp))
                }
                Text(
                    when (st) {
                        Receive.Waiting -> stringResource(R.string.settings_tv_waiting)
                        Receive.Busy -> stringResource(R.string.settings_tv_busy)
                        Receive.NoNetwork -> stringResource(R.string.settings_tv_no_network)
                    },
                    style = MaterialTheme.typography.titleMedium,
                    color = if (st == Receive.NoNetwork) c.error else c.onSurface,
                    textAlign = TextAlign.Center
                )
            }
        }
        Text(
            stringResource(R.string.settings_tv_hint),
            style = PageType.rowSummary,
            color = c.onSurfaceVariant,
            textAlign = TextAlign.Center,
            modifier = Modifier.padding(horizontal = 8.dp)
        )
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun TvSendSheet(offer: TvLink.Offer, subs: List<Sub>, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    val snackbars = LocalSnackbars.current
    val scope = rememberCoroutineScope()
    var picked by rememberSaveable { mutableStateOf(emptySet<String>()) }
    var extra by rememberSaveable { mutableStateOf("") }
    var syncHwid by rememberSaveable { mutableStateOf(false) }
    var sending by remember { mutableStateOf(false) }
    var dismiss by remember { mutableStateOf(0L) }
    val newUrl = extra.trim().takeIf(::isHttp)
    val ready = !sending && (picked.isNotEmpty() || newUrl != null)
    val send = {
        sending = true
        scope.launch {
            val payload = withContext(Dispatchers.IO) {
                val chosen = subs.filter { it.id in picked }
                TvLink.Payload(
                    subs = chosen.filterNot(Local::isLocal).map { it.info.url } + listOfNotNull(newUrl),
                    servers = chosen.firstOrNull(Local::isLocal)?.let { Subs.body(ctx, it.id) },
                    hwid = if (syncHwid) Hwid.current(ctx) else null
                )
            }
            runCatching { TvLink.send(offer, payload) }
                .onSuccess {
                    snackbars.notice(ctx.getString(R.string.settings_tv_sent))
                    dismiss = System.nanoTime()
                }
                .onFailure { snackbars.error(ctx.getString(R.string.settings_tv_send_failed, it.message)) }
            sending = false
        }
        Unit
    }
    val scroll = androidx.compose.foundation.rememberScrollState()
    AppSheet(
        title = stringResource(R.string.settings_tv_send_title),
        onDismiss = onDismiss,
        dismissRequestId = dismiss,
        imePadding = true,
        topDivider = scroll.canScrollBackward,
        bottomDivider = scroll.canScrollForward,
        footer = {
            Button(
                onClick = send,
                enabled = ready,
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp).height(ButtonDefaults.MediumContainerHeight)
            ) {
                if (sending) {
                    LoadingIndicator(Modifier.size(28.dp))
                } else {
                    Text(stringResource(R.string.settings_tv_send), style = MaterialTheme.typography.labelLarge)
                }
            }
        }
    ) {
        Column(Modifier.verticalScroll(scroll)) {
            Text(
                stringResource(R.string.settings_tv_receiver, offer.host),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 16.dp)
            )
            TvSendForm(subs, picked, { id -> picked = if (id in picked) picked - id else picked + id }, extra, { extra = it }, syncHwid) { syncHwid = !syncHwid }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun TvSendForm(
    subs: List<Sub>,
    picked: Set<String>,
    onPick: (String) -> Unit,
    extra: String,
    onExtra: (String) -> Unit,
    syncHwid: Boolean,
    onSyncHwid: () -> Unit
) {
    Column(Modifier.padding(horizontal = 16.dp)) {
        if (subs.isNotEmpty()) {
            Header(stringResource(R.string.settings_tv_subs))
            Group(
                subs.map { s ->
                    val on = s.id in picked
                    Item(
                        if (Local.isLocal(s)) Glyph.List else Glyph.Link,
                        s.info.title?.takeIf { it.isNotBlank() } ?: if (Local.isLocal(s)) stringResource(R.string.settings_tv_my_servers) else hostOf(s.info.url),
                        if (Local.isLocal(s) || s.info.title.isNullOrBlank()) null else hostOf(s.info.url),
                        on
                    ) { onPick(s.id) }
                }
            )
        }
        BlockTitle(stringResource(R.string.settings_tv_new_sub))
        TextField(
            value = extra,
            onValueChange = onExtra,
            placeholder = { Text("https://…") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
            shape = RoundedCornerShape(Segments.Outer),
            colors = fieldColors(MaterialTheme.colorScheme.card),
            modifier = Modifier.fillMaxWidth().remoteField(RoundedCornerShape(Segments.Outer))
        )
        Spacer(Modifier.height(20.dp))
        Group(
            listOf(
                Item(Glyph.Smartphone, stringResource(R.string.settings_tv_sync_hwid), null, syncHwid, onClick = onSyncHwid)
            )
        )
        Spacer(Modifier.height(8.dp))
    }
}
