package dev.yzewe.rynet.ui

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.CoverSource
import dev.yzewe.rynet.data.Flow
import dev.yzewe.rynet.data.Part
import dev.yzewe.rynet.data.Piece
import dev.yzewe.rynet.data.Route
import dev.yzewe.rynet.data.Routes
import dev.yzewe.rynet.data.RuleAction
import dev.yzewe.rynet.data.RuleCover
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Status
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.Traffic
import dev.yzewe.rynet.data.VpnState
import dev.yzewe.rynet.data.What
import dev.yzewe.rynet.vpn.RynetService
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

private const val POLL_MS = 1500L
private const val APPS_MAX = 5
private const val INTO_MAX = 12

private fun browsers(ctx: Context): Set<String> {
    val open = Intent(Intent.ACTION_VIEW, Uri.parse("https://example.com")).addCategory(Intent.CATEGORY_BROWSABLE)
    return ctx.packageManager.queryIntentActivities(open, PackageManager.MATCH_ALL).mapTo(HashSet()) { it.activityInfo.packageName }
}

private class Verdict(val look: Named, val action: RuleAction, val servers: List<Selection>, val route: Route?, val rest: Boolean)

@Composable
fun TrafficScreen(settings: Settings, onChange: (Settings) -> Unit, onBack: () -> Unit, preview: List<Flow>? = null) {
    val ctx = LocalContext.current
    val res = LocalResources.current
    val apps = rememberApps()
    val labels = remember(apps) { apps.associate { it.pkg to it.label } + (ctx.packageName to ctx.getString(R.string.app_name)) }
    val sel = remember { Subs.active(ctx) }
    val now = remember(settings, sel) { settings.on(sel) }
    val servers = remember(now) { Routes.servers(now.routes).entries.associate { (list, tag) -> tag to list } }
    var flows by remember { mutableStateOf(preview) }
    var on by remember { mutableStateOf(preview != null) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    if (preview == null) {
        LaunchedEffect(lifecycle) {
            val web = withContext(Dispatchers.IO) { runCatching { browsers(ctx) }.getOrDefault(emptySet()) }
            lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
                while (true) {
                    on = VpnState.load(ctx).status == Status.On
                    flows = if (on) withContext(Dispatchers.IO) { runCatching { Traffic.group(Traffic.parse(RynetService.traffic(ctx)), web) }.getOrDefault(emptyList()) } else emptyList()
                    delay(POLL_MS)
                }
            }
        }
    }
    var query by rememberSaveable { mutableStateOf("") }
    var picked by remember { mutableStateOf<Verdict?>(null) }
    val checked by produceState(emptyList<Verdict>(), query, now, apps) { value = withContext(Dispatchers.IO) { check(ctx, now, sel, query, apps) { res.look(it, labels) } } }
    PageScaffold(stringResource(R.string.traffic_title), onBack = onBack) {
        item(key = "find") { FindField(query, stringResource(R.string.traffic_find), Modifier.padding(bottom = 12.dp)) { query = it } }
        if (query.isNotBlank()) {
            itemsIndexed(checked, key = { _, v -> v.look.pieces[0].value }) { i, v ->
                val by = if (v.route != null) res.title(v.route, res.looks(v.route.what, labels)) else null
                TrafficLine(v.look, if (by != null) stringResource(R.string.traffic_by, by) else if (v.rest) stringResource(R.string.traffic_by_rest) else stringResource(R.string.traffic_by_sub), v, i, checked.size) { picked = v }
            }
            if (checked.isEmpty()) item(key = "nothing") { Hint(stringResource(R.string.routes_found_nothing), stringResource(R.string.traffic_find_text)) }
            return@PageScaffold
        }
        val list = flows ?: return@PageScaffold
        if (list.isEmpty()) {
            item(key = "empty") { if (on) Hint(stringResource(R.string.traffic_empty), stringResource(R.string.traffic_empty_text)) else Hint(stringResource(R.string.traffic_off_title), stringResource(R.string.traffic_off_text)) }
        }
        itemsIndexed(list, key = { _, f -> "${f.app}|${f.host}|${f.to}" }) { i, f ->
            val piece = f.piece
            val look = piece?.let { res.look(it, labels) } ?: Named(f.host, emptyList())
            val server = servers[f.to]
            val action = if (server != null) RuleAction.Server else RuleAction.of(f.to) ?: RuleAction.Proxy
            val note = listOfNotNull(bytes(res, f.bytes).takeIf { f.bytes >= 1024 }, f.app.takeIf { it.isNotEmpty() && f.host.isNotEmpty() }?.let { labels[it] ?: it }).joinToString(" · ").ifEmpty { null }
            val v = Verdict(look, action, server.orEmpty(), null, false)
            TrafficLine(look, note, v, i, list.size, Modifier.animateItem()) { if (piece != null) picked = v }
        }
        if (now.directApps().isNotEmpty() && list.isNotEmpty()) {
            item(key = "direct") { Text(stringResource(R.string.traffic_direct_note), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = 4.dp, top = 12.dp)) }
        }
    }
    picked?.let { v -> SendSheet(v, settings, labels, { picked = null }, onChange) }
}

private fun check(ctx: Context, s: Settings, sel: Selection?, query: String, apps: List<App>, look: (Piece) -> Named): List<Verdict> {
    val q = query.trim()
    if (q.isEmpty()) return emptyList()
    val site = Routes.guess(q.substringAfter("://").substringBefore('/'))?.takeIf { it.part == Part.Site || it.part == Part.Net && !it.value.startsWith(Routes.GEOIP) }
    val pieces = listOfNotNull(site) + apps.filter { it.label.contains(q, true) }.sortedBy { it.system }.take(APPS_MAX).map { Piece(Part.App, it.pkg) }
    if (pieces.isEmpty()) return emptyList()
    val subscription = RuleCover.subscription(ctx, sel)
    val sources = RuleCover.of(s.routes) + RuleCover.of(s.routing, subscription)
    val found: Map<Piece, CoverSource> = runCatching { RuleCover.find(ctx, s.geoSources, pieces, sources) }.getOrDefault(emptyMap())
    val only = s.vpnOnlyApps()
    return pieces.map { p ->
        val by = found[p]
        when {
            p.part == Part.App && only.isNotEmpty() && p.value !in only -> Verdict(look(p), RuleAction.Direct, emptyList(), null, true)
            by == null -> Verdict(look(p), RuleCover.rest(s.routing, subscription), emptyList(), null, true)
            else -> Verdict(look(p), by.entry.action, by.route?.servers.orEmpty(), by.route, false)
        }
    }
}

@Composable
private fun TrafficLine(look: Named, note: String?, v: Verdict, index: Int, count: Int, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Line(index, count, { Mark(look, 40.dp) }, look.name, note, modifier, onClick = onClick) { DestPill(rememberDest(v.action, v.servers), Modifier.widthIn(max = 168.dp)) }
}

@Composable
private fun Hint(title: String, text: String) {
    val c = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().padding(vertical = 48.dp, horizontal = 24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(title, style = PageType.rowTitle, color = c.onSurface, textAlign = TextAlign.Center)
        Text(text, style = PageType.rowSummary, color = c.onSurfaceVariant, textAlign = TextAlign.Center)
    }
}

@Composable
private fun SendSheet(v: Verdict, settings: Settings, labels: Map<String, String>, onDismiss: () -> Unit, onChange: (Settings) -> Unit) {
    val res = LocalResources.current
    val old = remember { settings.routes.firstOrNull { it.what == What.of(v.look.pieces) && it.except.size == 0 && it.rows.isEmpty() } }
    var chosen by remember { mutableStateOf<Pair<RuleAction, List<Selection>>?>(null) }
    WhereSheet(v.action, v.servers, title = v.look.name, onDismiss = {
        chosen?.let { (action, servers) ->
            val route = (old ?: Route(Routes.newId(), icon = if (v.look.app != null) 4 else 1, what = What.of(v.look.pieces))).copy(action = action, servers = servers, enabled = true)
            onChange(settings.copy(routes = Routes.put(settings.routes, route)))
        }
        onDismiss()
    }, top = { close ->
        val into = settings.routes.filter { it.aims && v.look.pieces !in it.what }.take(INTO_MAX)
        if (into.isNotEmpty()) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.traffic_add_to), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    into.forEach { r ->
                        PlusChip(remember(r, labels) { res.title(r, res.looks(r.what, labels)) }, setIcon(r.icon)) {
                            onChange(settings.copy(routes = settings.routes.map { if (it.id == r.id) it.copy(what = it.what + v.look.pieces) else it }))
                            close()
                        }
                    }
                }
            }
        }
    }) { action, servers -> chosen = action to servers }
}
