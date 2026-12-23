@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.getValue
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.repeatOnLifecycle
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Endpoints
import dev.yzewe.rynet.data.Route
import dev.yzewe.rynet.data.Routes
import dev.yzewe.rynet.data.readLimited
import kotlinx.coroutines.delay

internal fun geoLink(kind: String, name: String): String = "${Endpoints.GEO_PAGES}/$kind/${name.lowercase()}.list"

@Composable
internal fun ShareRouteSheet(route: Route, labels: Map<String, String>, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    val res = LocalResources.current
    val link = remember(route) { Routes.link(route) }
    val looks = rememberLooks(route.what, labels)
    val name = remember(route, looks) { res.title(route, looks) }
    fun share() {
        if (link.length <= TEXT_MAX) return ctx.shareText(link, name)
        val dir = java.io.File(ctx.cacheDir, "export").apply { mkdirs() }
        val file = java.io.File(dir, "${name.replace(Regex("[^\\p{L}\\p{N} _-]"), "").ifBlank { "route" }}.rynet.txt").apply { writeText(link) }
        runCatching { ctx.shareFiles(listOf(file), name, "text/plain") }
    }
    ShareSheet(name, link, stringResource(R.string.rules_copy), stringResource(R.string.rules_share), Glyph.Share, ::share, onDismiss) {
        if (link.length <= QR_MAX) {
            QrCode(link, Modifier.fillMaxWidth(0.8f))
        } else {
            val parts = remember(link) { Routes.parts(link) }
            var frame by remember { mutableIntStateOf(0) }
            val lifecycle = androidx.lifecycle.compose.LocalLifecycleOwner.current.lifecycle
            LaunchedEffect(parts) {
                lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.STARTED) {
                    while (true) {
                        delay(QR_FRAME_MS)
                        frame = (frame + 1) % parts.size
                    }
                }
            }
            QrCode(parts[frame], Modifier.fillMaxWidth(0.8f), stream = true)
            LinearWavyProgressIndicator(progress = { (frame + 1f) / parts.size }, modifier = Modifier.fillMaxWidth(0.8f))
            Text(stringResource(R.string.rules_part, frame + 1, parts.size), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

private const val QR_MAX = 900
private const val QR_FRAME_MS = 750L
private const val TEXT_MAX = 3800

@Composable
internal fun ImportRoute(start: String, labels: Map<String, String>, onDismiss: () -> Unit, onAdd: (Route) -> Unit) {
    var route by remember { mutableStateOf(Routes.parse(start)) }
    route?.let { ImportRouteSheet(it, labels, onDismiss, onAdd) } ?: RouteLinkDialog(start, onDismiss) { route = it }
}

@Composable
private fun ImportRouteSheet(from: Route, labels: Map<String, String>, onDismiss: () -> Unit, onAdd: (Route) -> Unit) {
    val res = LocalResources.current
    val c = MaterialTheme.colorScheme
    var route by remember { mutableStateOf(from) }
    var where by remember { mutableStateOf(false) }
    val looks = rememberLooks(route.what, labels)
    val except = rememberLooks(route.except, labels)
    AppSheet(
        remember(route, looks) { res.title(route, looks) },
        onDismiss,
        footer = {
            SheetButtons {
                PillButton(stringResource(R.string.rules_cancel), onDismiss, Modifier.weight(1f), accent = false)
                PillButton(stringResource(R.string.rules_add), {
                    onAdd(route)
                    onDismiss()
                }, Modifier.weight(1f))
            }
        }
    ) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = 8.dp)) {
            if (looks.isNotEmpty()) Header(stringResource(R.string.routes_what))
            Pieces(looks, null) {}
            if (except.isNotEmpty()) {
                Header(stringResource(R.string.routes_except))
                Pieces(except, null) {}
            }
            if (route.rows.isNotEmpty()) {
                Header(stringResource(R.string.routes_own_text))
                Text(route.rows.joinToString("\n"), style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace), color = c.onSurfaceVariant, maxLines = 12, overflow = TextOverflow.Ellipsis)
            }
            if (route.aims) {
                Header(stringResource(R.string.routes_where))
                DestPill(rememberDest(route.action, route.servers), height = 44.dp) { where = true }
            }
        }
    }
    if (where) WhereSheet(route.action, route.servers, { where = false }) { action, servers -> route = route.copy(action = action, servers = servers) }
}

@Composable
private fun RouteLinkDialog(initial: String, onDismiss: () -> Unit, onResult: (Route) -> Unit) {
    val clipboard = LocalClipboardManager.current
    var text by rememberSaveable {
        mutableStateOf(initial.ifEmpty { clipboard.getText()?.text?.trim()?.takeIf { Routes.isLink(it) }.orEmpty() })
    }
    var scan by remember { mutableStateOf(false) }
    val route = remember(text) { Routes.parse(text) }
    val ctx = LocalContext.current
    val file = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            runCatching {
                ctx.contentResolver.openInputStream(uri)?.readLimited(1 shl 20)?.decodeToString()?.trim()
            }.getOrNull()?.let { text = it }
        }
    }
    if (scan) {
        val parts = remember { Routes.Assembler() }
        var got by remember { mutableIntStateOf(0) }
        QrScanDialog(
            onResult = {
                text = it
                scan = false
            },
            onDismiss = { scan = false },
            title = stringResource(R.string.routes_link_title),
            keep = { t ->
                if (!Routes.isPart(t)) return@QrScanDialog false
                val whole = parts.add(t)
                got = parts.count
                if (whole != null) {
                    text = whole
                    scan = false
                }
                true
            },
            progress = if (got > 0) stringResource(R.string.rules_got, got, parts.total) else null
        )
        return
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.routes_link_title)) },
        text = {
            OutlinedTextField(
                text,
                { text = it },
                placeholder = { Text("rynet://set/…") },
                isError = text.isNotBlank() && route == null,
                maxLines = 4,
                shape = MaterialTheme.shapes.large,
                trailingIcon = {
                    androidx.compose.material3.IconButton(onClick = { scan = true }) { Icon(Glyph.QrScan, stringResource(R.string.rules_scan_qr)) }
                },
                modifier = Modifier.fillMaxWidth().remoteField(MaterialTheme.shapes.large)
            )
        },
        confirmButton = {
            TextButton(onClick = {
                route?.let(onResult)
            }, enabled = route != null) { Text(stringResource(R.string.rules_open)) }
        },
        dismissButton = {
            Row {
                TextButton(onClick = { file.launch(arrayOf("text/*", "application/octet-stream")) }) { Text(stringResource(R.string.rules_from_file)) }
                TextButton(onClick = onDismiss) { Text(stringResource(R.string.rules_cancel)) }
            }
        }
    )
}
