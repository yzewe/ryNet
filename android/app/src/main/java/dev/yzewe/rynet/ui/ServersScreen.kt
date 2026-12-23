@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import androidx.compose.material3.MenuDefaults
import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.animation.core.animateFloat
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Local
import dev.yzewe.rynet.data.Sub
import kotlinx.coroutines.launch

class SubActions(
    val onRefresh: (Sub) -> Unit,
    val onEdit: (Sub) -> Unit,
    val onCopyAll: (Sub) -> Unit,
    val onRemoveDead: (Sub) -> Unit,
    val onDelete: (Sub) -> Unit,
    val onAddServer: () -> Unit,
    val onReorder: (List<String>) -> Unit = {}
)

@Composable
fun ServersScreen(
    subs: List<Sub>,
    shown: String?,
    servers: Map<String, Int>,
    refreshing: Set<String>,
    auto: Boolean,
    autoActive: Boolean = auto,
    onShow: (String?) -> Unit,
    onAuto: () -> Unit,
    onAdd: () -> Unit,
    onRefreshAll: () -> Unit,
    actions: SubActions,
    onBack: () -> Unit,
    ping: Float?,
    onPing: (sub: String, names: List<String>?) -> Unit,
    onStopPing: () -> Unit,
    pane: Boolean = false,
    all: Boolean = false,
    allPing: Float? = null,
    onPingAll: () -> Unit = {},
    allPage: @Composable (query: String) -> Unit = {},
    list: @Composable (sub: String, query: String, onFound: (List<String>?) -> Unit) -> Unit
) {
    val c = MaterialTheme.colorScheme
    val ctx = LocalContext.current
    val tv = remember(ctx) { isTv(ctx) }
    var query by rememberSaveable { mutableStateOf("") }
    var searching by rememberSaveable { mutableStateOf(false) }
    var menu by remember { mutableStateOf<String?>(null) }
    var arranging by remember { mutableStateOf(false) }
    val order = remember { androidx.compose.runtime.mutableStateListOf<String>() }
    fun arrange() {
        order.clear()
        order.addAll(subs.map { it.id })
        arranging = true
    }
    fun arranged() {
        if (order.toList() != subs.map { it.id }) actions.onReorder(order.toList())
        arranging = false
    }
    BackHandler(arranging) { arranged() }
    val pick = remember { HoldPick() }
    val fabHide = remember { FabHide() }
    BackHandler(searching) {
        searching = false
        query = ""
    }
    val remote = subs.count { !Local.isLocal(it) }
    val first = if (all) 1 else 0
    val start = subs.indexOfFirst { it.id == shown }.let { if (it >= 0) it + first else 0 }
    val pager = androidx.compose.foundation.pager.rememberPagerState(start) { subs.size + first }
    val chips = androidx.compose.foundation.lazy.rememberLazyListState()
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val current = subs.getOrNull(pager.currentPage - first)
    val found = remember { androidx.compose.runtime.mutableStateMapOf<String, List<String>?>() }
    val lead = if (auto && !all) 1 else 0
    LaunchedEffect(subs.map { it.id }) {
        val i = subs.indexOfFirst { it.id == shown }
        if (i >= 0 && i + first != pager.currentPage && !(all && pager.currentPage == 0)) pager.scrollToPage(i + first)
    }
    if (pane) {
        LaunchedEffect(shown) {
            val i = subs.indexOfFirst { it.id == shown }
            if (i >= 0 && i + first != pager.currentPage) pager.animateScrollToPage(i + first)
        }
    }
    LaunchedEffect(pager.currentPage) {
        onShow(subs.getOrNull(pager.currentPage - first)?.id)
        runCatching { chips.animateScrollToItem((pager.currentPage + lead - 1).coerceAtLeast(0)) }
    }
    val nav = if (pane) Modifier else Modifier.navigationBarsPadding()
    val pinging = if (current != null) ping else allPing
    val runPing: (() -> Unit)? = when {
        current != null -> ({ if (ping != null) onStopPing() else onPing(current.id, if (query.isBlank()) null else found[current.id].orEmpty()) })
        all && pager.currentPage == 0 && subs.isNotEmpty() -> ({ if (allPing != null) onStopPing() else onPingAll() })
        else -> null
    }
    Box(Modifier.fillMaxSize().background(pageColor())) {
        Column(Modifier.fillMaxSize()) {
            if (arranging) {
                ArrangeBar(pane, ::arranged)
            } else SearchBar(
                searching, query, refreshing.isNotEmpty(), remote > 0, pane, onBack, onRefreshAll,
                ping = if (pane && tv) runPing else null,
                pinging = pinging != null,
                onQuery = { query = it },
                onOpen = { searching = true },
                onClose = {
                    searching = false
                    query = ""
                }
            )
            androidx.compose.animation.AnimatedVisibility(
                !searching && !pane,
                enter = androidx.compose.animation.expandVertically(MaterialTheme.motionScheme.defaultSpatialSpec()) + fadeIn(MaterialTheme.motionScheme.defaultEffectsSpec()),
                exit = androidx.compose.animation.shrinkVertically(MaterialTheme.motionScheme.defaultSpatialSpec()) + fadeOut(MaterialTheme.motionScheme.fastEffectsSpec())
            ) {
                Text(
                    stringResource(R.string.servers_title),
                    style = PageType.title,
                    color = c.onSurface,
                    modifier = Modifier.padding(start = 16.dp, top = 16.dp, bottom = 12.dp)
                )
            }
            if (arranging) {
                ArrangeRow(subs, order)
            } else LazyRow(
                state = chips,
                contentPadding = PaddingValues(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
                modifier = Modifier.padding(top = 4.dp, bottom = 6.dp)
            ) {
                if (all) {
                    item(key = "all") { SubChip(stringResource(R.string.servers_all_servers), pager.currentPage == 0) { scope.launch { pager.animateScrollToPage(0) } } }
                } else if (auto) {
                    item(key = "auto") { SubChip(stringResource(R.string.servers_auto_select), autoActive, icon = Glyph.Auto, onClick = onAuto) }
                }
                itemsIndexed(subs, key = { _, it -> it.id }) { j, x ->
                    val i = j + first
                    Box {
                        SubChip(
                            subTitle(x),
                            i == pager.currentPage,
                            pick = pick,
                            loading = x.id in refreshing && menu != x.id,
                            onLongClick = { menu = x.id }
                        ) { if (i == pager.currentPage) menu = x.id else scope.launch { pager.animateScrollToPage(i) } }
                        SubMenu(pick, x, menu == x.id, servers[x.id], x.id in refreshing, actions, onArrange = if (subs.size > 1) ::arrange else null) { menu = null }
                    }
                }
                item(key = "add") { SubChip(stringResource(R.string.servers_add), false, icon = Glyph.Add, onClick = onAdd) }
            }
            androidx.compose.foundation.pager.HorizontalPager(
                pager,
                Modifier.weight(1f).nestedScroll(fabHide),
                key = { if (all && it == 0) "\u0000all" else subs.getOrNull(it - first)?.id ?: it },
                beyondViewportPageCount = 0,
                userScrollEnabled = !tv
            ) { i ->
                if (all && i == 0) {
                    allPage(query)
                } else {
                    subs.getOrNull(i - first)?.let { x -> list(x.id, query) { found[x.id] = it } }
                }
            }
        }
        Scrim(menu != null)
        if (runPing != null && !(pane && tv)) PingFab(
            pinging,
            runPing,
            Modifier.align(Alignment.BottomEnd).then(nav).padding(end = 16.dp, bottom = 16.dp),
            hide = fabHide
        )
    }
}

@Composable
internal fun subTitle(x: Sub): String = if (Local.isLocal(x)) stringResource(R.string.servers_my_servers) else x.title

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun SubChip(
    text: String,
    selected: Boolean,
    icon: ImageVector? = null,
    loading: Boolean = false,
    pick: HoldPick? = null,
    onLongClick: (() -> Unit)? = null,
    onClick: () -> Unit
) {
    val c = MaterialTheme.colorScheme
    val view = LocalView.current
    val src = remember { MutableInteractionSource() }
    val bg by animateColorAsState(if (selected) c.primary else c.card, Springs.effects(), label = "chipBg")
    val fg by animateColorAsState(if (selected) c.onPrimary else c.onSurfaceVariant, Springs.effects(), label = "chipFg")
    val corner by androidx.compose.animation.core.animateDpAsState(if (selected) 18.dp else 10.dp, MaterialTheme.motionScheme.fastSpatialSpec(), label = "chipCorner")
    Row(
        Modifier
            .pressSquish(src, 0.94f)
            .remoteFocus(src, androidx.compose.foundation.shape.RoundedCornerShape(corner), inward = true)
            .heightIn(min = 36.dp)
            .clip(androidx.compose.foundation.shape.RoundedCornerShape(corner))
            .background(bg)
            .then(
                if (pick != null && onLongClick != null) {
                    Modifier.indication(src, PressIndication).holdMenu(pick, onClick, src) { onLongClick() }
                } else {
                    Modifier.clickable(src, PressIndication) {
                        view.haptic(Haptic.Segment)
                        onClick()
                    }
                }
            )
            .padding(start = if (icon != null || loading) 12.dp else 16.dp, end = 16.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        if (loading) {
            LoadingIndicator(Modifier.size(20.dp), color = fg)
            Spacer(Modifier.width(6.dp))
        } else if (icon != null) {
            Icon(icon, null, tint = fg, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(6.dp))
        }
        Text(text, color = fg, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun Fact(icon: ImageVector, text: String, alarm: Boolean = false) {
    val c = MaterialTheme.colorScheme
    Row(verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null, tint = if (alarm) c.error else c.onSurfaceVariant, modifier = Modifier.size(16.dp))
        Spacer(Modifier.width(6.dp))
        Text(text, style = MaterialTheme.typography.labelLarge, color = if (alarm) c.error else c.onSurface, maxLines = 1)
    }
}

@Composable
private fun SubMenu(pick: HoldPick, sub: Sub, open: Boolean, servers: Int?, loading: Boolean, actions: SubActions, onArrange: (() -> Unit)?, close: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val ctx = LocalContext.current
    val res = LocalResources.current
    val info = sub.info
    val local = Local.isLocal(sub)
    val now = System.currentTimeMillis()
    val used = info.download + info.upload
    val left = if (info.expire > 0) info.expire * 1000 - now else null
    var qr by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf(false) }
    if (qr) QrSheet(subTitle(sub), info.url) { qr = false }
    if (removing) {
        DeleteDialog(
            if (local) stringResource(R.string.servers_delete_local_title) else stringResource(R.string.servers_delete_sub_title),
            if (local) stringResource(R.string.servers_delete_local_text) else stringResource(R.string.servers_delete_sub_text, subTitle(sub)),
            stringResource(R.string.servers_delete),
            onConfirm = { actions.onDelete(sub) },
            onDismiss = { removing = false }
        )
    }
    data class Act(val icon: ImageVector, val text: String, val run: () -> Unit)
    val main = buildList {
        fun act(icon: ImageVector, text: String, run: () -> Unit) = add(
            Act(icon, text) {
                close()
                run()
            }
        )
        if (local) {
            act(Glyph.Add, stringResource(R.string.servers_add_server)) { actions.onAddServer() }
            act(Glyph.Bolt, stringResource(R.string.servers_remove_dead)) { actions.onRemoveDead(sub) }
        } else {
            add(Act(Glyph.Refresh, if (loading) stringResource(R.string.servers_updating_dots) else stringResource(R.string.servers_update)) { if (!loading) actions.onRefresh(sub) })
            act(Glyph.Edit, stringResource(R.string.servers_edit)) { actions.onEdit(sub) }
        }
        onArrange?.let { act(Glyph.Swap, stringResource(R.string.servers_reorder), it) }
        act(Glyph.Copy, stringResource(R.string.servers_copy_configs)) { actions.onCopyAll(sub) }
        if (!local) {
            act(Glyph.Qr, stringResource(R.string.servers_qr_code)) { qr = true }
        }
        info.supportUrl?.takeIf { !local }?.let { url ->
            act(Glyph.Support, stringResource(R.string.servers_support)) { ctx.openLink(url) }
        }
    }
    androidx.compose.material3.DropdownMenuPopup(expanded = open, onDismissRequest = close) {
        MenuGroup(0, 3) {
            Column(Modifier.widthIn(min = 240.dp, max = 280.dp).padding(horizontal = 16.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(subTitle(sub), style = MaterialTheme.typography.titleMedium, color = c.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    listOfNotNull(
                        servers?.let { pluralStringResource(R.plurals.servers_count, it, it) },
                        stringResource(R.string.servers_updated_ago, ago(res, info.updatedAt, now)).takeIf { !local }
                    ).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = c.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                if (!local) {
                    val soon = left != null && left < 3 * DateUtils.DAY_IN_MILLIS
                    androidx.compose.foundation.layout.FlowRow(Modifier.padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Fact(
                            Glyph.Data,
                            when {
                                info.total > 0 -> stringResource(R.string.servers_used_of, bytes(res, used), bytes(res, info.total))
                                used > 0 -> bytes(res, used)
                                else -> stringResource(R.string.servers_unlimited)
                            }
                        )
                        if (left != null) {
                            val days = left / DateUtils.DAY_IN_MILLIS
                            Fact(
                                Glyph.Timer,
                                when {
                                    left <= 0 -> stringResource(R.string.servers_expired)
                                    days == 0L -> stringResource(R.string.servers_last_day)
                                    else -> stringResource(R.string.servers_days_left, days)
                                },
                                soon
                            )
                        }
                    }
                    if (info.total > 0) {
                        LinearWavyProgressIndicator(
                            progress = { (used.toFloat() / info.total).coerceIn(0f, 1f) },
                            modifier = Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 2.dp),
                            color = c.primary,
                            trackColor = c.inner,
                            waveSpeed = 0.dp
                        )
                    }
                }
                info.announce?.takeIf { it.isNotBlank() }?.let { text ->
                    Text(
                        text.trim(),
                        style = MaterialTheme.typography.bodySmall,
                        color = c.onSurfaceVariant,
                        maxLines = 8,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.padding(top = 6.dp)
                    )
                }
            }
        }
        MenuGroup(1, 3) {
            main.forEachIndexed { i, a ->
                HoldItem(
                    pick,
                    i,
                    a.text,
                    {
                        if (a.icon == Glyph.Refresh && loading) {
                            LoadingIndicator(Modifier.size(24.dp), color = c.primary)
                        } else {
                            Icon(a.icon, null)
                        }
                    },
                    MenuDefaults.itemShape(i, main.size).shape,
                    onClick = a.run
                )
            }
        }
        MenuGroup(2, 3) {
            HoldItem(
                pick,
                99,
                stringResource(R.string.servers_delete),
                { HoldIcon(Glyph.Delete, danger = true) },
                MenuDefaults.itemShape(0, 1).shape,
                danger = true
            ) {
                close()
                removing = true
            }
        }
    }
}

@Composable
private fun SearchBar(
    open: Boolean,
    query: String,
    busy: Boolean,
    canRefresh: Boolean,
    pane: Boolean,
    onBack: () -> Unit,
    onRefreshAll: () -> Unit,
    ping: (() -> Unit)?,
    pinging: Boolean,
    onQuery: (String) -> Unit,
    onOpen: () -> Unit,
    onClose: () -> Unit
) {
    val c = MaterialTheme.colorScheme
    val k by androidx.compose.animation.core.animateFloatAsState(if (open) 1f else 0f, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "searchOpen")
    val fx by androidx.compose.animation.core.animateFloatAsState(if (open) 1f else 0f, MaterialTheme.motionScheme.defaultEffectsSpec(), label = "searchFx")
    val focus = remember { FocusRequester() }
    val src = remember { MutableInteractionSource() }
    LaunchedEffect(open) {
        if (!open) return@LaunchedEffect
        androidx.compose.runtime.withFrameNanos { }
        runCatching { focus.requestFocus() }
    }
    Row(
        Modifier.fillMaxWidth().then(if (pane) Modifier else Modifier.statusBarsPadding()).padding(horizontal = 16.dp, vertical = 8.dp).height(56.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        if (!pane) {
            CircleBack(onBack)
            Spacer(Modifier.width(8.dp))
        }
        androidx.compose.foundation.layout.BoxWithConstraints(Modifier.weight(1f), contentAlignment = Alignment.CenterEnd) {
            val full = maxWidth
            val side = 48.dp
            val width = (48.dp + (full - 48.dp) * k).coerceIn(minOf(48.dp, full), full.coerceAtLeast(0.dp))
            val bg = c.card
            if (pane && fx < 1f) {
                Text(
                    stringResource(R.string.servers_title),
                    style = PageType.bar,
                    color = c.onSurface,
                    modifier = Modifier.align(Alignment.CenterStart).padding(start = 8.dp).graphicsLayer { alpha = 1f - fx }
                )
            }
            Row(
                Modifier
                    .width(width)
                    .height(side)
                    .raised(CircleShape)
                    .remoteFocus(src, CircleShape, inward = true)
                    .clip(CircleShape)
                    .background(bg)
                    .then(if (!open) Modifier.clickable(src, PressIndication) { onOpen() } else Modifier),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Box(Modifier.size(side), contentAlignment = Alignment.Center) {
                    Icon(Glyph.Search, stringResource(R.string.servers_search), tint = c.onSurface, modifier = Modifier.size(24.dp))
                }
                if (open || k > 0.02f) {
                    Box(Modifier.weight(1f).graphicsLayer { alpha = fx }, contentAlignment = Alignment.CenterStart) {
                        if (query.isEmpty()) Text(stringResource(R.string.servers_search_hint), style = MaterialTheme.typography.bodyLarge, color = c.onSurfaceVariant, maxLines = 1)
                        androidx.compose.foundation.text.BasicTextField(
                            query,
                            onQuery,
                            singleLine = true,
                            textStyle = MaterialTheme.typography.bodyLarge.copy(color = c.onSurface),
                            cursorBrush = androidx.compose.ui.graphics.SolidColor(c.primary),
                            modifier = Modifier.fillMaxWidth().focusRequester(focus).remoteField()
                        )
                    }
                }
                if (open || k > 0.02f) {
                    androidx.compose.material3.IconButton(onClick = onClose, modifier = Modifier.graphicsLayer { alpha = fx }) {
                        Icon(Glyph.Close, stringResource(R.string.servers_close_search), tint = c.onSurfaceVariant)
                    }
                }
            }
        }
        if (ping != null) {
            Spacer(Modifier.width(8.dp))
            CircleIconButton(
                if (pinging) Glyph.Stop else Glyph.Bolt,
                stringResource(if (pinging) R.string.servers_stop_checking else R.string.servers_check_ping),
                ping,
                size = 48.dp,
                container = c.tertiaryContainer,
                tint = c.onTertiaryContainer,
                raised = true
            )
        }
        if (canRefresh) {
            Spacer(Modifier.width(8.dp))
            Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
                if (busy) {
                    LoadingIndicator(Modifier.size(40.dp), color = c.primary)
                } else {
                    CircleIconButton(Glyph.Refresh, stringResource(R.string.servers_update_all), onRefreshAll, size = 48.dp, raised = true)
                }
            }
        }
    }
}

@Composable
private fun ArrangeBar(pane: Boolean, onDone: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val view = LocalView.current
    Row(
        Modifier.fillMaxWidth().then(if (pane) Modifier else Modifier.statusBarsPadding()).padding(horizontal = 16.dp, vertical = 8.dp).height(56.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.End
    ) {
        androidx.compose.material3.Button(
            onClick = {
                view.haptic(Haptic.Confirm)
                onDone()
            },
            colors = androidx.compose.material3.ButtonDefaults.buttonColors(containerColor = c.primary, contentColor = c.onPrimary),
            modifier = Modifier.height(48.dp).raised(CircleShape)
        ) {
            Icon(Glyph.Check, null, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(8.dp))
            Text(stringResource(R.string.servers_done), style = MaterialTheme.typography.labelLarge)
        }
    }
}

@Composable
private fun ArrangeRow(subs: List<Sub>, order: androidx.compose.runtime.snapshots.SnapshotStateList<String>) {
    val c = MaterialTheme.colorScheme
    val view = LocalView.current
    val list = androidx.compose.foundation.lazy.rememberLazyListState()
    var dragged by remember { mutableStateOf<String?>(null) }
    var width by remember { androidx.compose.runtime.mutableIntStateOf(0) }
    var moved by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    var origin by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    val density = androidx.compose.ui.platform.LocalDensity.current
    val edge = with(density) { 48.dp.toPx() }
    val pad = with(density) { 16.dp.toPx() }
    val wobble = androidx.compose.animation.core.rememberInfiniteTransition(label = "arrange")
    val tilt by wobble.animateFloat(
        -1f,
        1f,
        androidx.compose.animation.core.infiniteRepeatable(androidx.compose.animation.core.tween<Float>(240, easing = androidx.compose.animation.core.LinearEasing), androidx.compose.animation.core.RepeatMode.Reverse),
        label = "tilt"
    )
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    var held by remember { mutableStateOf<String?>(null) }
    var left by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    val drop = remember { androidx.compose.animation.core.Animatable(0f) }
    val lift by androidx.compose.animation.core.animateFloatAsState(if (dragged != null) 1f else 0f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "lift")
    fun release() {
        if (dragged == null) return
        left = origin + moved
        dragged = null
        scope.launch {
            drop.snapTo(0f)
            drop.animateTo(1f, androidx.compose.animation.core.tween(450, easing = androidx.compose.animation.core.LinearEasing))
            if (dragged == null) held = null
        }
    }
    fun settle() {
        val key = dragged ?: return
        val center = origin + moved + width / 2f
        val from = order.indexOf(key)
        if (from < 0) return
        val seen = list.layoutInfo.visibleItemsInfo.filter { it.key != key }
        val mid = { i: androidx.compose.foundation.lazy.LazyListItemInfo -> i.offset + i.size / 2f }
        val over = seen.filter { it.index > from && mid(it) < center }.maxByOrNull { it.index }
            ?: seen.filter { it.index < from && mid(it) > center }.minByOrNull { it.index }
            ?: return
        val to = order.indexOf(over.key as? String ?: return)
        if (to < 0 || from == to) return
        val first = list.firstVisibleItemIndex
        val offset = list.firstVisibleItemScrollOffset
        order.add(to, order.removeAt(from))
        if (from == first || to == first) list.requestScrollToItem(first, offset)
        view.haptic(Haptic.Segment)
    }
    LaunchedEffect(dragged) {
        val key = dragged ?: return@LaunchedEffect
        while (dragged == key) {
            androidx.compose.runtime.withFrameNanos { }
            val left = origin + moved
            val right = left + width
            val info = list.layoutInfo
            val step = when {
                right > info.viewportEndOffset - edge && list.canScrollForward -> 14f
                left < info.viewportStartOffset + edge && list.canScrollBackward -> -14f
                else -> 0f
            }
            if (step != 0f) list.scrollBy(step)
            settle()
        }
    }
    @Composable
    fun Chip(sub: Sub, t: Float, modifier: Modifier) {
        Row(
            modifier
                .heightIn(min = 36.dp)
                .clip(androidx.compose.foundation.shape.RoundedCornerShape(10.dp))
                .background(androidx.compose.ui.graphics.lerp(c.card, c.primary, t))
                .padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(subTitle(sub), color = androidx.compose.ui.graphics.lerp(c.onSurfaceVariant, c.onPrimary, t), style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
    Box(Modifier.padding(top = 4.dp, bottom = 12.dp)) {
        androidx.compose.foundation.lazy.LazyRow(
            state = list,
            contentPadding = PaddingValues(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            itemsIndexed(order.toList(), key = { _, id -> id }) { idx, id ->
                val sub = subs.firstOrNull { it.id == id } ?: return@itemsIndexed
                val me = held == id
                val pins = androidx.compose.ui.layout.LocalPinnableContainer.current
                androidx.compose.runtime.DisposableEffect(me) {
                    val handle = if (me) pins?.pin() else null
                    onDispose { handle?.release() }
                }
                Chip(
                    sub,
                    0f,
                    Modifier
                        .animateItem()
                        .graphicsLayer {
                            alpha = if (me) 0f else 1f
                            rotationZ = tilt * if (idx % 2 == 0) 1.2f else -1.2f
                        }
                        .pointerInput(id) {
                            detectDragGesturesAfterLongPress(
                                onDragStart = {
                                    val info = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == id }
                                    origin = info?.offset?.toFloat() ?: 0f
                                    width = info?.size ?: 0
                                    moved = 0f
                                    dragged = id
                                    held = id
                                    scope.launch { drop.snapTo(0f) }
                                    view.haptic(Haptic.LongPress)
                                },
                                onDragEnd = { release() },
                                onDragCancel = { release() }
                            ) { change, amount ->
                                change.consume()
                                moved += amount.x
                                settle()
                            }
                        }
                )
            }
        }
        val key = held
        val sub = key?.let { k -> subs.firstOrNull { it.id == k } }
        if (sub != null) {
            val settling = dragged == null
            val k = if (settling) drop.value else 0f
            val slot = key.let { h -> list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == h }?.offset?.toFloat() } ?: left
            Chip(
                sub,
                1f - k.coerceIn(0f, 1f),
                Modifier
                    .align(Alignment.CenterStart)
                    .graphicsLayer {
                        translationX = pad + if (settling) left + (slot - left) * androidx.compose.animation.core.FastOutSlowInEasing.transform(k) else origin + moved
                        scaleX = 1f + 0.06f * lift
                        scaleY = 1f + 0.06f * lift
                    }
                    .raised(androidx.compose.foundation.shape.RoundedCornerShape(10.dp), 6.dp * lift)
            )
        }
    }
}
