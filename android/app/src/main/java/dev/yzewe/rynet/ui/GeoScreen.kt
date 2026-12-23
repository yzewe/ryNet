@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.GeoDat
import dev.yzewe.rynet.data.GeoSource
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.isHttp
import dev.yzewe.rynet.data.text
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun GeoScreen(settings: Settings, onChange: (Settings) -> Unit, onBack: () -> Unit) {
    val ctx = LocalContext.current
    val res = LocalResources.current
    val view = LocalView.current
    val snackbars = LocalSnackbars.current
    val scope = rememberCoroutineScope()
    val current by rememberUpdatedState(settings)
    val change by rememberUpdatedState(onChange)
    val busy by GeoDat.busy.collectAsState()
    var infos by remember { mutableStateOf<Map<String, GeoDat.Info>?>(null) }
    var menu by rememberSaveable { mutableStateOf(false) }
    var linking by rememberSaveable { mutableStateOf(false) }
    var opened by remember { mutableStateOf<String?>(null) }
    var deleting by remember { mutableStateOf<GeoSource?>(null) }
    val pick = remember { HoldPick() }
    val sources = settings.geoSources
    LaunchedEffect(sources, busy.keys) { infos = withContext(Dispatchers.IO) { runCatching { GeoDat.infos(ctx, sources) }.getOrDefault(emptyMap()) } }

    fun fail(e: Throwable) = snackbars.error(if (e is IOException) res.getString(R.string.rules_geo_failed, e.text()) else e.text())
    fun drop(ids: Set<String>) = change(current.copy(geoSources = current.geoSources.filter { it.id !in ids }))
    fun add(make: () -> List<GeoSource>, load: (GeoSource) -> Unit) {
        scope.launch {
            val new = withContext(Dispatchers.IO) { runCatching(make) }.onFailure(::fail).getOrNull()?.filter { s -> current.geoSources.none { it.id == s.id } } ?: return@launch
            if (new.isEmpty()) return@launch snackbars.notice(res.getString(R.string.rules_geo_exists))
            change(current.copy(geoSources = current.geoSources + new))
            new.forEach { s ->
                launch {
                    withContext(Dispatchers.IO) { runCatching { load(s) } }.onFailure {
                        drop(setOf(s.id))
                        fail(it)
                    }
                }
            }
        }
    }
    fun link(url: String) = add({ listOf(GeoDat.source(ctx, url)) }) { GeoDat.load(ctx, it) }
    fun update(s: GeoSource) {
        scope.launch { withContext(Dispatchers.IO) { runCatching { GeoDat.load(ctx, s) } }.onFailure(::fail) }
    }
    val file = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) add({ listOf(GeoDat.source(ctx, uri)) }) { GeoDat.load(ctx, it, uri) }
    }

    BackHandler(menu) { menu = false }
    PageScaffold(stringResource(R.string.rules_geo_files), onBack = onBack, list = rememberLazyListState(), overlay = {
        Scrim(menu) { menu = false }
        Box(Modifier.align(Alignment.BottomEnd).navigationBarsPadding().padding(end = 16.dp, bottom = 16.dp)) {
            AddMenu(
                menu,
                { menu = it },
                listOf(
                    Triple(Glyph.Upload, stringResource(R.string.rules_from_file)) { file.launch(arrayOf("*/*")) },
                    Triple(Glyph.Link, stringResource(R.string.rules_geo_link)) { linking = true }
                )
            )
        }
    }, bottom = 96.dp) {
        if (sources.isEmpty()) {
            item(key = "empty") {
                Box(Modifier.enter(0)) {
                    EmptyPage(Glyph.Globe, stringResource(R.string.rules_geo_empty), stringResource(R.string.rules_geo_empty_text), stringResource(R.string.rules_geo_link), Glyph.Link) { linking = true }
                }
            }
        }
        itemsIndexed(sources, key = { _, s -> s.id }) { i, s ->
            val src = remember { MutableInteractionSource() }
            val info = infos?.get(s.id)
            val percent = busy[s.id]
            var at by remember { mutableStateOf<Offset?>(null) }
            Box(Modifier.animateItem()) {
                SettingsRow(
                    shape = Segments.animated(i, sources.size),
                    onClick = {
                        view.haptic(Haptic.Tap)
                        at = null
                        opened = s.id
                    },
                    leading = { RowIcon(if (info?.sites == false) Glyph.Route else Glyph.Globe, src) },
                    interactionSource = src,
                    title = s.name,
                    summary = when {
                        percent != null -> if (percent >= 0) stringResource(R.string.rules_geo_loading_percent, percent) else stringResource(R.string.rules_geo_loading)
                        info != null -> listOf(stringResource(if (info.sites) R.string.rules_sites else R.string.rules_networks), pluralStringResource(R.plurals.rules_categories_n, info.count, info.count), ago(res, info.updated)).joinToString(" · ")
                        else -> stringResource(R.string.rules_geo_missing).takeIf { infos != null }
                    },
                    modifier = Modifier.padding(bottom = Segments.Gap).holdMenu(pick) {
                        at = it
                        opened = s.id
                    }
                ) { if (percent != null) LoadingIndicator(Modifier.size(24.dp)) }
                Box((at?.let { p -> Modifier.offset { IntOffset(p.x.toInt(), p.y.toInt()) } } ?: Modifier.align(Alignment.BottomEnd).padding(end = 16.dp)).size(1.dp)) {
                    GeoMenu(
                        pick,
                        open = opened == s.id,
                        update = s.url.isNotEmpty() && percent == null,
                        onDismiss = { opened = null },
                        onUpdate = {
                            opened = null
                            update(s)
                        },
                        onDelete = {
                            opened = null
                            deleting = s
                        }
                    )
                }
            }
        }
    }
    if (linking) GeoLinkDialog({ linking = false }, ::link)
    deleting?.let { s ->
        DeleteDialog(stringResource(R.string.rules_geo_delete, s.name), stringResource(R.string.rules_geo_delete_text), stringResource(R.string.rules_delete), { drop(setOf(s.id)) }, { deleting = null })
    }
}

@Composable
private fun GeoMenu(pick: HoldPick, open: Boolean, update: Boolean, onDismiss: () -> Unit, onUpdate: () -> Unit, onDelete: () -> Unit) {
    androidx.compose.material3.DropdownMenuPopup(expanded = open, onDismissRequest = onDismiss) {
        val n = if (update) 2 else 1
        if (update) MenuGroup(0, n) { HoldItem(pick, 0, stringResource(R.string.rules_geo_update), { HoldIcon(Glyph.Refresh) }, MenuDefaults.itemShape(0, 1).shape, onClick = onUpdate) }
        MenuGroup(n - 1, n) { HoldItem(pick, 1, stringResource(R.string.rules_delete), { HoldIcon(Glyph.Delete, danger = true) }, MenuDefaults.itemShape(0, 1).shape, danger = true, onClick = onDelete) }
    }
}

@Composable
private fun GeoLinkDialog(onDismiss: () -> Unit, onAdd: (String) -> Unit) {
    val clipboard = LocalClipboardManager.current
    var text by rememberSaveable { mutableStateOf(clipboard.getText()?.text?.trim()?.takeIf { isHttp(it) && it.substringBefore('?').endsWith(".dat", true) }.orEmpty()) }
    val url = text.trim()
    val ok = isHttp(url) && url.substringAfter("://").substringBefore('/').isNotEmpty() && url.none { it.isWhitespace() }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.rules_geo_link_title)) },
        text = {
            OutlinedTextField(
                text,
                { text = it },
                placeholder = { Text("https://example.com/geosite.dat") },
                isError = url.isNotEmpty() && !ok && !"https://".startsWith(url),
                maxLines = 4,
                shape = MaterialTheme.shapes.large,
                modifier = Modifier.fillMaxWidth().remoteField(MaterialTheme.shapes.large)
            )
        },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                onAdd(url)
            }, enabled = ok) { Text(stringResource(R.string.rules_add)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.rules_cancel)) } }
    )
}

@Composable
internal fun rememberGeoNames(geo: List<GeoSource>, kind: String): State<List<Pair<String, Int>>> {
    val ctx = LocalContext.current
    return produceState(emptyList(), geo, kind) { value = withContext(Dispatchers.IO) { runCatching { GeoDat.names(ctx, geo, kind) }.getOrDefault(emptyList()) } }
}
