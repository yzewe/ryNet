package dev.yzewe.rynet.ui

import android.content.Intent
import android.content.res.Resources
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.FloatingActionButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.LifecycleResumeEffect
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Plugins
import dev.yzewe.rynet.data.Subs
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

private const val MAX_PLUGIN = 16 shl 20

private fun kindGlyph(m: Plugins.Manifest): ImageVector = when (m.kind) {
    "tunnel" -> Glyph.Route
    "transport" -> if (m.carries == "datagram") Glyph.Pulse else Glyph.Swap
    else -> Glyph.Extension
}

private fun dangerTitle(res: Resources, key: String, m: Plugins.Manifest): String = when (key) {
    "net_any" -> res.getString(R.string.plugins_danger_net_any)
    "net_lan" -> res.getString(R.string.plugins_danger_net_lan)
    "memory" -> res.getString(R.string.plugins_danger_memory, m.memoryMb)
    "keepalive" -> res.getString(R.string.plugins_danger_keepalive)
    else -> key
}

private fun dangerText(res: Resources, key: String): String = when (key) {
    "net_any" -> res.getString(R.string.plugins_danger_net_any_text)
    "net_lan" -> res.getString(R.string.plugins_danger_net_lan_text)
    "memory" -> res.getString(R.string.plugins_danger_memory_text)
    "keepalive" -> res.getString(R.string.plugins_danger_keepalive_text)
    else -> ""
}

private fun dangerGlyph(key: String): ImageVector = when (key) {
    "net_any" -> Glyph.Globe
    "net_lan" -> Glyph.Lan
    "memory" -> Glyph.Memory
    "keepalive" -> Glyph.Battery
    else -> Glyph.Shield
}

private fun readAll(ctx: android.content.Context, uri: android.net.Uri): ByteArray = ctx.contentResolver.openInputStream(uri)!!.use { s ->
    val out = java.io.ByteArrayOutputStream()
    val buf = ByteArray(64 * 1024)
    while (true) {
        val n = s.read(buf)
        if (n < 0) break
        out.write(buf, 0, n)
        require(out.size() <= MAX_PLUGIN) { ctx.getString(R.string.plugins_too_large) }
    }
    out.toByteArray()
}

private fun sizeLine(size: Long, sha: String) = "${size / 1024} KB · SHA-256 ${sha.take(12)}…"

private fun expiryDate(unix: Long): String = DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(unix * 1000))

private fun versionLine(m: Plugins.Manifest) = m.version

@Composable
private fun PluginTile(m: Plugins.Manifest, on: Boolean, size: Dp) {
    val c = MaterialTheme.colorScheme
    val bg by animateColorAsState(if (on) c.secondaryContainer else c.surfaceContainerHighest, Springs.effects(), label = "tileBg")
    val fg by animateColorAsState(if (on) c.primary else c.onSurfaceVariant, Springs.effects(), label = "tileFg")
    Box(Modifier.size(size).clip(RoundedCornerShape(size * 0.32f)).background(bg), contentAlignment = Alignment.Center) {
        val custom = remember(m.icon) { m.icon.takeIf { it.isNotEmpty() }?.let(SvgIcon::of) }
        Icon(custom ?: kindGlyph(m), null, tint = fg, modifier = Modifier.size(size * 0.5f))
    }
}

@Composable
private fun PluginHead(m: Plugins.Manifest, line: String, on: Boolean, size: Dp, titleSize: androidx.compose.ui.text.TextStyle?) {
    Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        PluginTile(m, on, size)
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            titleSize?.let { Text(m.name, style = it, color = MaterialTheme.colorScheme.onSurface, maxLines = 2) }
            Text(line, style = if (titleSize == null) MaterialTheme.typography.bodyLarge else PageType.rowSummary, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 2)
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun PluginsScreen(onOpen: (String) -> Unit, onBack: () -> Unit, incoming: android.net.Uri? = null) {
    val ctx = LocalContext.current
    val res = LocalResources.current
    val view = LocalView.current
    val snackbars = LocalSnackbars.current
    val scope = rememberCoroutineScope()
    var plugins by remember { mutableStateOf<List<Plugins.Info>?>(null) }
    var pending by remember { mutableStateOf<Pair<ByteArray, Plugins.Inspect>?>(null) }

    fun reload() {
        scope.launch { plugins = withContext(Dispatchers.IO) { runCatching { Plugins.list() }.getOrDefault(emptyList()) } }
    }
    LifecycleResumeEffect(Unit) {
        reload()
        onPauseOrDispose {}
    }
    fun take(uri: android.net.Uri) {
        scope.launch {
            val r = withContext(Dispatchers.IO) {
                runCatching {
                    Plugins.dir(ctx).mkdirs()
                    Plugins.init(ctx)
                    val bytes = readAll(ctx, uri)
                    bytes to Plugins.inspect(bytes)
                }
            }
            r.onSuccess { pending = it }.onFailure { snackbars.error(res.getString(R.string.plugins_not_plugin, it.message.orEmpty())) }
        }
    }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> uri?.let(::take) }
    val choose = { pick.launch(arrayOf(Plugins.MIME, "application/octet-stream", "*/*")) }
    var taken by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(incoming) {
        if (incoming != null && !taken) {
            taken = true
            take(incoming)
        }
    }

    PageScaffold(
        stringResource(R.string.plugins_title),
        onBack,
        floatingActionButton = {
            if (!plugins.isNullOrEmpty()) {
                ExtendedFloatingActionButton(
                    onClick = {
                        view.haptic(Haptic.Tap)
                        choose()
                    },
                    icon = { Icon(Glyph.Add, null) },
                    text = { Text(stringResource(R.string.plugins_install_plugin)) },
                    modifier = Modifier.shadow(6.dp, androidx.compose.foundation.shape.RoundedCornerShape(16.dp), ambientColor = RaisedShade, spotColor = RaisedShade),
                    shape = androidx.compose.foundation.shape.RoundedCornerShape(16.dp),
                    containerColor = MaterialTheme.colorScheme.secondaryContainer,
                    contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                    elevation = FloatingActionButtonDefaults.elevation(0.dp, 0.dp, 0.dp, 0.dp)
                )
            }
        },
        bottom = 96.dp
    ) {
        val list = plugins ?: return@PageScaffold
        if (list.isEmpty()) {
            item(key = "empty") { Box(Modifier.enter(0)) { EmptyPlugins(choose) } }
        }
        list.forEachIndexed { i, p ->
            item(key = p.manifest.id) {
                val m = p.manifest
                val on = p.enabled && !p.resting
                val state = when {
                    p.resting -> stringResource(R.string.plugins_resting)
                    p.enabled -> stringResource(R.string.plugins_on)
                    else -> stringResource(R.string.plugins_off)
                }
                Box(Modifier.enter(i).padding(bottom = Segments.Gap)) {
                    SettingsRow(
                        shape = Segments.shape(i, list.size),
                        onClick = {
                            view.haptic(Haptic.Tap)
                            onOpen(m.id)
                        },
                        leading = { PluginTile(m, on, 40.dp) },
                        title = m.name,
                        summary = state,
                        interactionSource = remember { MutableInteractionSource() },
                    ) {
                        Icon(Glyph.ArrowRight, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            }
        }
    }

    pending?.let { (bytes, ins) ->
        PluginInstallSheet(
            ins,
            onInstall = { denied ->
                scope.launch {
                    val r = withContext(Dispatchers.IO) { runCatching { Plugins.install(bytes, denied) } }
                    pending = null
                    r.onSuccess {
                        reload()
                        onOpen(it.manifest.id)
                    }.onFailure { snackbars.error(res.getString(R.string.plugins_install_failed, it.message.orEmpty())) }
                }
            },
            onDismiss = { pending = null },
        )
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun EmptyPlugins(onPick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().padding(top = 96.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(112.dp).clip(MaterialShapes.Cookie9Sided.toShape()).background(c.secondaryContainer), contentAlignment = Alignment.Center) {
            Icon(Glyph.Extension, null, tint = c.primary, modifier = Modifier.size(52.dp))
        }
        Spacer(Modifier.height(24.dp))
        Text(stringResource(R.string.plugins_empty), style = MaterialTheme.typography.titleLarge, color = c.onSurface)
        Spacer(Modifier.height(8.dp))
        Text(stringResource(R.string.plugins_empty_text), style = PageType.rowSummary, color = c.onSurfaceVariant, textAlign = TextAlign.Center)
        Spacer(Modifier.height(24.dp))
        PillButton(stringResource(R.string.plugins_pick), onPick, leading = { Icon(Glyph.Download, null, Modifier.size(20.dp)) })
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun PluginInstallSheet(ins: Plugins.Inspect, onInstall: (List<String>) -> Unit, onDismiss: () -> Unit) {
    val m = ins.manifest
    val c = MaterialTheme.colorScheme
    val res = LocalResources.current
    val asked = remember(ins) { if (ins.installed != null) ins.newDangerous else ins.dangerous }
    val granted = remember(ins) { mutableStateMapOf<String, Boolean>() }
    AppSheet(
        stringResource(if (ins.installed != null) R.string.plugins_update_title else R.string.plugins_install_title),
        onDismiss,
        footer = {
            Row(Modifier.padding(horizontal = 20.dp, vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PillButton(stringResource(R.string.plugins_cancel), onDismiss, Modifier.weight(1f), accent = false)
                PillButton(
                    stringResource(if (ins.installed != null) R.string.plugins_update else R.string.plugins_install),
                    { onInstall(asked.filter { granted[it] != true }) },
                    Modifier.weight(1f),
                )
            }
        },
    ) {
        Column(Modifier.padding(horizontal = 16.dp).padding(bottom = 8.dp).verticalScroll(rememberScrollState())) {
            val version = ins.installed?.let { "$it → ${m.version}" } ?: versionLine(m)
            PluginHead(m, version, true, 64.dp, MaterialTheme.typography.headlineSmall)
            if (m.description.isNotEmpty()) {
                Text(m.description, style = PageType.rowSummary, color = c.onSurfaceVariant, modifier = Modifier.padding(horizontal = 4.dp).padding(top = 12.dp))
            }
            if (ins.conflicts.isNotEmpty()) {
                NoticeBlock(Glyph.Warning, stringResource(R.string.plugins_conflict, ins.conflicts.joinToString(", ")), Modifier.padding(top = 16.dp), error = true)
            }
            val access = asked.map { key -> Item(dangerGlyph(key), MaterialShapes.Cookie7Sided, dangerTitle(res, key, m), dangerText(res, key), granted[key] == true) { granted[key] = granted[key] != true } } +
                listOfNotNull(
                    m.hosts.takeIf { it.isNotEmpty() }?.let { Item(Glyph.Link, MaterialShapes.Cookie6Sided, stringResource(R.string.plugins_more_hosts), it.joinToString(", "), onClick = null) },
                    if (m.storage) Item(Glyph.Data, MaterialShapes.Cookie6Sided, stringResource(R.string.plugins_storage), stringResource(R.string.plugins_storage_text), onClick = null) else null,
                )
            if (access.isNotEmpty()) {
                Header(stringResource(R.string.plugins_permissions))
                Group(access)
            }
            Text(sizeLine(ins.size, ins.sha256), style = MaterialTheme.typography.labelSmall, color = c.outline, modifier = Modifier.padding(horizontal = 4.dp, vertical = 8.dp))
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun PluginScreen(id: String, onBack: () -> Unit) {
    val ctx = LocalContext.current
    val res = LocalResources.current
    val view = LocalView.current
    val snackbars = LocalSnackbars.current
    val scope = rememberCoroutineScope()
    var info by remember { mutableStateOf<Plugins.Info?>(null) }
    var logs by remember { mutableStateOf<List<Plugins.LogLine>>(emptyList()) }
    var removing by remember { mutableStateOf(false) }
    var sheet by remember { mutableStateOf<String?>(null) }

    fun reload() {
        scope.launch {
            withContext(Dispatchers.IO) {
                runCatching { Plugins.list().firstOrNull { it.manifest.id == id } }.getOrNull() to runCatching { Plugins.logs(id) }.getOrDefault(emptyList())
            }.let { (i, l) ->
                info = i
                logs = l
            }
        }
    }
    fun change(f: () -> Plugins.Info) {
        scope.launch {
            withContext(Dispatchers.IO) { runCatching(f) }
                .onSuccess { info = it }
                .onFailure { snackbars.error(it.message.orEmpty()) }
        }
    }
    var sub by remember { mutableStateOf<dev.yzewe.rynet.data.Sub?>(null) }
    var refreshing by remember { mutableStateOf(false) }
    fun findSub() {
        scope.launch { sub = withContext(Dispatchers.IO) { runCatching { Subs.existing(ctx, Plugins.serversUrl(id)) }.getOrNull() } }
    }
    fun refreshServers() {
        if (refreshing) return
        refreshing = true
        scope.launch {
            val r = withContext(Dispatchers.IO) { runCatching { Subs.fetch(ctx, Plugins.serversUrl(id), Subs.existing(ctx, Plugins.serversUrl(id))?.id) } }
            refreshing = false
            r.onSuccess {
                sub = it
                snackbars.notice(res.getString(R.string.plugins_servers_ready))
            }.onFailure { snackbars.error(it.message.orEmpty()) }
            reload()
        }
    }
    LifecycleResumeEffect(id) {
        reload()
        findSub()
        onPauseOrDispose {}
    }
    var autoTried by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(info?.manifest?.id) {
        val i = info ?: return@LaunchedEffect
        if (autoTried || !i.manifest.servers || !i.enabled || i.manifest.global.any { it.required }) return@LaunchedEffect
        autoTried = true
        val existing = withContext(Dispatchers.IO) { runCatching { Subs.existing(ctx, Plugins.serversUrl(id)) }.getOrNull() }
        if (existing == null) refreshServers()
    }

    val p = info
    PageScaffold(p?.manifest?.name ?: stringResource(R.string.plugins_plugin), onBack) {
        if (p == null) return@PageScaffold
        val m = p.manifest
        item(key = "enable") {
            Column(Modifier.enter(0)) {
                EnableBar(p.enabled) {
                    view.haptic(if (p.enabled) Haptic.ToggleOff else Haptic.ToggleOn)
                    change { Plugins.enable(id, !p.enabled) }
                }
                Reveal(p.resting) { NoticeBlock(Glyph.Warning, stringResource(R.string.plugins_resting_text), Modifier.padding(top = 8.dp), error = true) }
            }
        }
        if (m.global.isNotEmpty()) {
            item(key = "settings") {
                Column(Modifier.enter(1)) {
                    PluginForm(m.global, p.global, p.secrets) { values ->
                        scope.launch {
                            withContext(Dispatchers.IO) { runCatching { Plugins.setGlobal(id, values) } }
                                .onSuccess {
                                    info = it
                                    if (m.servers && it.enabled) refreshServers()
                                }
                                .onFailure { snackbars.error(it.message.orEmpty()) }
                        }
                    }
                }
            }
        }
        if (m.servers) {
            item(key = "servers") {
                Column(Modifier.enter(2)) {
                    Header(stringResource(R.string.plugins_servers))
                    val src = remember { MutableInteractionSource() }
                    SettingsRow(
                        shape = RoundedCornerShape(Segments.Outer),
                        onClick = { refreshServers() },
                        enabled = p.enabled && !refreshing,
                        leading = { RowIcon(Glyph.Servers, src) },
                        title = stringResource(if (sub == null) R.string.plugins_get_servers else R.string.plugins_refresh_servers),
                        summary = sub?.info?.let { i -> listOfNotNull(i.title, i.expire.takeIf { it > 0 }?.let { res.getString(R.string.plugins_until, expiryDate(it)) }).joinToString(" · ").ifEmpty { null } },
                        interactionSource = src,
                    ) {
                        if (refreshing) LoadingIndicator(Modifier.size(24.dp)) else Icon(Glyph.Refresh, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            }
        }
        item(key = "activity") {
            Column(Modifier.enter(3)) {
                Header(stringResource(R.string.plugins_activity))
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Segments.Gap)) {
                    PluginStat(Glyph.Swap, stringResource(R.string.plugins_connections), p.connections.toString(), Segments.row(0, 3), Modifier.weight(1f))
                    PluginStat(Glyph.Warning, stringResource(R.string.plugins_failures), p.failures.toString(), Segments.row(1, 3), Modifier.weight(1f), alert = p.failures > 0)
                    PluginStat(Glyph.Bug, stringResource(R.string.plugins_crashes), p.traps.toString(), Segments.row(2, 3), Modifier.weight(1f), alert = p.traps > 0)
                }
                if (p.lastError.isNotEmpty()) {
                    Text(p.lastError, style = PageType.rowSummary, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(start = 8.dp, top = 8.dp))
                }
            }
        }
        item(key = "about") {
            Column(Modifier.enter(4).padding(top = 16.dp)) {
                Group(
                    listOf(
                        Item(
                            Glyph.Info, MaterialShapes.Cookie6Sided, stringResource(R.string.plugins_about),
                            if (logs.isEmpty()) null else pluralStringResource(R.plurals.plugins_log_count, logs.size, logs.size)
                        ) { sheet = "about" },
                    ),
                )
                Spacer(Modifier.height(8.dp))
                PillButton(
                    stringResource(R.string.plugins_remove),
                    { removing = true },
                    Modifier.fillMaxWidth(),
                    container = MaterialTheme.colorScheme.card,
                    contentColor = MaterialTheme.colorScheme.error,
                    leading = { Icon(Glyph.Delete, null, Modifier.size(20.dp)) }
                )
                Text(
                    stringResource(R.string.plugins_version_line, versionLine(m)),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.outline,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth().padding(top = 16.dp)
                )
            }
        }
    }
    if (p != null && sheet == "about") {
        AboutSheet(
            p,
            logs,
            onToggle = { key, on -> change { Plugins.deny(id, if (on) p.denied - key else p.denied + key) } },
            onClear = {
                scope.launch {
                    withContext(Dispatchers.IO) { runCatching { Plugins.clearLogs(id) } }
                    reload()
                }
            }
        ) { sheet = null }
    }
    if (removing && p != null) {
        DeleteDialog(
            stringResource(R.string.plugins_remove_title, p.manifest.name),
            stringResource(if (p.manifest.servers) R.string.plugins_remove_text_servers else R.string.plugins_remove_text),
            stringResource(R.string.plugins_remove_confirm),
            onConfirm = {
                scope.launch {
                    withContext(Dispatchers.IO) { runCatching { Plugins.remove(id); Subs.existing(ctx, Plugins.serversUrl(id))?.let { Subs.remove(ctx, it.id) } } }.onSuccess { onBack() }.onFailure { snackbars.error(it.message.orEmpty()) }
                }
            },
            onDismiss = { removing = false },
            dismissText = stringResource(R.string.plugins_keep),
        )
    }
}

@Composable
private fun EnableBar(on: Boolean, onToggle: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val bg by animateColorAsState(if (on) c.primaryContainer else c.card, Springs.effects(), label = "enableBg")
    val fg by animateColorAsState(if (on) c.onPrimaryContainer else c.onSurface, Springs.effects(), label = "enableFg")
    val src = remember { MutableInteractionSource() }
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 72.dp)
            .clip(RoundedCornerShape(36.dp))
            .background(bg)
            .remoteFocus(src, RoundedCornerShape(36.dp), inward = true)
            .toggleable(on, src, ripple(), role = Role.Switch) { onToggle() }
            .padding(start = 24.dp, end = 20.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(stringResource(if (on) R.string.plugins_on else R.string.plugins_off), style = MaterialTheme.typography.titleLarge, color = fg, modifier = Modifier.weight(1f))
        Switch(checked = on, onCheckedChange = null)
    }
}

@Composable
private fun PluginStat(icon: ImageVector, label: String, value: String, shape: androidx.compose.ui.graphics.Shape, modifier: Modifier, alert: Boolean = false) {
    val c = MaterialTheme.colorScheme
    Column(modifier.clip(shape).background(c.card).padding(horizontal = 14.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, tint = if (alert) c.error else c.primary, modifier = Modifier.size(16.dp))
            Spacer(Modifier.width(4.dp))
            Text(label, style = MaterialTheme.typography.labelMedium, color = c.onSurfaceVariant, maxLines = 1)
        }
        Text(value, style = MaterialTheme.typography.titleLargeEmphasized, color = if (alert) c.error else c.onSurface, maxLines = 1)
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun AboutSheet(p: Plugins.Info, logs: List<Plugins.LogLine>, onToggle: (String, Boolean) -> Unit, onClear: () -> Unit, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    val res = LocalResources.current
    val clipboard = LocalClipboardManager.current
    val m = p.manifest
    var copied by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(copied) {
        if (copied != null) {
            delay(1400)
            copied = null
        }
    }
    fun copy(key: String, text: String) {
        clipboard.setText(AnnotatedString(text))
        copied = key
    }
    val done = stringResource(R.string.plugins_copied)
    AppSheet(m.name, onDismiss) {
        Column(Modifier.padding(horizontal = 16.dp).padding(bottom = 16.dp).verticalScroll(rememberScrollState())) {
            if (m.description.isNotEmpty()) {
                Text(m.description, style = PageType.rowSummary, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(horizontal = 4.dp).padding(bottom = 8.dp))
            }
            if (p.dangerous.isNotEmpty()) {
                Header(stringResource(R.string.plugins_permissions))
                Group(
                    p.dangerous.map { key ->
                        val on = key !in p.denied
                        Item(dangerGlyph(key), MaterialShapes.Cookie7Sided, dangerTitle(res, key, m), dangerText(res, key), on) { onToggle(key, !on) }
                    }
                )
            }
            Header(stringResource(R.string.plugins_log))
            Group(
                listOfNotNull(
                    if (logs.isNotEmpty()) Item(Glyph.Delete, MaterialShapes.Cookie6Sided, stringResource(R.string.plugins_log_clear), null, action = true, onClick = onClear) else null
                ),
                top = { GroupCard { LogText(logs) } }
            )
            Header(stringResource(R.string.plugins_details))
            Group(
                listOfNotNull(
                    Item(Glyph.Code, MaterialShapes.Cookie6Sided, stringResource(R.string.plugins_version), versionLine(m), onClick = null),
                    m.homepage.takeIf { it.isNotEmpty() }?.let { url ->
                        Item(Glyph.Link, MaterialShapes.Cookie6Sided, stringResource(R.string.plugins_website), url) { runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, url.toUri())) } }
                    },
                    Item(Glyph.Copy, MaterialShapes.Cookie6Sided, "ID", if (copied == "id") done else m.id, action = true) { copy("id", m.id) },
                    Item(Glyph.Lock, MaterialShapes.Cookie6Sided, "SHA-256", if (copied == "sha") done else sizeLine(p.size, p.sha256), action = true) { copy("sha", p.sha256) },
                    m.hosts.takeIf { it.isNotEmpty() }?.let { Item(Glyph.Globe, MaterialShapes.Cookie6Sided, stringResource(R.string.plugins_more_hosts), it.joinToString(", "), onClick = null) },
                    if (m.storage) Item(Glyph.Data, MaterialShapes.Cookie6Sided, stringResource(R.string.plugins_storage), stringResource(R.string.plugins_storage_text), onClick = null) else null,
                )
            )
        }
    }
}

@Composable
private fun LogText(logs: List<Plugins.LogLine>) {
    val c = MaterialTheme.colorScheme
    val fmt = remember { DateFormat.getTimeInstance(DateFormat.MEDIUM) }
    if (logs.isEmpty()) {
        Text(stringResource(R.string.plugins_log_empty), style = PageType.rowSummary, color = c.onSurfaceVariant, modifier = Modifier.padding(16.dp))
        return
    }
    val text = buildAnnotatedString {
        logs.takeLast(100).asReversed().forEachIndexed { i, l ->
            if (i > 0) append('\n')
            withStyle(SpanStyle(color = c.onSurfaceVariant)) { append(fmt.format(Date(l.time))) }
            append("  ")
            withStyle(SpanStyle(color = if (l.level == 1) c.error else c.onSurface)) { append(l.message) }
        }
    }
    Text(text, style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace), modifier = Modifier.padding(16.dp))
}

private fun fieldGlyph(f: Plugins.Field): ImageVector = when (f.icon) {
    "key", "lock" -> Glyph.Lock
    "shield" -> Glyph.Shield
    "globe" -> Glyph.Globe
    "route" -> Glyph.Route
    "list" -> Glyph.List
    "link" -> Glyph.Link
    "server", "servers" -> Glyph.Servers
    "data" -> Glyph.Data
    "battery" -> Glyph.Battery
    "lan" -> Glyph.Lan
    "swap" -> Glyph.Swap
    "pulse" -> Glyph.Pulse
    "code" -> Glyph.Code
    else -> when (f.type) {
        "secret" -> Glyph.Lock
        "host" -> Glyph.Globe
        "port" -> Glyph.Route
        "choice", "chips" -> Glyph.List
        else -> Glyph.Code
    }
}

private fun fieldValue(f: Plugins.Field, current: JSONObject): String {
    val v = current.opt(f.key) ?: f.default
    return when (v) {
        null, JSONObject.NULL -> ""
        is JSONArray -> (0 until v.length()).joinToString("\n") { v.optString(it) }
        else -> v.toString()
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PluginForm(fields: List<Plugins.Field>, current: JSONObject, secrets: List<String> = emptyList(), onSave: (JSONObject) -> Unit) {
    val texts = remember(fields, current) {
        mutableStateMapOf<String, String>().apply { fields.filter { it.type != "bool" && it.type != "section" }.forEach { put(it.key, fieldValue(it, current)) } }
    }
    val flags = remember(fields, current) {
        mutableStateMapOf<String, Boolean>().apply { fields.filter { it.type == "bool" }.forEach { f -> put(f.key, current.optBoolean(f.key, f.default as? Boolean ?: false)) } }
    }
    var editing by remember { mutableStateOf<Plugins.Field?>(null) }
    val notSet = stringResource(R.string.plugins_not_set)
    val saved = stringResource(R.string.plugins_saved)

    fun commit() {
        val o = JSONObject()
        fields.forEach { f ->
            val t = texts[f.key].orEmpty().trim()
            when (f.type) {
                "section" -> {}
                "bool" -> o.put(f.key, flags[f.key] == true)
                "int", "port" -> t.toLongOrNull()?.let { o.put(f.key, it) }
                "list" -> o.put(f.key, JSONArray(t.lines().map(String::trim).filter(String::isNotEmpty)))
                else -> if (t.isNotEmpty()) o.put(f.key, t)
            }
        }
        onSave(o)
    }

    fun visible(f: Plugins.Field): Boolean {
        val cond = f.showIf ?: return true
        val want = cond.second
        return when (want) {
            is Boolean -> flags[cond.first] == want
            null -> flags[cond.first] == true || texts[cond.first].orEmpty().isNotEmpty()
            else -> texts[cond.first] == want.toString()
        }
    }

    fun slider(f: Plugins.Field): List<Long>? {
        val lo = f.min ?: return null
        val hi = f.max ?: return null
        return if (f.type == "int" && hi > lo && hi - lo <= 100) (lo..hi).toList() else null
    }

    fun summary(f: Plugins.Field): String {
        val t = texts[f.key].orEmpty()
        return when {
            f.type == "secret" -> if (t.isNotEmpty() || f.key in secrets) saved else notSet
            t.isEmpty() -> f.placeholder.ifEmpty { notSet }
            f.type == "list" -> t.lines().filter { it.isNotBlank() }.joinToString(", ")
            else -> t
        }
    }

    @Composable
    fun FieldRow(f: Plugins.Field) {
        when (f.type) {
            "bool" -> SettingRow(Item(fieldGlyph(f), MaterialShapes.Cookie6Sided, f.label, f.help.ifEmpty { null }, flags[f.key] == true) {
                flags[f.key] = flags[f.key] != true
                commit()
            })

            "choice" -> DropdownRow(
                fieldGlyph(f),
                f.label,
                f.choices.map { it.first },
                texts[f.key].orEmpty(),
                label = { v -> f.choices.firstOrNull { it.first == v }?.second ?: v }
            ) {
                texts[f.key] = it
                commit()
            }

            else -> SettingRow(Item(fieldGlyph(f), MaterialShapes.Cookie6Sided, f.label + if (f.required) " *" else "", summary(f), action = true) { editing = f })
        }
    }

    @Composable
    fun Rows(list: List<Plugins.Field>) {
        val shown = list.filter(::visible)
        if (shown.isEmpty()) return
        Column(Modifier.fillMaxWidth().padding(bottom = Segments.Gap).clip(RoundedCornerShape(Segments.Outer))) {
            shown.forEachIndexed { i, f ->
                if (i > 0) SegmentDivider()
                FieldRow(f)
            }
        }
    }

    @Composable
    fun Blocks(list: List<Plugins.Field>) {
        val run = mutableListOf<Plugins.Field>()
        @Composable
        fun flush() {
            if (run.isNotEmpty()) Rows(run.toList())
            run.clear()
        }
        list.forEach { f ->
            val steps = slider(f)
            when {
                f.type == "section" -> {
                    flush()
                    Header(f.label)
                }

                f.type == "chips" && visible(f) -> {
                    flush()
                    ChoiceBlock(
                        f.label,
                        f.choices.map { it.first },
                        texts[f.key].orEmpty(),
                        { v -> f.choices.firstOrNull { it.first == v }?.second ?: v }
                    ) {
                        texts[f.key] = it
                        commit()
                    }
                }

                steps != null && visible(f) -> {
                    flush()
                    StepBlock(f.label, steps, texts[f.key]?.toLongOrNull() ?: steps.first(), { it.toString() }) {
                        texts[f.key] = it.toString()
                        commit()
                    }
                }

                f.type != "chips" && steps == null -> run += f
            }
        }
        flush()
    }

    if (fields.firstOrNull { !it.advanced }?.type !in setOf("section", "chips") && fields.any { !it.advanced }) Header(stringResource(R.string.plugins_settings))
    Blocks(fields.filter { !it.advanced })
    if (fields.any { it.advanced }) {
        Header(stringResource(R.string.plugins_advanced))
        Blocks(fields.filter { it.advanced })
    }
    editing?.let { f ->
        FieldDialog(f, if (f.type == "secret") "" else texts[f.key].orEmpty(), onDismiss = { editing = null }) {
            texts[f.key] = it
            editing = null
            commit()
        }
    }
}

@Composable
private fun FieldDialog(f: Plugins.Field, initial: String, onDismiss: () -> Unit, onConfirm: (String) -> Unit) {
    var value by rememberSaveable(f.key) { mutableStateOf(initial) }
    val multi = f.type in setOf("multiline", "list")
    val number = f.type in setOf("int", "port")
    val ok = !number || value.isBlank() || value.trim().toLongOrNull()?.let { n -> (f.min == null || n >= f.min) && (f.max == null || n <= f.max) } == true
    androidx.compose.material3.AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(fieldGlyph(f), null) },
        title = { Text(f.label) },
        text = {
            Column {
                androidx.compose.material3.OutlinedTextField(
                    value = value,
                    onValueChange = { value = it },
                    placeholder = f.placeholder.ifEmpty { null }?.let { { Text(it) } },
                    supportingText = listOfNotNull(f.help.ifEmpty { null }, if (f.type == "list") stringResource(R.string.plugins_one_per_line) else null).joinToString(" · ").ifEmpty { null }?.let { { Text(it) } },
                    isError = !ok,
                    singleLine = !multi,
                    minLines = if (multi) 3 else 1,
                    visualTransformation = if (f.type == "secret") PasswordVisualTransformation() else VisualTransformation.None,
                    keyboardOptions = KeyboardOptions(keyboardType = if (number) KeyboardType.Number else KeyboardType.Text),
                    textStyle = MaterialTheme.typography.bodyLarge.copy(fontFamily = if (f.type == "secret" || f.type == "host") FontFamily.Monospace else FontFamily.Default),
                    shape = MaterialTheme.shapes.large,
                    modifier = Modifier.fillMaxWidth().remoteField(MaterialTheme.shapes.large)
                )
            }
        },
        confirmButton = { androidx.compose.material3.TextButton(onClick = { onConfirm(value) }, enabled = ok) { Text(stringResource(R.string.plugins_save)) } },
        dismissButton = { androidx.compose.material3.TextButton(onClick = onDismiss) { Text(stringResource(R.string.plugins_cancel)) } }
    )
}
