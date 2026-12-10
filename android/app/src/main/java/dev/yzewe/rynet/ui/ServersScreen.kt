@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import androidx.compose.ui.draw.shadow
import android.content.Intent
import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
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
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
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
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.zIndex
import androidx.compose.animation.core.animateFloat
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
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
    LaunchedEffect(pager.currentPage) {
        onShow(subs.getOrNull(pager.currentPage - first)?.id)
        runCatching { chips.animateScrollToItem((pager.currentPage + lead - 1).coerceAtLeast(0)) }
    }
    val nav = if (pane) Modifier else Modifier.navigationBarsPadding()
    Box(Modifier.fillMaxSize().then(if (pane) Modifier.clip(MaterialTheme.shapes.extraLarge) else Modifier).background(c.page)) {
        Column(Modifier.fillMaxSize()) {
            if (arranging) {
                ArrangeBar(pane, ::arranged)
            } else SearchBar(
                searching, query, refreshing.isNotEmpty(), remote > 0, pane, onBack, onRefreshAll,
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
                modifier = Modifier.padding(top = 4.dp, bottom = 12.dp)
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
                beyondViewportPageCount = 0
            ) { i ->
                if (all && i == 0) {
                    allPage(query)
                } else {
                    subs.getOrNull(i - first)?.let { x -> list(x.id, query) { found[x.id] = it } }
                }
            }
        }
        Scrim(menu != null)
        if (current != null) {
            PingFab(
                ping,
                { if (ping != null) onStopPing() else onPing(current.id, if (query.isBlank()) null else found[current.id].orEmpty()) },
                Modifier.align(Alignment.BottomEnd).then(nav).padding(end = 16.dp, bottom = 16.dp),
                hide = fabHide
            )
        } else if (all && pager.currentPage == 0 && subs.isNotEmpty()) {
            PingFab(
                allPing,
                { if (allPing != null) onStopPing() else onPingAll() },
                Modifier.align(Alignment.BottomEnd).then(nav).padding(end = 16.dp, bottom = 16.dp),
                hide = fabHide
            )
        }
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
        if (local) {
            add(
                Act(Glyph.Add, stringResource(R.string.servers_add_server)) {
                    close()
                    actions.onAddServer()
                }
            )
            add(
                Act(Glyph.Bolt, stringResource(R.string.servers_remove_dead)) {
                    close()
                    actions.onRemoveDead(sub)
                }
            )
        } else {
            add(Act(Glyph.Refresh, if (loading) stringResource(R.string.servers_updating_dots) else stringResource(R.string.servers_update)) { if (!loading) actions.onRefresh(sub) })
            add(
                Act(Glyph.Edit, stringResource(R.string.servers_edit)) {
                    close()
                    actions.onEdit(sub)
                }
            )
        }
        onArrange?.let { go ->
            add(
                Act(Glyph.Swap, stringResource(R.string.servers_reorder)) {
                    close()
                    go()
                }
            )
        }
        add(
            Act(Glyph.Copy, stringResource(R.string.servers_copy_configs)) {
                close()
                actions.onCopyAll(sub)
            }
        )
        if (!local) {
            add(
                Act(Glyph.Qr, stringResource(R.string.servers_qr_code)) {
                    close()
                    qr = true
                }
            )
        }
        info.supportUrl?.takeIf { !local }?.let { url ->
            add(
                Act(Glyph.Support, stringResource(R.string.servers_support)) {
                    close()
                    runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, url.toUri())) }
                }
            )
        }
    }
    androidx.compose.material3.DropdownMenuPopup(expanded = open, onDismissRequest = close) {
        val groups = 3
        androidx.compose.material3.DropdownMenuGroup(shapes = androidx.compose.material3.MenuDefaults.groupShape(0, groups), containerColor = MaterialTheme.colorScheme.card) {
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
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(Glyph.Data, null, tint = c.onSurfaceVariant, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(6.dp))
                            Text(
                                when {
                                    info.total > 0 -> stringResource(R.string.servers_used_of, bytes(res, used), bytes(res, info.total))
                                    used > 0 -> bytes(res, used)
                                    else -> stringResource(R.string.servers_unlimited)
                                },
                                style = MaterialTheme.typography.labelLarge,
                                color = c.onSurface,
                                maxLines = 1
                            )
                        }
                        if (left != null) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Icon(Glyph.Timer, null, tint = if (soon) c.error else c.onSurfaceVariant, modifier = Modifier.size(16.dp))
                                Spacer(Modifier.width(6.dp))
                                val days = left / DateUtils.DAY_IN_MILLIS
                                Text(
                                    when {
                                        left <= 0 -> stringResource(R.string.servers_expired)
                                        days == 0L -> stringResource(R.string.servers_last_day)
                                        else -> stringResource(R.string.servers_days_left, days)
                                    },
                                    style = MaterialTheme.typography.labelLarge,
                                    color = if (soon) c.error else c.onSurface,
                                    maxLines = 1
                                )
                            }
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
        Spacer(Modifier.height(androidx.compose.material3.MenuDefaults.GroupSpacing))
        androidx.compose.material3.DropdownMenuGroup(shapes = androidx.compose.material3.MenuDefaults.groupShape(1, groups), containerColor = MaterialTheme.colorScheme.card) {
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
                    androidx.compose.material3.MenuDefaults.itemShape(i, main.size).shape,
                    onClick = a.run
                )
            }
        }
        Spacer(Modifier.height(androidx.compose.material3.MenuDefaults.GroupSpacing))
        androidx.compose.material3.DropdownMenuGroup(shapes = androidx.compose.material3.MenuDefaults.groupShape(2, groups), containerColor = MaterialTheme.colorScheme.card) {
            HoldItem(
                pick,
                99,
                stringResource(R.string.servers_delete),
                { HoldIcon(Glyph.Delete, danger = true) },
                androidx.compose.material3.MenuDefaults.itemShape(0, 1).shape,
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
    onQuery: (String) -> Unit,
    onOpen: () -> Unit,
    onClose: () -> Unit
) {
    val c = MaterialTheme.colorScheme
    val k by androidx.compose.animation.core.animateFloatAsState(if (open) 1f else 0f, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "searchOpen")
    val fx by androidx.compose.animation.core.animateFloatAsState(if (open) 1f else 0f, MaterialTheme.motionScheme.defaultEffectsSpec(), label = "searchFx")
    val focus = remember { FocusRequester() }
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
            Row(
                Modifier
                    .width(width)
                    .height(side)
                    .shadow(6.dp, CircleShape, ambientColor = RaisedShade, spotColor = RaisedShade)
                    .clip(CircleShape)
                    .background(bg)
                    .then(if (!open) Modifier.clickable { onOpen() } else Modifier),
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
            modifier = Modifier.height(48.dp).shadow(6.dp, CircleShape, ambientColor = RaisedShade, spotColor = RaisedShade)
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
    val widths = remember { androidx.compose.runtime.mutableStateMapOf<String, Int>() }
    var dragged by remember { mutableStateOf<String?>(null) }
    var dx by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    val gap = with(androidx.compose.ui.platform.LocalDensity.current) { 4.dp.toPx() }
    val wobble = androidx.compose.animation.core.rememberInfiniteTransition(label = "arrange")
    val tilt by wobble.animateFloat(
        -1f,
        1f,
        androidx.compose.animation.core.infiniteRepeatable(androidx.compose.animation.core.tween<Float>(240, easing = androidx.compose.animation.core.LinearEasing), androidx.compose.animation.core.RepeatMode.Reverse),
        label = "tilt"
    )
    Row(
        Modifier.horizontalScroll(androidx.compose.foundation.rememberScrollState()).padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp)
    ) {
        order.forEachIndexed { idx, id ->
            val sub = subs.firstOrNull { it.id == id } ?: return@forEachIndexed
            androidx.compose.runtime.key(id) {
                val me = dragged == id
                val lift by androidx.compose.animation.core.animateFloatAsState(if (me) 1f else 0f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "lift")
                Row(
                    Modifier
                        .onSizeChanged { widths[id] = it.width }
                        .zIndex(if (me) 1f else 0f)
                        .graphicsLayer {
                            translationX = if (me) dx else 0f
                            rotationZ = (1f - lift) * tilt * if (idx % 2 == 0) 1.2f else -1.2f
                            scaleX = 1f + 0.06f * lift
                            scaleY = 1f + 0.06f * lift
                        }
                        .heightIn(min = 36.dp)
                        .shadow(6.dp * lift, androidx.compose.foundation.shape.RoundedCornerShape(10.dp), ambientColor = RaisedShade, spotColor = RaisedShade)
                        .clip(androidx.compose.foundation.shape.RoundedCornerShape(10.dp))
                        .background(if (me) c.primary else c.card)
                        .pointerInput(id) {
                            detectDragGesturesAfterLongPress(
                                onDragStart = {
                                    dragged = id
                                    dx = 0f
                                    view.haptic(Haptic.LongPress)
                                },
                                onDragEnd = {
                                    dragged = null
                                    dx = 0f
                                },
                                onDragCancel = {
                                    dragged = null
                                    dx = 0f
                                }
                            ) { change, amount ->
                                change.consume()
                                dx += amount.x
                                val i = order.indexOf(id)
                                if (dx > 0f && i < order.lastIndex) {
                                    val w = (widths[order[i + 1]] ?: 0) + gap
                                    if (dx > w / 2f) {
                                        order.add(i + 1, order.removeAt(i))
                                        dx -= w
                                        view.haptic(Haptic.Segment)
                                    }
                                } else if (dx < 0f && i > 0) {
                                    val w = (widths[order[i - 1]] ?: 0) + gap
                                    if (-dx > w / 2f) {
                                        order.add(i - 1, order.removeAt(i))
                                        dx += w
                                        view.haptic(Haptic.Segment)
                                    }
                                }
                            }
                        }
                        .padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(subTitle(sub), color = if (me) c.onPrimary else c.onSurfaceVariant, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}
