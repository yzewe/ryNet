package dev.yzewe.rynet.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.sp
import androidx.compose.material3.TextButton
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import dev.yzewe.rynet.data.Service
import dev.yzewe.rynet.data.ServiceCheck
import dev.yzewe.rynet.data.ServiceCheck.Access
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledIconToggleButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.core.Native
import dev.yzewe.rynet.data.Endpoints
import dev.yzewe.rynet.data.Pings
import dev.yzewe.rynet.data.Profile
import dev.yzewe.rynet.data.SpeedTest
import dev.yzewe.rynet.data.objects
import dev.yzewe.rynet.data.text
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONObject

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ServerDetails(
    p: Profile,
    ping: Int?,
    error: String?,
    pinging: Boolean,
    selected: Boolean,
    onCheck: () -> Unit,
    onDismiss: () -> Unit,
    waiting: Boolean = false,
    onSpeed: (() -> Unit)? = null,
    edit: ServerEdit? = null,
    prefs: ServerPrefs? = null,
    connected: Boolean = false,
    onDisconnect: (() -> Unit)? = null,
    onConnect: () -> Unit
) {
    val c = MaterialTheme.colorScheme
    val ctx = LocalContext.current
    var close by remember { mutableLongStateOf(0L) }
    var connect by remember { mutableStateOf(false) }
    var disconnect by remember { mutableStateOf(false) }
    var speedNext by remember { mutableStateOf(false) }
    LaunchedEffect(speedNext) {
        if (!speedNext) return@LaunchedEffect
        delay(220)
        onSpeed?.invoke()
    }
    var config by remember { mutableStateOf(false) }
    var dns by remember { mutableStateOf(false) }
    val scroll = rememberScrollState()
    val speed = remember(p.name) { SpeedTest.history(ctx).firstOrNull { it.name == p.name } }
    if (config) ConfigSheet(p, prefs?.source) { config = false }
    val pinned = prefs != null && p.remarks in prefs.pinned
    val serverDns = prefs?.dns?.get(p.remarks).orEmpty()
    if (dns && prefs != null) ServerDnsDialog(p.name, serverDns, onConfirm = { prefs.onDns(p, it) }, onDismiss = { dns = false })
    AppSheet(
        title = stringResource(R.string.servers_server),
        onDismiss = {
            if (disconnect) onDisconnect?.invoke() else if (connect) onConnect()
            onDismiss()
        },
        topDivider = scroll.canScrollBackward,
        bottomDivider = scroll.canScrollForward,
        dismissRequestId = close,
        footer = {
            Row(Modifier.sheetFooter()) {
                val connectNow: () -> Unit = {
                    connect = true
                    close++
                }
                when {
                    connected && onDisconnect != null -> PillButton(
                        stringResource(R.string.servers_disconnect),
                        {
                            disconnect = true
                            close++
                        },
                        Modifier.weight(1f),
                        accent = false
                    )

                    selected -> Row(
                        Modifier
                            .weight(1f)
                            .height(ButtonDefaults.MediumContainerHeight)
                            .clip(RoundedCornerShape(50))
                            .background(c.secondaryContainer),
                        horizontalArrangement = Arrangement.Center,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Icon(Glyph.Check, null, tint = c.onSecondaryContainer, modifier = Modifier.size(20.dp))
                        Spacer(Modifier.width(ButtonDefaults.iconSpacingFor(ButtonDefaults.MediumContainerHeight)))
                        Text(stringResource(R.string.servers_selected), color = c.onSecondaryContainer, style = MaterialTheme.typography.labelLarge, maxLines = 1)
                    }

                    else -> PillButton(stringResource(R.string.servers_connect), connectNow, Modifier.weight(1f), enabled = p.supported)
                }
            }
        }
    ) {
        Column(
            Modifier.verticalScroll(scroll).padding(horizontal = 16.dp).padding(bottom = 8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                FlagIcon(p.flag, Modifier.size(width = 64.dp, height = 48.dp), MaterialTheme.shapes.large)
                Spacer(Modifier.width(16.dp))
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(p.name, color = c.onSurface, style = MaterialTheme.typography.titleLargeEmphasized, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Text(listOfNotNull(p.kind, p.description).joinToString(" · "), color = c.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            }
            if (p.supported) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Segments.Gap)) {
                    Stat(
                        Glyph.Bolt,
                        c.primary,
                        stringResource(R.string.servers_ms),
                        Segments.row(0, 3),
                        Modifier.weight(1f),
                        ready = ping != null && ping >= 0,
                        value = { if (ping != null && ping >= 0) PingText(ping, MaterialTheme.typography.titleLargeEmphasized, short = true) else Text("—", style = MaterialTheme.typography.titleLargeEmphasized, color = c.outline) },
                        trailing = {
                            if (waiting) {
                                LoadingIndicator(Modifier.size(24.dp), color = c.primary)
                            } else {
                                Icon(Glyph.Refresh, stringResource(R.string.servers_check), tint = c.onSurfaceVariant, modifier = Modifier.size(20.dp).clip(RoundedCornerShape(50)).clickable(enabled = !pinging, onClick = onCheck))
                            }
                        }
                    )
                    Stat(Glyph.Down, c.primary, stringResource(R.string.servers_mbps), Segments.row(1, 3), Modifier.weight(1f), ready = (speed?.download ?: 0.0) > 0, value = { StatValue(speed?.download?.takeIf { it > 0 }?.let(::mbps)) })
                    Stat(Glyph.Up, c.tertiary, stringResource(R.string.servers_mbps), Segments.row(2, 3), Modifier.weight(1f), ready = (speed?.upload ?: 0.0) > 0, value = { StatValue(speed?.upload?.takeIf { it > 0 }?.let(::mbps)) })
                }
            }
            val problem = when {
                !p.supported -> p.reason?.let { if ("не поддерживается" in it || "not supported" in it) it else stringResource(R.string.servers_not_supported_reason, it) } ?: stringResource(R.string.servers_not_supported)
                ping == Pings.FAILED -> error
                ping == Pings.TIMEOUT -> error ?: stringResource(R.string.servers_ping_timeout)
                else -> null
            }
            AnimatedVisibility(problem != null) { NoticeBlock(Glyph.Close, problem.orEmpty(), error = true) }
            val pair = prefs == null
            if (p.supported) {
                Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(if (pair) Segments.Gap else 8.dp)) {
                    Action(Glyph.Bolt, stringResource(R.string.servers_ping), Modifier.weight(1f), enabled = !pinging, onClick = onCheck)
                    if (onSpeed != null) {
                        Action(Glyph.Speed, stringResource(R.string.servers_speed), Modifier.weight(if (pair) 2f else 1f)) {
                            speedNext = true
                            close++
                        }
                    }
                    if (prefs != null) {
                        Action(Glyph.Pin, if (pinned) stringResource(R.string.servers_pinned_state) else stringResource(R.string.servers_pin), Modifier.weight(1f), checked = pinned, toggle = true) { prefs.onPin(p, !pinned) }
                        Action(Glyph.Globe, dnsName(serverDns), Modifier.weight(1f)) { dns = true }
                    }
                }
            }
            val source = prefs?.source
            if (p.supported && source != null && prefs.services.isNotEmpty()) ServicesBlock(p, prefs.sub, prefs.services, source)
            val rows = listOfNotNull<@Composable (Shape) -> Unit>(
                { shape -> NameRow(p.name, shape) },
                source?.let { { shape -> LinkRow(Glyph.Info, stringResource(R.string.servers_configuration), stringResource(R.string.servers_configuration_hint), shape) { config = true } } },
                p.link?.let { link -> { shape -> ShareRow(p.name, link, shape) } }
            )
            if (rows.isNotEmpty()) {
                Column(verticalArrangement = Arrangement.spacedBy(Segments.Gap)) {
                    rows.forEachIndexed { i, r -> r(Segments.shape(i, rows.size)) }
                }
            }
            if (edit != null) EditActions(p, edit, then = { close++ })
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ServicesBlock(p: Profile, sub: String?, services: List<Service>, source: () -> String?) {
    val c = MaterialTheme.colorScheme
    val ctx = LocalContext.current
    var found by remember(p.remarks, p.link) { mutableStateOf(ServiceCheck.cached(p)) }
    var running by remember(p.remarks, p.link) { mutableStateOf(emptyList<Service>()) }
    var round by remember(p.remarks, p.link) { mutableIntStateOf(0) }
    LaunchedEffect(round, services) {
        running = if (round > 0) services else services.filter { it.probe !in found }
        if (running.isEmpty()) return@LaunchedEffect
        found = withContext(Dispatchers.IO) { source()?.let { ServiceCheck.run(ctx, sub, it, p, running) } } ?: found
        running = emptyList()
    }
    val shown = remember(services, found) { ServiceCheck.shown(services, found) }
    Column(Modifier.fillMaxWidth().clip(MaterialTheme.shapes.extraLarge).background(c.card).padding(start = 12.dp, end = 4.dp, top = 4.dp, bottom = 12.dp)) {
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
            Spacer(Modifier.width(4.dp))
            Text(stringResource(R.string.servers_services), style = MaterialTheme.typography.titleMedium, color = c.onSurface)
            if (running.isEmpty() && services.any { it.probe in shown }) {
                Spacer(Modifier.width(8.dp))
                Text(stringResource(R.string.servers_services_count, services.count { shown[it.probe] == Access.Open }, services.size), style = MaterialTheme.typography.bodyMedium, color = c.onSurfaceVariant)
            }
            Spacer(Modifier.weight(1f))
            TextButton(onClick = { round++ }, enabled = running.isEmpty()) { Text(stringResource(R.string.servers_check)) }
        }
        ServiceGrid(services, Modifier.padding(end = 8.dp)) { s, cell ->
            val busy = s in running
            val access = if (busy) null else shown[s.probe]
            ServiceChip(s, cell, dim = access == Access.Blocked) {
                AnimatedContent(
                    access,
                    transitionSpec = { (scaleIn(spring(0.45f, 600f), 0.4f) + fadeIn()) togetherWith fadeOut() },
                    contentAlignment = Alignment.Center,
                    label = "badge"
                ) { a ->
                    when (a) {
                        null -> if (busy) LoadingIndicator(Modifier.size(14.dp), color = c.primary)
                        Access.Open -> ServiceBadge(Glyph.Check, c.primary, c.onPrimary, stringResource(R.string.servers_services_open))
                        Access.Blocked -> ServiceBadge(Glyph.Close, c.errorContainer, c.onErrorContainer, stringResource(R.string.servers_services_blocked))
                        Access.Silent, Access.Unknown -> ServiceBadge(null, c.outlineVariant, c.onSurfaceVariant, stringResource(R.string.servers_services_unknown))
                    }
                }
            }
        }
    }
}

@Composable
internal fun ServiceChip(s: Service, modifier: Modifier, container: Color = MaterialTheme.colorScheme.surfaceContainerHighest, content: Color = MaterialTheme.colorScheme.onSurface, dim: Boolean = false, height: Dp = 44.dp, onClick: (() -> Unit)? = null, badge: @Composable () -> Unit) {
    val alpha by animateFloatAsState(if (dim) 0.55f else 1f, label = "dim")
    val fg = content.copy(alpha = alpha)
    val bg by animateColorAsState(container, Springs.effects(), label = "chip")
    val src = remember { MutableInteractionSource() }
    Row(
        modifier.height(height).clip(RoundedCornerShape(50)).background(bg)
            .then(if (onClick != null) Modifier.remoteFocus(src, RoundedCornerShape(50), inward = true).clickable(src, ripple(), onClick = onClick) else Modifier)
            .padding(start = 10.dp, end = 12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(Modifier.size(width = 31.dp, height = 28.dp)) {
            Box(Modifier.align(Alignment.CenterStart)) { ServiceIcon(s, fg, 20.dp) }
            Box(Modifier.size(14.dp).align(Alignment.BottomEnd)) { badge() }
        }
        Spacer(Modifier.width(6.dp))
        BasicText(
            s.title,
            style = MaterialTheme.typography.labelLarge.copy(color = fg),
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
            autoSize = TextAutoSize.StepBased(minFontSize = 11.sp, maxFontSize = MaterialTheme.typography.labelLarge.fontSize),
            modifier = Modifier.weight(1f)
        )
    }
}

@Composable
internal fun ServiceBadge(icon: ImageVector?, bg: Color, fg: Color, label: String?, size: Dp = 14.dp) {
    Box(Modifier.size(size).clip(RoundedCornerShape(50)).background(bg).semantics { if (label != null) contentDescription = label }, contentAlignment = Alignment.Center) {
        val side = size * 0.64f
        if (icon != null) Icon(icon, null, tint = fg, modifier = Modifier.size(side)) else BasicText("?", style = MaterialTheme.typography.labelSmall.copy(color = fg, fontSize = side.value.sp))
    }
}

@Composable
internal fun dnsName(dns: String) = when {
    dns.isEmpty() -> "DNS"
    dns == Endpoints.DNS_GOOGLE -> "Google"
    else -> DNS_PRESETS.firstOrNull { it.second == dns }?.first ?: stringResource(R.string.servers_custom_dns)
}

@Composable
private fun StatValue(v: String?) {
    Text(v ?: "—", style = MaterialTheme.typography.titleLargeEmphasized.merge(TextStyle(fontFeatureSettings = "tnum")), color = if (v == null) MaterialTheme.colorScheme.outline else MaterialTheme.colorScheme.onSurface, maxLines = 1)
}

@Composable
private fun Stat(icon: ImageVector, tint: Color, unit: String, shape: Shape, modifier: Modifier, ready: Boolean, value: @Composable () -> Unit, trailing: (@Composable () -> Unit)? = null) {
    Column(modifier.clip(shape).background(MaterialTheme.colorScheme.card).padding(horizontal = 14.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, tint = tint, modifier = Modifier.size(16.dp).popOnChange(ready))
            Spacer(Modifier.width(4.dp))
            Text(unit, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
        }
        Row(Modifier.fillMaxWidth().heightIn(min = 28.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) { value() }
            trailing?.invoke()
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Action(icon: ImageVector, label: String, modifier: Modifier, enabled: Boolean = true, checked: Boolean = false, toggle: Boolean = false, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val src = remember { MutableInteractionSource() }
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        FilledIconToggleButton(
            checked = checked,
            onCheckedChange = { onClick() },
            enabled = enabled,
            interactionSource = src,
            modifier = Modifier.size(width = 72.dp, height = 56.dp),
            shapes = IconButtonDefaults.toggleableShapes(),
            colors = IconButtonDefaults.filledIconToggleButtonColors(
                containerColor = c.secondaryContainer,
                contentColor = c.onSecondaryContainer,
                checkedContainerColor = c.primary,
                checkedContentColor = c.onPrimary
            )
        ) { LiveIcon(icon, if (toggle) checked else null, src, LocalContentColor.current) }
        Text(label, style = MaterialTheme.typography.labelMedium, color = c.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun LinkRow(icon: ImageVector, title: String, subtitle: String?, shape: Shape, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val src = remember { MutableInteractionSource() }
    Row(
        Modifier.fillMaxWidth().heightIn(min = 64.dp).clip(shape).background(c.card).clickable(src, ripple(), onClick = onClick).padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        RowIcon(icon, src)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, color = c.onSurface)
            subtitle?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = c.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
        Icon(Glyph.ArrowRight, null, tint = c.onSurfaceVariant)
    }
}

@Composable
private fun RowIcon(icon: ImageVector, source: InteractionSource = remember { MutableInteractionSource() }) {
    androidx.compose.foundation.layout.Box(
        Modifier.size(40.dp).clip(RoundedCornerShape(12.dp)).background(MaterialTheme.colorScheme.secondaryContainer),
        contentAlignment = Alignment.Center
    ) { LiveIcon(icon, null, source, MaterialTheme.colorScheme.onSecondaryContainer, size = 22.dp) }
}

@Composable
private fun NameRow(name: String, shape: Shape) {
    val clipboard = LocalClipboardManager.current
    InfoRow(Glyph.Tag, stringResource(R.string.servers_name_label), name, shape, TextOverflow.MiddleEllipsis) {
        CopyIcon(stringResource(R.string.servers_copy_name)) { clipboard.setText(AnnotatedString(name)) }
    }
}

@Composable
private fun ShareRow(name: String, link: String, shape: Shape) {
    val ctx = LocalContext.current
    val clipboard = LocalClipboardManager.current
    var qr by remember { mutableStateOf(false) }
    if (qr) QrSheet(name, link) { qr = false }
    val shown = link.substringBefore("://") + "://" + link.substringAfter("://").substringAfter('@').substringBefore('?').substringBefore('#').substringBefore('/')
    InfoRow(Glyph.Link, stringResource(R.string.servers_link), shown, shape) {
        PlainIcon(Glyph.Qr, stringResource(R.string.servers_qr_code)) { qr = true }
        CopyIcon(stringResource(R.string.servers_copy_link)) { clipboard.setText(AnnotatedString(link)) }
        PlainIcon(Glyph.Share, stringResource(R.string.servers_share)) { ctx.shareText(link, name) }
    }
}

@Composable
private fun InfoRow(icon: ImageVector, title: String, text: String, shape: Shape, overflow: TextOverflow = TextOverflow.Ellipsis, buttons: @Composable () -> Unit) {
    val c = MaterialTheme.colorScheme
    Row(
        Modifier.fillMaxWidth().heightIn(min = 64.dp).clip(shape).background(c.card).padding(start = 12.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        RowIcon(icon)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, color = c.onSurface)
            Text(text, style = MaterialTheme.typography.bodyMedium, color = c.onSurfaceVariant, maxLines = 1, overflow = overflow)
        }
        buttons()
    }
}

@Composable
private fun PlainIcon(icon: ImageVector, label: String, tint: Color = MaterialTheme.colorScheme.onSurfaceVariant, onClick: () -> Unit) =
    CircleIconButton(icon, label, onClick, container = Color.Transparent, tint = tint)

private class ConfigRow(val key: String, val value: String, val mono: Boolean, val secret: Boolean, val copy: Boolean)
private class ConfigGroup(val title: String, val rows: List<ConfigRow>)
private class Config(val groups: List<ConfigGroup>, val json: String?, val error: String?)

private fun parseConfig(s: String): Config {
    val o = JSONObject(s)
    val groups = o.optJSONArray("groups").objects().map { g ->
        ConfigGroup(g.optString("title"), g.optJSONArray("rows").objects().map { ConfigRow(it.optString("k"), it.optString("v"), it.optBoolean("mono"), it.optBoolean("secret"), it.optBoolean("copy") || it.optBoolean("secret")) })
    }
    return Config(groups, o.optString("json").takeIf { !o.isNull("json") && it.isNotBlank() }, null)
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ConfigSheet(p: Profile, source: (() -> String?)?, onDismiss: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val clipboard = LocalClipboardManager.current
    val scroll = rememberScrollState()
    val noSub = stringResource(R.string.servers_no_subscription)
    val config by produceState<Config?>(null, p.remarks) {
        value = withContext(Dispatchers.IO) {
            val file = source?.invoke() ?: return@withContext Config(emptyList(), null, noSub)
            runCatching { parseConfig(Native.details(file, p.remarks)) }.getOrElse { Config(emptyList(), null, it.text()) }
        }
    }
    AppSheet(title = stringResource(R.string.servers_configuration), onDismiss = onDismiss, topDivider = scroll.canScrollBackward, fillMaxHeight = true) {
        Column(Modifier.verticalScroll(scroll).padding(horizontal = 16.dp).padding(bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            val cfg = config
            when {
                cfg == null -> LoadingIndicator(Modifier.align(Alignment.CenterHorizontally).padding(32.dp), color = c.primary)

                cfg.error != null -> NoticeBlock(Glyph.Close, cfg.error, error = true)

                else -> {
                    cfg.groups.forEach { g ->
                        val rows = g.rows.filter { it.value.isNotBlank() }
                        if (rows.isEmpty()) return@forEach
                        Column {
                            Text(g.title, style = PageType.header, color = c.primary, modifier = Modifier.padding(top = 8.dp, bottom = 12.dp))
                            Column(verticalArrangement = Arrangement.spacedBy(Segments.Gap)) {
                                rows.forEachIndexed { i, r -> ConfigLine(r, Segments.shape(i, rows.size)) { clipboard.setText(AnnotatedString(r.value)) } }
                            }
                        }
                    }
                    cfg.json?.let { JsonCard(it) { clipboard.setText(AnnotatedString(it)) } }
                }
            }
        }
    }
}

@Composable
private fun ConfigLine(r: ConfigRow, shape: Shape, onCopy: () -> Unit) {
    val c = MaterialTheme.colorScheme
    var shown by remember { mutableStateOf(false) }
    val value = if (r.secret && !shown) "•".repeat(8) + r.value.takeLast(4) else r.value
    val valueStyle = if (r.mono) MaterialTheme.typography.bodyMedium.merge(TextStyle(fontFamily = FontFamily.Monospace)) else MaterialTheme.typography.bodyLarge
    BoxWithConstraints {
        val compact = maxWidth < 340.dp
        Row(
            Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(shape).background(c.card).padding(start = 16.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            if (compact) {
                Column(Modifier.weight(1f).padding(end = 8.dp, top = 2.dp, bottom = 2.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(r.key, style = MaterialTheme.typography.labelMedium, color = c.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(value, color = c.onSurface, maxLines = if (r.secret && !shown) 1 else 3, overflow = TextOverflow.Ellipsis, style = valueStyle)
                }
            } else {
                Text(r.key, style = MaterialTheme.typography.labelLarge, color = c.onSurfaceVariant, modifier = Modifier.widthIn(min = 112.dp, max = 152.dp).padding(end = 12.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    value,
                    color = c.onSurface,
                    maxLines = if (r.secret && !shown) 1 else 3,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f).padding(end = 8.dp),
                    style = valueStyle
                )
            }
            if (r.secret) {
                PlainIcon(if (shown) Glyph.EyeOff else Glyph.Eye, stringResource(R.string.servers_show)) { shown = !shown }
            }
            if (r.copy) CopyIcon(onCopy = onCopy)
        }
    }
}

@Composable
private fun CopyIcon(label: String = stringResource(R.string.servers_copy), onCopy: () -> Unit) {
    var done by remember { mutableStateOf(false) }
    LaunchedEffect(done) {
        if (done) {
            delay(1400)
            done = false
        }
    }
    PlainIcon(if (done) Glyph.Check else Glyph.Copy, label, if (done) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant) {
        onCopy()
        done = true
    }
}

@Composable
private fun JsonCard(json: String, onCopy: () -> Unit) {
    val c = MaterialTheme.colorScheme
    var open by remember { mutableStateOf(false) }
    val lines = json.lines()
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(Segments.Outer)).background(c.card).animateContentSize().padding(start = 16.dp, end = 4.dp, top = 4.dp, bottom = 16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.servers_config_json), style = MaterialTheme.typography.titleSmall, color = c.onSurface, modifier = Modifier.weight(1f))
            CopyIcon(onCopy = onCopy)
            PlainIcon(if (open) Glyph.ArrowUp else Glyph.ArrowDown, if (open) stringResource(R.string.servers_collapse) else stringResource(R.string.servers_expand)) { open = !open }
        }
        Text(
            if (open || lines.size <= 10) json else lines.take(10).joinToString("\n") + "\n…",
            style = MaterialTheme.typography.bodySmall.merge(TextStyle(fontFamily = FontFamily.Monospace)),
            color = c.onSurfaceVariant,
            modifier = Modifier.padding(end = 12.dp)
        )
    }
}
