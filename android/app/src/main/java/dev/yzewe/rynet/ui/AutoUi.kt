@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class, androidx.compose.material3.ExperimentalMaterial3Api::class)

package dev.yzewe.rynet.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialShapes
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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.AutoSelect
import dev.yzewe.rynet.data.AutoState
import dev.yzewe.rynet.data.Candidate
import dev.yzewe.rynet.data.NetMode
import dev.yzewe.rynet.data.Profile
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Sub
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.WhitelistMode
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun AutoCard(on: Boolean, servers: Int, status: String?, onPick: () -> Unit, modifier: Modifier = Modifier) {
    val c = MaterialTheme.colorScheme
    val bg by animateColorAsState(if (on) c.secondaryContainer else c.card, MaterialTheme.motionScheme.defaultEffectsSpec(), label = "autoCard")
    val content = if (on) c.onSecondaryContainer else c.onSurface
    val muted = if (on) content.copy(alpha = 0.72f) else c.onSurfaceVariant
    val src = remember { MutableInteractionSource() }
    Row(
        modifier.fillMaxWidth().pressSquish(src, 0.98f).remoteFocus(src, MaterialTheme.shapes.extraLarge, inward = true).clip(MaterialTheme.shapes.extraLarge).background(bg)
            .clickable(src, PressIndication, onClick = hapticOnClick(onClick = onPick)).padding(16.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        ShapeIcon(Glyph.Auto, MaterialShapes.Cookie9Sided, if (on) c.primary else c.primaryContainer, if (on) c.onPrimary else c.onPrimaryContainer)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(stringResource(R.string.auto_title), color = content, style = MaterialTheme.typography.titleLargeEmphasized, maxLines = 1)
            Text(
                status?.takeIf { on } ?: (stringResource(R.string.auto_all_subscriptions) + if (servers > 0) " · " + pluralStringResource(R.plurals.auto_servers, servers, servers) else ""),
                color = muted,
                style = MaterialTheme.typography.labelLarge,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
        androidx.compose.animation.AnimatedVisibility(
            on,
            enter = fadeIn(MaterialTheme.motionScheme.fastEffectsSpec()) + scaleIn(MaterialTheme.motionScheme.fastSpatialSpec(), 0.6f),
            exit = fadeOut(MaterialTheme.motionScheme.fastEffectsSpec()) + scaleOut(MaterialTheme.motionScheme.fastSpatialSpec(), 0.6f)
        ) {
            Box(Modifier.size(28.dp).clip(CircleShape).background(c.primary), contentAlignment = Alignment.Center) {
                Icon(Glyph.Check, null, tint = c.onPrimary, modifier = Modifier.size(18.dp))
            }
        }
    }
}

@Composable
fun AutoWhySheet(state: AutoState?, current: dev.yzewe.rynet.data.Selection?, onPick: (dev.yzewe.rynet.data.Selection) -> Unit, onCheck: () -> Unit, onSettings: () -> Unit, onDismiss: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val st = state ?: AutoState()
    val list = rememberLazyListState()
    AppSheet(
        title = stringResource(R.string.auto_why_title),
        onDismiss = onDismiss,
        topDivider = list.canScrollBackward,
        bottomDivider = list.canScrollForward,
        animateHeight = true,
        footer = {
            Row(Modifier.sheetFooter(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                CircleIconButton(Glyph.Auto, stringResource(R.string.auto_settings), onSettings, size = 56.dp, container = c.inner)
                PillButton(
                    if (st.running) stringResource(R.string.auto_checking) else stringResource(R.string.auto_check_now),
                    onCheck,
                    Modifier.weight(1f),
                    enabled = !st.running,
                    accent = false,
                    container = c.inner,
                    contentColor = c.onSurface,
                    leading = { BusyIcon(st.running, Glyph.Refresh) }
                )
            }
        }
    ) {
        LazyColumn(state = list, contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(Segments.Gap)) {
            item(key = "net") { NetCard(st) }
            if (st.candidates.isNotEmpty()) {
                item(key = "title") {
                    Header(stringResource(R.string.auto_candidates) + if (st.total > 0) stringResource(R.string.auto_candidates_count, st.candidates.count { it.pool }, st.total) else "")
                }
                itemsIndexed(st.candidates, key = { _, it -> it.sub + "\u001f" + it.profile }) { i, x ->
                    CandidateRow(x, best = x.selection == (st.chosen ?: current), shape = Segments.shape(i, st.candidates.size)) { onPick(x.selection) }
                }
            }
        }
    }
}

@Composable
private fun NetCard(st: AutoState) {
    val c = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().clip(MaterialTheme.shapes.extraLarge).background(c.card).padding(16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.auto_network) + st.network.takeIf { it.isNotBlank() }?.let { " · $it" }.orEmpty(),
                style = MaterialTheme.typography.titleSmall,
                color = c.onSurface,
                modifier = Modifier.weight(1f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            if (st.at > 0) {
                val (label, bg, fg) = when (st.mode) {
                    NetMode.Whitelist -> Triple(stringResource(R.string.auto_whitelists), c.tertiaryContainer, c.onTertiaryContainer)
                    NetMode.Offline -> Triple(stringResource(R.string.auto_no_access), c.errorContainer, c.onErrorContainer)
                    NetMode.Free -> Triple(stringResource(R.string.auto_open_internet), c.secondaryContainer, c.onSecondaryContainer)
                }
                Chip(label, container = bg, content = fg)
            }
        }
        if (st.probes.isNotEmpty()) {
            Spacer(Modifier.height(8.dp))
            Text(stringResource(R.string.auto_directly), style = MaterialTheme.typography.labelMedium, color = c.onSurfaceVariant)
            Spacer(Modifier.height(4.dp))
            st.probes.forEach { p ->
                Row(Modifier.fillMaxWidth().height(36.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(if (p.ok) Glyph.Check else Glyph.Close, null, tint = if (p.ok) c.primary else c.error, modifier = Modifier.size(20.dp))
                    Spacer(Modifier.width(10.dp))
                    Text(p.host, style = MaterialTheme.typography.bodyLarge, color = c.onSurface, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        if (p.ok) stringResource(R.string.auto_ms, p.ms) else stringResource(R.string.auto_unreachable),
                        style = MaterialTheme.typography.labelLarge,
                        color = if (p.ok) c.onSurfaceVariant else c.error
                    )
                }
            }
        } else if (st.at == 0L) {
            Spacer(Modifier.height(6.dp))
            Text(stringResource(R.string.auto_not_checked), style = MaterialTheme.typography.bodyMedium, color = c.onSurfaceVariant)
        }
    }
}

@Composable
private fun CandidateRow(x: Candidate, best: Boolean, shape: androidx.compose.ui.graphics.Shape, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val off = !x.ok || !x.pool
    Row(
        Modifier.fillMaxWidth().heightIn(min = 60.dp).clip(shape).background(if (best) c.secondaryContainer else c.card).clickable(onClick = onClick)
            .alpha(if (off) 0.6f else 1f).padding(start = 12.dp, end = 16.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        FlagIcon(x.flag, Modifier.size(width = 36.dp, height = 27.dp), MaterialTheme.shapes.small)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(x.name.ifBlank { x.profile }, style = MaterialTheme.typography.bodyLarge, color = if (best) c.onSecondaryContainer else c.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                listOf(
                    x.subTitle,
                    if (x.learned) stringResource(R.string.auto_restricted) else ""
                ).filter { it.isNotBlank() }.joinToString(" · "),
                style = MaterialTheme.typography.bodySmall,
                color = c.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
        val badge = when {
            !x.ok -> stringResource(R.string.auto_not_responding) to true
            else -> null
        }
        badge?.let { (t, bad) ->
            Spacer(Modifier.width(8.dp))
            Chip(t, container = if (bad) c.errorContainer else c.inner, content = if (bad) c.onErrorContainer else c.onSurfaceVariant)
        }
        if (x.ok) {
            Spacer(Modifier.width(10.dp))
            PingText(x.ms, MaterialTheme.typography.titleMediumEmphasized, short = true)
        }
    }
}

private val AUTO_INTERVALS = listOf(5, 15, 30, 0)
private val AUTO_MARGINS = listOf(30, 50, 100)

@Composable
internal fun AutoGroup(settings: Settings, onChange: (Settings) -> Unit) {
    val ctx = LocalContext.current
    val res = LocalResources.current
    var skipSheet by remember { mutableStateOf(false) }
    var wlSheet by remember { mutableStateOf(false) }
    var hosts by remember { mutableStateOf<Boolean?>(null) }
    val subs by produceState(emptyList<Sub>()) { value = withContext(Dispatchers.IO) { Subs.list(ctx) } }
    val transports by produceState(emptyList<String>()) {
        value = withContext(Dispatchers.IO) {
            val have = AutoSelect.servers(ctx).flatMap { it.second }.map(AutoSelect::transport).toSet()
            AutoSelect.TRANSPORTS.filter { it in have }
        }
    }
    val existing by produceState<Map<String, Set<String>>?>(null) { value = withContext(Dispatchers.IO) { AutoSelect.servers(ctx).associate { (sub, list) -> sub.id to list.map { it.remarks }.toSet() } } }
    val skipped = settings.autoSkip.entries.sumOf { (sub, list) -> existing?.let { e -> list.count { it in e[sub].orEmpty() } } ?: list.size }
    val on = settings.autoFeature
    Group(
        listOf(
            Item(Glyph.Auto, stringResource(R.string.auto_smart), stringResource(R.string.auto_smart_summary), on) {
                onChange(settings.copy(autoFeature = !on, autoSelect = !on))
            }
        )
    )
    Header(stringResource(R.string.auto_where))
    if (subs.size > 1) {
        Pills {
            subs.forEach { sub ->
                val use = sub.id !in settings.autoSkipSubs
                ToggleChip(sub.title, use, enabled = on, small = true) {
                    onChange(settings.copy(autoSkipSubs = if (use) settings.autoSkipSubs + sub.id else settings.autoSkipSubs - sub.id))
                }
            }
        }
    }
    Group(
        listOf(
            Item(Glyph.Block, stringResource(R.string.auto_excluded), if (skipped == 0) stringResource(R.string.auto_excluded_summary) else pluralStringResource(R.plurals.auto_servers, skipped, skipped), enabled = on) { skipSheet = true },
            Item(Glyph.Pin, stringResource(R.string.auto_pins), stringResource(R.string.auto_pins_summary), settings.autoPins, enabled = on) {
                onChange(settings.copy(autoPins = !settings.autoPins))
            }
        )
    )
    ChoiceBlock(
        stringResource(R.string.auto_wl_title),
        WhitelistMode.entries,
        settings.autoWhitelist,
        { res.getString(it.title) },
        {
            when (it) {
                WhitelistMode.Auto -> res.getString(R.string.auto_wl_auto_summary)
                WhitelistMode.Always -> res.getString(R.string.auto_wl_always_summary)
                WhitelistMode.Never -> res.getString(R.string.auto_wl_never_summary)
            }
        },
        enabled = on
    ) { onChange(settings.copy(autoWhitelist = it)) }
    Group(
        listOf(
            Item(
                Glyph.Flag,
                stringResource(R.string.auto_wl_fallback),
                listOfNotNull(stringResource(R.string.auto_wl_fallback_summary), wlSummary(settings)).joinToString("\n"),
                enabled = on
            ) { wlSheet = true }
        ) + if (settings.autoWhitelist == WhitelistMode.Auto) {
            listOf(
                Item(
                    Glyph.Home,
                    stringResource(R.string.auto_reachable),
                    stringResource(R.string.auto_reachable_summary) + "\n" + AutoSelect.hosts(settings.autoHome).joinToString(", "),
                    enabled = on
                ) { hosts = true },
                Item(
                    Glyph.Globe,
                    stringResource(R.string.auto_foreign),
                    stringResource(R.string.auto_foreign_summary) + "\n" + AutoSelect.hosts(settings.autoFree).joinToString(", "),
                    enabled = on
                ) { hosts = false }
            )
        } else {
            emptyList()
        }
    )
    ChoiceBlock(
        stringResource(R.string.auto_interval),
        AUTO_INTERVALS,
        settings.autoInterval.takeIf { it in AUTO_INTERVALS } ?: 15,
        { if (it == 0) res.getString(R.string.auto_interval_failure) else res.getString(R.string.auto_interval_min, it) },
        enabled = on
    ) { onChange(settings.copy(autoInterval = it)) }
    ChoiceBlock(
        stringResource(R.string.auto_margin),
        AUTO_MARGINS,
        settings.autoMargin.takeIf { it in AUTO_MARGINS } ?: 50,
        { res.getString(R.string.auto_ms, it) },
        enabled = on
    ) { onChange(settings.copy(autoMargin = it)) }
    Group(
        listOf(
            Item(Glyph.Speed, stringResource(R.string.auto_speed), stringResource(R.string.auto_speed_summary), settings.autoSpeed, enabled = on) { onChange(settings.copy(autoSpeed = !settings.autoSpeed)) },
            Item(Glyph.Tower, stringResource(R.string.auto_save_data), stringResource(R.string.auto_save_data_summary), settings.autoSaveData, enabled = on) { onChange(settings.copy(autoSaveData = !settings.autoSaveData)) },
            Item(Glyph.Bell, stringResource(R.string.auto_notify), stringResource(R.string.auto_notify_summary), settings.autoNotify, enabled = on) { onChange(settings.copy(autoNotify = !settings.autoNotify)) }
        )
    )
    val choice = transports + settings.autoTransports.filter { it !in transports }
    if (choice.size > 1 || settings.autoTransports.isNotEmpty()) {
        Header(stringResource(R.string.auto_transport))
        Pills {
            choice.forEach { t ->
                val picked = t in settings.autoTransports
                ToggleChip(t, picked, enabled = on, small = true) {
                    onChange(settings.copy(autoTransports = if (picked) settings.autoTransports - t else settings.autoTransports + t))
                }
            }
        }
    }
    if (skipSheet) AutoSkipSheet(settings, onChange) { skipSheet = false }
    if (wlSheet) AutoWlSheet(settings, onChange) { wlSheet = false }
    hosts?.let { home ->
        HostsDialog(
            if (home) stringResource(R.string.auto_reachable) else stringResource(R.string.auto_foreign),
            if (home) settings.autoHome else settings.autoFree,
            if (home) Settings.AUTO_HOME else Settings.AUTO_FREE,
            onDismiss = { hosts = null }
        ) { text ->
            onChange(if (home) settings.copy(autoHome = text) else settings.copy(autoFree = text))
            hosts = null
        }
    }
}

@Composable
private fun Pills(content: @Composable () -> Unit) {
    FlowRow(
        Modifier.fillMaxWidth().padding(bottom = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp)
    ) { content() }
}

@Composable
internal fun ToggleChip(text: String, on: Boolean, enabled: Boolean = true, small: Boolean = false, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val bg by animateColorAsState(
        if (on) {
            c.secondaryContainer
        } else if (small) {
            c.card
        } else {
            c.inner
        },
        MaterialTheme.motionScheme.fastEffectsSpec(),
        label = "chip"
    )
    val alpha by animateFloatAsState(if (enabled) 1f else 0.38f, Springs.effects(), label = "chipAlpha")
    val src = remember { MutableInteractionSource() }
    Row(
        Modifier.reflow().height(if (small) 32.dp else 40.dp).alpha(alpha).pressSquish(src, 0.95f).remoteFocus(src, if (small) RoundedCornerShape(12.dp) else MaterialTheme.shapes.medium, inward = true).clip(if (small) RoundedCornerShape(12.dp) else MaterialTheme.shapes.medium).background(bg)
            .clickable(src, PressIndication, enabled = enabled, onClick = hapticOnClick(onClick = onClick)).padding(horizontal = if (small) 12.dp else 14.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        AnimatedVisibility(
            on,
            enter = expandHorizontally(Springs.spatial()) + scaleIn(Springs.bouncy(), 0.4f) + fadeIn(Springs.effects()),
            exit = shrinkHorizontally(Springs.spatial()) + scaleOut(targetScale = 0.4f) + fadeOut(Springs.effects())
        ) { Icon(Glyph.Check, null, tint = c.onSecondaryContainer, modifier = Modifier.padding(end = 6.dp).size(18.dp)) }
        Text(text, style = MaterialTheme.typography.labelLarge, color = if (on) c.onSecondaryContainer else c.onSurfaceVariant, maxLines = 1)
    }
}

@Composable
private fun LoadingBox() {
    Box(Modifier.fillMaxWidth().height(160.dp), contentAlignment = Alignment.Center) { LoadingIndicator() }
}

@Composable
private fun SubCheck(title: String, on: Boolean, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(top = 8.dp).clip(MaterialTheme.shapes.large).clickable(onClick = onClick).padding(end = 8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(title, style = PageType.header, color = MaterialTheme.colorScheme.primary, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        Checkbox(checked = on, onCheckedChange = null, modifier = Modifier.padding(horizontal = 12.dp))
    }
}

@Composable
private fun ServerCheck(p: Profile, on: Boolean, shape: androidx.compose.ui.graphics.Shape, restricted: Boolean = false, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(shape).background(c.card).clickable(onClick = onClick).padding(start = 12.dp, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        FlagIcon(p.flag, Modifier.size(width = 36.dp, height = 27.dp), MaterialTheme.shapes.small)
        Spacer(Modifier.width(12.dp))
        Text(p.name, style = MaterialTheme.typography.bodyLarge, color = c.onSurface, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (restricted) Chip(stringResource(R.string.auto_restricted), container = c.tertiaryContainer, content = c.onTertiaryContainer)
        Checkbox(checked = on, onCheckedChange = null, modifier = Modifier.padding(horizontal = 12.dp))
    }
}

@Composable
private fun AutoSkipSheet(settings: Settings, onChange: (Settings) -> Unit, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    val groups by produceState<List<Pair<Sub, List<Profile>>>?>(null) { value = withContext(Dispatchers.IO) { AutoSelect.servers(ctx) } }
    val passed by produceState(emptySet<String>()) { value = withContext(Dispatchers.IO) { AutoSelect.passed(ctx) } }
    var current by remember { mutableStateOf(settings) }
    LaunchedEffect(groups) {
        groups?.let { g ->
            val spread = AutoSelect.withMembers(current, g)
            val names = g.associate { (sub, list) -> sub.id to list.flatMap { p -> listOf(p.remarks) + p.members.map { it.remarks } }.toSet() }
            val pruned = spread.copy(autoSkip = spread.autoSkip.mapNotNull { (sub, list) -> names[sub]?.let { n -> list.filter { it in n }.takeIf { it.isNotEmpty() }?.let { sub to it } } }.toMap())
            if (pruned != current) {
                current = pruned
                onChange(pruned)
            }
        }
    }
    val list = rememberLazyListState()
    AppSheet(
        title = stringResource(R.string.auto_excluded),
        onDismiss = onDismiss,
        topDivider = list.canScrollBackward,
        fillMaxHeight = groups != null,
        animateHeight = true
    ) {
        val g = groups
        if (g == null) {
            LoadingBox()
            return@AppSheet
        }
        LazyColumn(state = list, contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(Segments.Gap)) {
            g.forEach { (sub, servers) ->
                val all = servers.isNotEmpty() && servers.all { it.remarks in current.autoSkipped(sub.id) }
                item(key = "h" + sub.id) {
                    SubCheck(sub.title, all) {
                        current = current.autoSkipAll(sub.id, servers.map { it.remarks }, !all)
                        onChange(current)
                    }
                }
                itemsIndexed(servers, key = { _, p -> sub.id + "\u001f" + p.remarks }) { i, p ->
                    val skip = p.remarks in current.autoSkipped(sub.id)
                    ServerCheck(p, skip, Segments.shape(i, servers.size), restricted = AutoSelect.sig(p) in passed) {
                        current = current.autoSkip(sub.id, p.remarks, !skip)
                        onChange(current)
                    }
                }
            }
        }
    }
}

@Composable
private fun wlSummary(s: Settings): String? {
    val subs = s.autoWlSubs.size
    val servers = s.autoWl.values.sumOf { it.size }
    return listOfNotNull(
        subs.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.auto_subscriptions, it, it) },
        servers.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.auto_servers, it, it) }
    ).joinToString(", ").ifEmpty { null }
}

@Composable
private fun AutoWlSheet(settings: Settings, onChange: (Settings) -> Unit, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    val c = MaterialTheme.colorScheme
    val groups by produceState<List<Pair<Sub, List<Profile>>>?>(null) { value = withContext(Dispatchers.IO) { AutoSelect.servers(ctx) } }
    var current by remember { mutableStateOf(settings) }
    val list = rememberLazyListState()
    fun set(s: Settings) {
        current = s
        onChange(s)
    }
    LaunchedEffect(groups) { groups?.let { g -> AutoSelect.withMembers(current, g).takeIf { it != current }?.let(::set) } }
    AppSheet(
        title = stringResource(R.string.auto_wl_fallback),
        onDismiss = onDismiss,
        topDivider = list.canScrollBackward,
        fillMaxHeight = true
    ) {
        val g = groups
        if (g == null) {
            LoadingBox()
            return@AppSheet
        }
        LazyColumn(state = list, contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(Segments.Gap)) {
            item(key = "about") {
                Text(
                    stringResource(R.string.auto_wl_about),
                    style = PageType.rowSummary,
                    color = c.onSurfaceVariant,
                    modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 4.dp)
                )
            }
            g.forEach { (sub, servers) ->
                val whole = sub.id in current.autoWlSubs
                item(key = "h" + sub.id) {
                    SubCheck(sub.title, whole) { set(current.autoWlSub(sub.id, !whole)) }
                }
                itemsIndexed(servers, key = { _, p -> sub.id + "\u001f" + p.remarks }) { i, p ->
                    val on = current.isAutoWl(sub.id, p.remarks)
                    ServerCheck(p, on, Segments.shape(i, servers.size)) {
                        set(
                            if (whole) {
                                servers.filter { it.remarks != p.remarks }
                                    .fold(current.autoWlSub(sub.id, false)) { acc, o -> acc.autoWlServer(sub.id, o.remarks, true) }
                            } else {
                                current.autoWlServer(sub.id, p.remarks, !on)
                            }
                        )
                    }
                }
            }
        }
    }
}

@Composable
internal fun HostsDialog(title: String, current: String, default: String, onDismiss: () -> Unit, onSave: (String) -> Unit) {
    var text by rememberSaveable { mutableStateOf(AutoSelect.hosts(current).joinToString("\n")) }
    val valid = AutoSelect.hosts(text).let { h -> h.isNotEmpty() && h.all { Regex("""^(https?://)?[\w.-]+\.[a-z]{2,}(/\S*)?$""", RegexOption.IGNORE_CASE).matches(it) } }
    AppSheet(
        title,
        onDismiss,
        imePadding = true,
        footer = {
            SheetButtons {
                PillButton(stringResource(R.string.auto_hosts_default), { text = AutoSelect.hosts(default).joinToString("\n") }, Modifier.weight(1f), accent = false, padding = 12.dp)
                PillButton(stringResource(R.string.auto_save), { onSave(AutoSelect.hosts(text).joinToString(", ")) }, Modifier.weight(1f), enabled = valid, padding = 12.dp)
            }
        }
    ) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = 8.dp)) {
            MonoField(text, { text = it }, error = !valid, keyboard = KeyboardType.Uri, lines = 3..Int.MAX_VALUE)
        }
    }
}
