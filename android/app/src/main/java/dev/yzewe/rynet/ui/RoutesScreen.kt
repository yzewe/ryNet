package dev.yzewe.rynet.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenuPopup
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuDefaults
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.ModeRules
import dev.yzewe.rynet.data.Route
import dev.yzewe.rynet.data.Routes
import dev.yzewe.rynet.data.RoutingMode
import dev.yzewe.rynet.data.RuleAction
import dev.yzewe.rynet.data.RuleCover
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Sub
import dev.yzewe.rynet.data.Subs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun RoutesScreen(
    settings: Settings,
    onChange: (Settings) -> Unit,
    onOpen: (String) -> Unit,
    onAdd: (String?) -> Unit,
    onTraffic: () -> Unit,
    onBack: () -> Unit,
    incoming: String? = null,
    beside: Boolean = false,
    shown: String? = null
) {
    val ctx = LocalContext.current
    val tv = remember(ctx) { isTv(ctx) }
    val view = LocalView.current
    val subs = remember { Subs.list(ctx) }
    val apps = rememberApps()
    val labels = remember(apps) { apps.associate { it.pkg to it.label } }
    var tab by rememberSaveable { mutableStateOf<String?>(null) }
    val sub = subs.firstOrNull { it.id == tab }
    var list by remember(settings.routes) { mutableStateOf(settings.routes) }
    val visible = if (sub == null) list else list.filter { r -> r.scope.isEmpty() || r.scope.any { it.sub == sub.id } }
    val current by rememberUpdatedState(settings)
    fun save(routes: List<Route>) {
        list = routes
        onChange(current.copy(routes = routes))
    }
    var menu by remember { mutableStateOf<String?>(null) }
    var sharing by remember { mutableStateOf<Route?>(null) }
    var deleting by remember { mutableStateOf<Route?>(null) }
    var base by rememberSaveable { mutableStateOf(false) }
    var link by rememberSaveable { mutableStateOf(incoming) }
    val rows = rememberLazyListState()
    fun moved(from: Int, to: Int) = list.moved(list.indexOf(visible[from]), list.indexOf(visible[to]))
    val order = rememberReorder(rows, visible.map { it.id }, { from, to -> list = moved(from, to) }) { save(list) }
    val pick = remember { HoldPick() }
    PageScaffold(
        stringResource(R.string.routes_title),
        onBack = onBack,
        list = rows,
        bottom = 104.dp,
        actions = { CircleIconButton(Glyph.Pulse, stringResource(R.string.traffic_title), onTraffic, size = 48.dp, raised = true) },
        floatingActionButton = { if (visible.isNotEmpty()) AddFab(stringResource(R.string.routes_new)) { onAdd(tab) } }
    ) {
        if (subs.size > 1) item(key = "subs") { Tabs(subs, sub) { tab = it?.id } }
        item(key = "base") { BaseCard(settings, sub) { base = true } }
        if (visible.isEmpty()) {
            item(key = "empty") { NoRoutes { onAdd(tab) } }
        }
        itemsIndexed(visible, key = { _, r -> r.id }) { i, r ->
            var at by remember { mutableStateOf(Offset.Zero) }
            val held = order.held == r.id
            val c = MaterialTheme.colorScheme
            val shape = if (held) Segments.animated(0, 1) else Segments.animated(i, visible.size)
            fun open(where: Offset) {
                at = where
                view.haptic(Haptic.LongPress)
                menu = r.id
            }
            Box(order.row(r.id, Modifier.animateItem()).padding(bottom = Segments.Gap)) {
                RouteRow(
                    r,
                    labels,
                    subs.takeIf { it.size > 1 || r.scope.any { s -> s.profile.isNotEmpty() } }.orEmpty(),
                    shape,
                    color = if (beside && r.id == shown) c.secondaryContainer else if (held) c.surfaceContainerHighest else c.card,
                    modifier = (if (tv) Modifier else order.hold(r.id, ::open) { menu = null })
                        .then(if (held) Modifier.raised(shape) else Modifier)
                        .semantics {
                            customActions = listOfNotNull(
                                (R.string.services_up to -1).takeIf { i > 0 },
                                (R.string.services_down to 1).takeIf { i < visible.lastIndex }
                            ).map { (name, step) ->
                                CustomAccessibilityAction(ctx.getString(name)) {
                                    save(moved(i, i + step))
                                    true
                                }
                            }
                        },
                    onLongClick = if (tv) ({ open(Offset(0f, 0f)) }) else null
                ) { onOpen(r.id) }
                Box(Modifier.offset { IntOffset(at.x.toInt(), at.y.toInt()) }.size(1.dp)) {
                    RouteMenu(
                        pick,
                        menu == r.id,
                        r,
                        up = tv && i > 0,
                        down = tv && i < visible.lastIndex,
                        onStep = { step -> save(moved(i, i + step)) },
                        onDismiss = { menu = null },
                        onToggle = { save(list.map { if (it.id == r.id) it.copy(enabled = !it.enabled) else it }) },
                        onCopy = { save(list.toMutableList().apply { add(indexOf(r) + 1, r.copy(id = Routes.newId())) }) },
                        onShare = { sharing = r },
                        onDelete = { deleting = r }
                    )
                }
            }
        }
    }
    if (base) BaseSheet(settings, onChange, sub) { base = false }
    sharing?.let { ShareRouteSheet(it, labels) { sharing = null } }
    deleting?.let { r ->
        DeleteDialog(stringResource(R.string.routes_delete), LocalResources.current.let { it.title(r, it.looks(r.what, labels)) }, stringResource(R.string.rules_delete), { save(list.filter { it.id != r.id }) }, { deleting = null })
    }
    link?.let { start ->
        ImportRoute(start, labels, onDismiss = { link = null }) { save(Routes.put(list, it)) }
    }
}

@Composable
private fun Tabs(subs: List<Sub>, current: Sub?, onPick: (Sub?) -> Unit) {
    LazyRow(Modifier.padding(top = 4.dp, bottom = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        item(key = "all") { SmallChip(stringResource(R.string.routes_all), current == null, { onPick(null) }) }
        items(subs, key = { it.id }) { SmallChip(it.title, it == current, { onPick(it) }) }
    }
}

@Composable
private fun NoRoutes(onAdd: () -> Unit) {
    val c = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(c.card).padding(24.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(stringResource(R.string.routes_empty_title), style = PageType.rowTitle, color = c.onSurface)
        Text(stringResource(R.string.routes_empty_text), style = PageType.rowSummary, color = c.onSurfaceVariant)
        Spacer(Modifier.size(12.dp))
        PillButton(stringResource(R.string.routes_create), onAdd, leading = { Icon(Glyph.Add, null, Modifier.size(20.dp)) })
    }
}

@Composable
private fun RouteRow(r: Route, labels: Map<String, String>, subs: List<Sub>, shape: androidx.compose.ui.graphics.Shape, color: androidx.compose.ui.graphics.Color, modifier: Modifier, onLongClick: (() -> Unit)?, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val res = LocalResources.current
    val looks = rememberLooks(r.what, labels)
    SettingsRow(
        shape = shape,
        onClick = onClick,
        onLongClick = onLongClick,
        faded = !r.enabled,
        color = color,
        modifier = modifier,
        leading = { RowTile(r.enabled) { Icon(setIcon(r.icon), null, tint = it, modifier = Modifier.size(22.dp)) } },
        title = remember(r, looks) { res.title(r, looks) },
        summary = null,
        oneLine = true,
        below = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                val style = PageType.rowSummary.copy(fontWeight = FontWeight.Medium)
                if (!r.enabled) {
                    Text(stringResource(R.string.routes_off), style = style, color = c.onSurfaceVariant)
                } else {
                    val d = if (r.aims) rememberDest(r.action, r.servers) else null
                    val ink = when {
                        d == null -> c.onSurfaceVariant
                        d.gone || r.action == RuleAction.Block -> c.error
                        r.action == RuleAction.Server -> c.tertiary
                        else -> c.onSurfaceVariant
                    }
                    if (d != null) DestText(d, ink, Modifier.weight(1f, fill = false), style) else Text(stringResource(R.string.routes_to_own), style = style, color = ink)
                    scopeText(r, subs)?.let { Text(" · $it", style = PageType.rowSummary, color = c.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false)) }
                }
            }
        }
    ) { if (looks.isEmpty()) Mark(Named("", emptyList(), Glyph.Code), 28.dp) else Stack(looks, ring = color) }
}

@Composable
private fun scopeText(r: Route, subs: List<Sub>): String? {
    if (r.scope.isEmpty() || subs.isEmpty()) return null
    val first = r.scope.first()
    val name = if (first.profile.isEmpty()) subs.firstOrNull { it.id == first.sub }?.title ?: return null else rememberServerDests(listOf(first)).first().name
    return if (r.scope.size > 1) "$name +${r.scope.size - 1}" else name
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun RouteMenu(
    pick: HoldPick,
    open: Boolean,
    r: Route,
    up: Boolean,
    down: Boolean,
    onStep: (Int) -> Unit,
    onDismiss: () -> Unit,
    onToggle: () -> Unit,
    onCopy: () -> Unit,
    onShare: () -> Unit,
    onDelete: () -> Unit
) {
    DropdownMenuPopup(expanded = open, onDismissRequest = onDismiss) {
        val go = { f: () -> Unit ->
            {
                onDismiss()
                f()
            }
        }
        val rows = listOfNotNull(
            Triple(Glyph.Power, if (r.enabled) R.string.routes_menu_off else R.string.routes_menu_on, onToggle),
            Triple(Glyph.ArrowUp, R.string.services_up, { onStep(-1) }).takeIf { up },
            Triple(Glyph.ArrowDown, R.string.services_down, { onStep(1) }).takeIf { down },
            Triple(Glyph.Copy, R.string.routes_menu_copy, onCopy),
            Triple(Glyph.Share, R.string.rules_share, onShare)
        )
        MenuGroup(0, 2) { rows.forEachIndexed { i, (icon, text, f) -> HoldItem(pick, i, stringResource(text), { HoldIcon(icon) }, MenuDefaults.itemShape(i, rows.size).shape, onClick = go(f)) } }
        MenuGroup(1, 2) { HoldItem(pick, rows.size, stringResource(R.string.rules_delete), { HoldIcon(Glyph.Delete, danger = true) }, MenuDefaults.itemShape(0, 1).shape, danger = true, onClick = go(onDelete)) }
    }
}

private val RoutingMode.icon
    get() = when (this) {
        RoutingMode.Smart -> Glyph.Auto
        RoutingMode.Subscription -> Glyph.List
        RoutingMode.Global -> Glyph.Shield
        RoutingMode.Direct -> Glyph.Swap
    }

@Composable
private fun BaseCard(settings: Settings, sub: Sub?, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val view = LocalView.current
    val shape = RoundedCornerShape(28.dp)
    val src = remember { MutableInteractionSource() }
    val mode = settings.mode(sub?.id)
    Row(
        Modifier.padding(bottom = 12.dp).fillMaxWidth().clip(shape).background(c.primaryContainer).remoteFocus(src, shape, inward = true).clickable(src, ripple()) {
            view.haptic(Haptic.Tap)
            onClick()
        }.padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 14.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        FilledIcon(mode.icon, null, c.onPrimaryContainer, Modifier.padding(horizontal = 8.dp).size(24.dp))
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.routes_rest), style = PageType.rowSummary, color = c.onPrimaryContainer)
            Text(stringResource(mode.title), style = PageType.rowTitle, color = c.onPrimaryContainer)
        }
        Icon(Glyph.ExpandMore, null, tint = c.onPrimaryContainer)
    }
}

@Composable
private fun BaseSheet(settings: Settings, onChange: (Settings) -> Unit, sub: Sub?, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    val view = LocalView.current
    var close by remember { mutableLongStateOf(0L) }
    var inside by remember { mutableStateOf<RoutingMode?>(null) }
    val own = settings.routingFor[sub?.id]
    val subscription by produceState<dev.yzewe.rynet.data.SubscriptionView?>(null, sub) {
        value = withContext(Dispatchers.IO) { RuleCover.subscription(ctx, sub?.let { s -> Subs.active(ctx)?.takeIf { it.sub == s.id } ?: Selection(s.id, "") } ?: Subs.active(ctx)) }
    }
    fun set(mode: RoutingMode?) {
        view.haptic(Haptic.Segment)
        onChange(if (sub == null) settings.copy(routing = mode!!) else settings.copy(routingFor = if (mode == null) settings.routingFor - sub.id else settings.routingFor + (sub.id to mode)))
        close++
    }
    AppSheet(if (sub == null) stringResource(R.string.routes_rest) else stringResource(R.string.routes_rest_for, sub.title), onDismiss, dismissRequestId = close) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 16.dp)) {
            val options = RoutingMode.entries
            val count = options.size + if (sub == null) 0 else 1
            if (sub != null) {
                Line(0, count, { Icon(Glyph.Copy, null, tint = MaterialTheme.colorScheme.onSurfaceVariant) }, stringResource(R.string.routes_rest_same), stringResource(settings.routing.title), onClick = { set(null) }) { RadioButton(own == null, null) }
            }
            options.forEachIndexed { i, m ->
                val on = if (sub == null) settings.routing == m else own == m
                val note = if (m == RoutingMode.Subscription && subscription?.entries.isNullOrEmpty()) R.string.routes_rest_sub_none else m.summary
                Line(i + count - options.size, count, { Icon(m.icon, null, tint = MaterialTheme.colorScheme.onSurfaceVariant) }, stringResource(m.title), stringResource(note), onClick = { set(m) }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (m == RoutingMode.Smart || m == RoutingMode.Subscription && !subscription?.entries.isNullOrEmpty()) {
                            androidx.compose.material3.IconButton(onClick = { inside = m }) { Icon(Glyph.Info, stringResource(R.string.routes_rest_inside), tint = MaterialTheme.colorScheme.onSurfaceVariant) }
                        }
                        RadioButton(on, null)
                    }
                }
            }
            if (sub == null && settings.appRoutes && android.os.Build.VERSION.SDK_INT >= 29) {
                Spacer(Modifier.size(12.dp))
                Line(0, 1, { Icon(Glyph.Apps, null, tint = MaterialTheme.colorScheme.onSurfaceVariant) }, stringResource(R.string.routes_rest_apps), stringResource(R.string.routes_rest_apps_text), onClick = { onChange(settings.copy(vpnAppsOnly = !settings.vpnAppsOnly)) }) {
                    Switch(settings.vpnAppsOnly, null)
                }
            }
        }
    }
    when (inside) {
        RoutingMode.Smart -> ModeRulesSheet(stringResource(R.string.routes_rest_smart), remember { ModeRules.smart() }, null, { inside = null }, remember { ModeRules.privateNets() })
        RoutingMode.Subscription -> subscription?.let { ModeRulesSheet(it.name.ifBlank { stringResource(R.string.routes_rest_sub) }, it.entries, it.rest, { inside = null }) }
        else -> {}
    }
}
