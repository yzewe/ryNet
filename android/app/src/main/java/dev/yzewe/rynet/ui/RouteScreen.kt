package dev.yzewe.rynet.ui

import android.os.Build
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.CoverSource
import dev.yzewe.rynet.data.Part
import dev.yzewe.rynet.data.Piece
import dev.yzewe.rynet.data.Pings
import dev.yzewe.rynet.data.Route
import dev.yzewe.rynet.data.Routes
import dev.yzewe.rynet.data.RuleAction
import dev.yzewe.rynet.data.RuleCover
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.What
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private const val LOOKS_MAX = 30

@Composable
fun RouteScreen(id: String, settings: Settings, onChange: (Settings) -> Unit, onPick: (String, Boolean) -> Unit, onText: (String) -> Unit, onBack: () -> Unit) {
    val route = settings.routes.firstOrNull { it.id == id } ?: return
    val ctx = LocalContext.current
    val res = LocalResources.current
    val c = MaterialTheme.colorScheme
    val apps = rememberApps()
    val labels = remember(apps) { apps.associate { it.pkg to it.label } }
    val looks = rememberLooks(route.what, labels)
    val subs = remember { Subs.list(ctx) }
    var where by rememberSaveable { mutableStateOf(false) }
    var scope by rememberSaveable { mutableStateOf(false) }
    var sharing by rememberSaveable { mutableStateOf(false) }
    var deleting by rememberSaveable { mutableStateOf(false) }
    fun save(r: Route) = onChange(settings.copy(routes = Routes.put(settings.routes, r)))
    var servers by remember(route.servers) { mutableStateOf(route.servers) }
    val list = rememberLazyListState()
    val keys = servers.map { "to:${it.sub}:${it.profile}" }
    val order = rememberReorder(list, keys, { from, to -> servers = servers.moved(from, to) }) { save(route.copy(servers = servers)) }
    PageScaffold(
        stringResource(R.string.routes_new),
        onBack = onBack,
        list = list,
        actions = {
            if (!route.empty) CircleIconButton(Glyph.Share, stringResource(R.string.rules_share), { sharing = true }, size = 48.dp, raised = true)
            CircleIconButton(Glyph.Delete, stringResource(R.string.rules_delete), { deleting = true }, size = 48.dp, raised = true)
        }
    ) {
        item(key = "look") {
            LookCard(route.name, route.icon, SET_ICONS.size, { save(route.copy(name = it.take(Routes.MAX_NAME))) }, { save(route.copy(icon = it)) }, c.card, remember(route, looks) { res.title(route.copy(name = ""), looks) }) { i, tint, size -> Icon(setIcon(i), null, tint = tint, modifier = Modifier.size(size)) }
        }
        if (!route.enabled) {
            item(key = "off") {
                Line(0, 1, { Icon(Glyph.Power, null, tint = c.onSurfaceVariant) }, stringResource(R.string.routes_off), null, Modifier.padding(top = 8.dp), onClick = { save(route.copy(enabled = true)) }) { Switch(false, null) }
            }
        }
        item(key = "what") {
            Header(stringResource(R.string.routes_what))
            Pieces(looks, onRemove = { save(route.copy(what = route.what - it.pieces)) }, c.card) {
                if (route.rows.isNotEmpty()) PlusChip(stringResource(R.string.routes_text_lines, pluralStringResource(R.plurals.rules_lines, route.rows.size, route.rows.size)), Glyph.Code) { onText(id) }
                PlusChip(stringResource(R.string.rules_add)) { onPick(id, false) }
            }
            Notes(settings, route, labels)
        }
        item(key = "except") {
            Header(stringResource(R.string.routes_except))
            Pieces(rememberLooks(route.except, labels), onRemove = { save(route.copy(except = route.except - it.pieces)) }, c.card) { PlusChip(stringResource(R.string.rules_add)) { onPick(id, true) } }
        }
        if (subs.isNotEmpty()) {
            item(key = "scope") {
                Header(stringResource(R.string.routes_for))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    PlusChip(stringResource(R.string.routes_for_all), if (route.scope.isEmpty()) Glyph.Check else Glyph.Globe, on = route.scope.isEmpty()) { save(route.copy(scope = emptyList())) }
                    val dests = rememberServerDests(route.scope)
                    route.scope.forEachIndexed { i, s ->
                        val name = if (s.profile.isEmpty()) subs.firstOrNull { it.id == s.sub }?.title.orEmpty() else dests[i].name
                        PlusChip(name, Glyph.Check, on = true) { save(route.copy(scope = route.scope - s)) }
                    }
                    subs.filter { s -> subs.size > 1 && route.scope.none { it.sub == s.id } }.forEach { s -> PlusChip(s.title) { save(route.copy(scope = route.scope + Selection(s.id, ""))) } }
                    PlusChip(stringResource(R.string.routes_for_servers), Glyph.Servers) { scope = true }
                }
            }
        }
        if (route.aims) {
            item(key = "to") { Header(stringResource(R.string.routes_where)) }
            if (route.action == RuleAction.Server) {
                itemsIndexed(servers, key = { _, s -> "to:${s.sub}:${s.profile}" }) { i, s ->
                    val key = "to:${s.sub}:${s.profile}"
                    Box(order.row(key, Modifier.animateItem())) {
                        ServerRow(s, i, servers.size, subs.firstOrNull { it.id == s.sub }?.title.takeIf { subs.size > 1 }, order.handle(key), order.held == key) { step -> save(route.copy(servers = servers.moved(i, i + step))) }
                    }
                }
            } else {
                item(key = "to:one") {
                    val d = rememberDest(route.action, emptyList())
                    Line(0, 1, { DestIcon(d, 36.dp) }, d.name, onClick = { where = true }) { Icon(Glyph.ExpandMore, null, tint = c.onSurfaceVariant) }
                }
            }
            item(key = "to:end") {
                Column {
                    val apps = route.what.of(Part.App).isNotEmpty()
                    if (route.action == RuleAction.Server) Box(Modifier.padding(top = 8.dp)) { PlusChip(stringResource(R.string.routes_where_change), Glyph.Edit) { where = true } }
                    if (servers.size > 1) Note(stringResource(R.string.routes_where_order_text))
                    if (route.action == RuleAction.Direct && apps && route.except.size == 0) Note(stringResource(R.string.routes_direct_apps))
                    if (route.action != RuleAction.Direct && apps && Build.VERSION.SDK_INT < 29) Note(stringResource(R.string.rules_apps_direct_only), error = true)
                }
            }
        }
    }
    if (where) WhereSheet(route.action, route.servers, { where = false }) { action, to -> save(route.copy(action = action, servers = to)) }
    if (scope) ScopeSheet(route.scope, { scope = false }) { save(route.copy(scope = it)) }
    if (sharing) ShareRouteSheet(route, labels) { sharing = false }
    if (deleting) {
        DeleteDialog(stringResource(R.string.routes_delete), res.title(route, looks), stringResource(R.string.rules_delete), {
            onChange(settings.copy(routes = settings.routes - route))
            onBack()
        }, { deleting = false })
    }
}

@Composable
private fun Note(text: String, error: Boolean = false) {
    val c = MaterialTheme.colorScheme
    Text(text, style = MaterialTheme.typography.bodySmall, color = if (error) c.error else c.onSurfaceVariant, modifier = Modifier.padding(start = 4.dp, top = 10.dp))
}

@Composable
internal fun Pieces(looks: List<Named>, onRemove: ((Named) -> Unit)?, container: Color = MaterialTheme.colorScheme.inner, end: @Composable () -> Unit) {
    var all by rememberSaveable { mutableStateOf(false) }
    val shown = if (all) looks else looks.take(LOOKS_MAX)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        shown.forEach { l -> PieceChip(l, container, onRemove?.let { f -> { f(l) } }) }
        if (shown.size < looks.size) PlusChip(stringResource(R.string.rules_more_count, looks.size - shown.size), Glyph.ExpandMore) { all = true }
        end()
    }
}

@Composable
private fun ServerRow(s: Selection, index: Int, count: Int, sub: String?, handle: Modifier, held: Boolean, onStep: (Int) -> Unit) {
    val ctx = LocalContext.current
    val c = MaterialTheme.colorScheme
    val d = rememberServerDests(listOf(s)).first()
    val ping by produceState<Int?>(null, s) { value = withContext(Dispatchers.IO) { Pings.forSub(ctx, s.sub).results[s.profile] }?.takeIf { it >= 0 } }
    val note = listOfNotNull(sub, if (d.gone) stringResource(R.string.routes_where_gone) else ping?.let { stringResource(R.string.auto_ms, it) }).joinToString(" · ").ifEmpty { null }
    var grabbed by remember { mutableStateOf(false) }
    Line(
        if (held) 0 else index,
        if (held) 1 else count,
        {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (count > 1) Text("${index + 1}", style = PageType.rowTitle, color = c.onSurfaceVariant, modifier = Modifier.width(20.dp))
                DestIcon(d, 36.dp)
            }
        },
        d.name,
        note,
        error = d.gone,
        container = if (held || grabbed) c.surfaceContainerHighest else c.card
    ) { if (count > 1) Handle(handle, grabbed, { grabbed = it }, index > 0, index < count - 1, onStep) }
}

@Composable
private fun Notes(settings: Settings, route: Route, labels: Map<String, String>) {
    val ctx = LocalContext.current
    val res = LocalResources.current
    val above = remember(settings.routes, route.id) { settings.routes.takeWhile { it.id != route.id }.filter { r -> r.enabled && (r.action != route.action || r.servers != route.servers) && (r.scope.isEmpty() || route.scope.isEmpty() || r.scope.any { a -> route.scope.any { it.sub == a.sub } }) } }
    val found by produceState(emptyMap<Piece, CoverSource>(), settings.geoSources, above, route.what) {
        value = if (above.isEmpty() || !route.enabled) emptyMap() else withContext(Dispatchers.IO) { runCatching { RuleCover.find(ctx, settings.geoSources, route.what.pieces, RuleCover.of(above)) }.getOrDefault(emptyMap()) }
    }
    found.entries.groupBy { it.value.route }.entries.take(3).forEach { (r, all) ->
        if (r == null) return@forEach
        val looks = res.looks(What.of(all.map { it.key }), labels)
        Text(
            stringResource(R.string.routes_warn_first, looks.take(2).joinToString(", ") { it.name } + if (looks.size > 2) " +${looks.size - 2}" else "", res.title(r, res.looks(r.what, labels))),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.tertiary,
            modifier = Modifier.padding(start = 4.dp, top = 12.dp)
        )
    }
}
