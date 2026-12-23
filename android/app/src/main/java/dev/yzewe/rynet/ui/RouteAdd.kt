@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import android.content.res.Resources
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Part
import dev.yzewe.rynet.data.Piece
import dev.yzewe.rynet.data.ReadyService
import dev.yzewe.rynet.data.Route
import dev.yzewe.rynet.data.Routes
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.What
import java.util.Locale
import org.json.JSONArray

private class Found(val key: String, val title: Int, val looks: List<Pair<Named, String?>>)

private const val APPS_MAX = 40
private const val CATEGORIES_MAX = 20

private fun ReadyService.with(apps: List<App>): List<Piece> = pieces + apps.filter { it.label.equals(title, true) }.map { Piece(Part.App, it.pkg) }

private fun Resources.find(query: String, apps: List<App>, categories: List<Pair<String, Int>>, labels: Map<String, String>): List<Found> {
    val q = query.trim()
    if (q.isEmpty()) return emptyList()
    val low = q.lowercase()
    fun row(p: Piece, note: String? = null) = look(p, labels) to note
    val many = Routes.split(q).takeIf { it.size > 1 }?.map(Routes::guess)?.takeIf { null !in it }
    fun <T> List<T>.best(name: (T) -> String): List<T> = sortedBy { n -> name(n).lowercase().let { if (it == low) 0 else if (it.startsWith(low)) 1 else 2 } }
    val services = ReadyService.entries.filter { it.title.contains(q, true) || low in it.key || low in it.category || it.host.contains(low) }
    val site = Routes.domain(q)?.takeIf { '.' in it.trim('.') && Routes.net(q) == null }
    val word = Routes.word(q)?.takeIf { site == null && Routes.net(q) == null && Routes.port(q) == null }
    val countries = if (low.length < 2) emptyList() else Locale.getISOCountries().filter { it.equals(low, true) || low.length > 2 && country(it).contains(low, true) }.map { Piece(Part.Net, Routes.GEOIP + it.lowercase()) }
    val net = listOfNotNull(Routes.net(q)?.let { Piece(Part.Net, it) })
    val port = Routes.port(q)?.let { p -> if (':' in p) listOf(p) else listOf(p, "tcp:$p", "udp:$p") }.orEmpty().map { Piece(Part.Port, it) }
    val name = low.removePrefix(Routes.GEOSITE).substringBefore('@')
    val exact = Routes.category(low.removePrefix(Routes.GEOSITE))?.takeIf { low.startsWith(Routes.GEOSITE) }
    return listOf(
        Found("list", R.string.routes_found_list, listOfNotNull(many?.filterNotNull()?.takeIf { it.isNotEmpty() }?.let { Named(it.joinToString(", ") { p -> look(p, labels).name }, it, Glyph.List) to getQuantityString(R.plurals.rules_entries, it.size, it.size) })),
        Found("services", R.string.routes_found_services, services.best { it.title }.map { s -> Named(s.title, s.with(apps), service = s) to null }),
        Found("apps", R.string.rules_apps, apps.filter { it.label.contains(q, true) || it.pkg.contains(low) }.sortedBy { it.system }.best { it.label }.take(APPS_MAX).map { row(Piece(Part.App, it.pkg), it.pkg.takeIf { _ -> it.system }) }),
        Found("sites", R.string.rules_sites, listOfNotNull(site?.let { row(Piece(Part.Site, it), getString(R.string.routes_found_site_text)) }, word?.let { Named(getString(R.string.routes_found_word, it), listOf(Piece(Part.Word, it)), Glyph.Search) to null })),
        Found("ports", R.string.routes_found_ports, port.map { row(it) }),
        Found("nets", R.string.rules_networks, (net + countries).distinct().map { row(it) }),
        Found(
            "categories",
            R.string.rules_categories,
            (listOfNotNull(exact?.let { it to 0 }) + if (name.length < 2) emptyList() else categories.filter { name in it.first }.best { it.first.removePrefix("category-") })
                .distinctBy { it.first }.take(CATEGORIES_MAX).map { (n, count) -> row(Piece(Part.Category, n), if (count > 0) getQuantityString(R.plurals.rules_sites_n, count, count) else null) }
                .filter { (l, _) -> l.service == null }
        )
    ).filter { it.looks.isNotEmpty() }
}

@Composable
internal fun rememberFinder(settings: Settings, query: String, apps: List<App>, labels: Map<String, String>): List<Any> {
    val res = LocalResources.current
    val categories by rememberGeoNames(settings.geoSources, "geosite")
    return remember(query, apps, categories, labels, res) { res.find(query, apps, categories, labels) }
}

internal fun LazyListScope.finder(query: String, results: List<Any>, picked: What, onToggle: (List<Piece>) -> Unit) {
    if (query.isBlank()) return
    if (results.isEmpty()) {
        item(key = "nothing") {
            val c = MaterialTheme.colorScheme
            Column(Modifier.fillMaxWidth().padding(vertical = 40.dp, horizontal = 24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.routes_found_nothing), style = PageType.rowTitle, color = c.onSurface)
                Text(stringResource(R.string.routes_found_nothing_text), style = PageType.rowSummary, color = c.onSurfaceVariant, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
            }
        }
    }
    results.filterIsInstance<Found>().forEach { f ->
        item(key = "h:${f.key}") { Header(stringResource(f.title)) }
        itemsIndexed(f.looks, key = { _, (l, _) -> "${f.key}:${l.pieces[0].part.key}:${l.pieces[0].value}" }) { i, (look, note) -> PickLine(look, note, i, f.looks.size, picked, onToggle) }
    }
}

internal fun LazyListScope.appPicks(apps: List<App>, labels: Map<String, String>, picked: What, onToggle: (List<Piece>) -> Unit) {
    val shown = apps.filter { !it.system }
    if (shown.isEmpty()) return
    item(key = "h:installed") { Header(stringResource(R.string.rules_apps)) }
    itemsIndexed(shown, key = { _, a -> "installed:${a.pkg}" }) { i, a -> PickLine(Named(labels[a.pkg] ?: a.label, listOf(Piece(Part.App, a.pkg)), app = a.pkg), null, i, shown.size, picked, onToggle) }
}

@Composable
private fun PickLine(look: Named, note: String?, index: Int, count: Int, picked: What, onToggle: (List<Piece>) -> Unit) {
    val on = look.pieces in picked
    Line(index, count, { Mark(look, 40.dp) }, look.name, note, Modifier.semantics { toggleableState = ToggleableState(on) }, onClick = { onToggle(look.pieces) }) { Tick(on) }
}

@Composable
internal fun Tick(on: Boolean) {
    val c = MaterialTheme.colorScheme
    val bg by animateColorAsState(if (on) c.primary else c.secondaryContainer, Springs.effects(), label = "tickBg")
    val fg by animateColorAsState(if (on) c.onPrimary else c.onSecondaryContainer, Springs.effects(), label = "tickFg")
    Box(Modifier.size(28.dp).clip(CircleShape).background(bg), contentAlignment = Alignment.Center) { Icon(if (on) Glyph.Check else Glyph.Add, null, tint = fg, modifier = Modifier.size(18.dp)) }
}

private fun What.toggle(pieces: List<Piece>): What = if (pieces in this) this - pieces else this + pieces

private val RouteSaver = Saver<Route, String>({ Routes.toJson(listOf(it)).toString() }, { Routes.fromJson(JSONArray(it)).first() })

@Composable
fun RouteAddScreen(settings: Settings, onChange: (Settings) -> Unit, onText: () -> Unit, onGeo: () -> Unit, onBack: () -> Unit, scope: String? = null) {
    val apps = rememberApps()
    val labels = remember(apps) { apps.associate { it.pkg to it.label } }
    var query by rememberSaveable { mutableStateOf("") }
    var draft by rememberSaveable(stateSaver = RouteSaver) {
        mutableStateOf(Route(Routes.newId(), scope = listOfNotNull(scope?.let { dev.yzewe.rynet.data.Selection(it, "") })))
    }
    var where by rememberSaveable { mutableStateOf(false) }
    var link by rememberSaveable { mutableStateOf(false) }
    val results = rememberFinder(settings, query, apps, labels)
    val keyboard = LocalSoftwareKeyboardController.current
    val toggle: (List<Piece>) -> Unit = { pieces ->
        keyboard?.hide()
        draft = draft.copy(what = draft.what.toggle(pieces))
    }
    BackHandler(query.isNotEmpty()) { query = "" }
    PageScaffold(stringResource(R.string.routes_new_title), onBack = onBack, bottom = 128.dp, overlay = {
        Footer(draft, labels, onWhere = { where = true }) {
            onChange(settings.copy(routes = Routes.put(settings.routes, draft.copy(icon = Routes.icon(draft.what)))))
            onBack()
        }
    }) {
        item(key = "find") { FindField(query, stringResource(R.string.routes_find_hint)) { query = it } }
        if (query.isNotBlank()) {
            finder(query, results, draft.what, toggle)
            return@PageScaffold
        }
        item(key = "own") {
            Header(stringResource(R.string.routes_own))
            val c = MaterialTheme.colorScheme
            val rows = listOf<Triple<androidx.compose.ui.graphics.vector.ImageVector, Pair<Int, Int>, () -> Unit>>(
                Triple(Glyph.Link, R.string.routes_own_link to R.string.routes_own_link_text) { link = true },
                Triple(Glyph.Data, R.string.rules_geo_files to R.string.rules_geo_files_summary, onGeo),
                Triple(Glyph.Code, R.string.routes_own_text to R.string.routes_own_text_text, onText)
            )
            rows.forEachIndexed { i, (icon, text, go) ->
                Line(i, rows.size, { Icon(icon, null, tint = c.onSurfaceVariant) }, stringResource(text.first), stringResource(text.second), onClick = go) { Icon(Glyph.ArrowRight, null, tint = c.onSurfaceVariant) }
            }
        }
        appPicks(apps, labels, draft.what, toggle)
    }
    if (link) {
        ImportRoute("", labels, onDismiss = { link = false }) {
            onChange(settings.copy(routes = Routes.put(settings.routes, it)))
            onBack()
        }
    }
    if (where) {
        WhereSheet(draft.action, draft.servers, { where = false }) { action, servers -> draft = draft.copy(action = action, servers = servers) }
    }
}

@Composable
private fun BoxScope.Footer(draft: Route, labels: Map<String, String>, onWhere: () -> Unit, onDone: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val spec = MaterialTheme.motionScheme.defaultSpatialSpec<androidx.compose.ui.unit.IntOffset>()
    AnimatedVisibility(
        draft.what.size > 0,
        Modifier.align(Alignment.BottomCenter),
        enter = slideInVertically(spec) { it } + fadeIn(),
        exit = slideOutVertically(spec) { it } + fadeOut()
    ) {
        val looks = rememberLooks(draft.what, labels)
        Row(
            Modifier.navigationBarsPadding().imePadding().padding(16.dp).widthIn(max = 608.dp).fillMaxWidth().raised(CircleShape).clip(CircleShape).background(c.surfaceContainerHighest).padding(8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(Modifier.padding(start = 8.dp)) { Stack(looks, 32.dp, c.surfaceContainerHighest) }
            Icon(Glyph.ArrowRight, null, tint = c.onSurfaceVariant, modifier = Modifier.padding(horizontal = 4.dp).size(20.dp))
            Box(Modifier.weight(1f)) { DestPill(rememberDest(draft.action, draft.servers), height = 44.dp, onClick = onWhere) }
            Spacer(Modifier.size(8.dp))
            CircleIconButton(Glyph.Check, stringResource(R.string.routes_save), onDone, accent = true, size = 48.dp)
        }
    }
}

@Composable
fun RoutePickScreen(id: String, except: Boolean, settings: Settings, onChange: (Settings) -> Unit, onBack: () -> Unit) {
    val route = settings.routes.firstOrNull { it.id == id } ?: return
    val apps = rememberApps()
    val labels = remember(apps) { apps.associate { it.pkg to it.label } }
    var query by rememberSaveable { mutableStateOf("") }
    val results = rememberFinder(settings, query, apps, labels)
    val picked = if (except) route.except else route.what
    val toggle: (List<Piece>) -> Unit = { pieces ->
        val new = picked.toggle(pieces)
        onChange(settings.copy(routes = Routes.put(settings.routes, if (except) route.copy(except = new) else route.copy(what = new))))
    }
    BackHandler(query.isNotEmpty()) { query = "" }
    PageScaffold(stringResource(if (except) R.string.routes_except_title else R.string.routes_what_title), onBack = onBack) {
        item(key = "find") { FindField(query, stringResource(R.string.routes_find_hint)) { query = it } }
        if (query.isNotBlank()) {
            finder(query, results, picked, toggle)
            return@PageScaffold
        }
        item(key = "services") {
            Header(stringResource(R.string.routes_found_services))
            val list = remember { ReadyService.entries.map { dev.yzewe.rynet.data.Service(it.key) } }
            val c = MaterialTheme.colorScheme
            val view = LocalView.current
            ServiceGrid(list) { s, cell ->
                val pieces = remember(s, apps) { s.ready!!.with(apps) }
                val on = pieces in picked
                ServiceChip(s, cell, container = if (on) c.primary else c.card, content = if (on) c.onPrimary else c.onSurface, dim = false, height = 48.dp, onClick = {
                    view.haptic(if (on) Haptic.ToggleOff else Haptic.ToggleOn)
                    toggle(pieces)
                }) {}
            }
        }
        appPicks(apps, labels, picked, toggle)
    }
}
