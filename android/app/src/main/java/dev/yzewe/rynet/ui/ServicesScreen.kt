@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.ReadyService
import dev.yzewe.rynet.data.Routes
import dev.yzewe.rynet.data.Service
import dev.yzewe.rynet.data.ServiceCheck
import dev.yzewe.rynet.data.ServiceCheck.Access
import dev.yzewe.rynet.data.Services
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.byRemarks
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

@Composable
internal fun ServiceIcon(s: Service, tint: Color, size: Dp) {
    val ready = s.ready
    when {
        ready != null -> Icon(painterResource(ready.icon), null, tint = tint, modifier = Modifier.size(size))
        s.icon > 0 -> Icon(setIcon(s.icon - 1), null, tint = tint, modifier = Modifier.size(size))
        else -> Box(Modifier.size(size), contentAlignment = Alignment.Center) {
            val side = with(LocalDensity.current) { (size * 0.9f).toSp() }
            BasicText(s.title.take(1).uppercase(), style = MaterialTheme.typography.titleMedium.copy(color = tint, fontWeight = FontWeight.Bold, fontSize = side, lineHeight = side), softWrap = false)
        }
    }
}

@Composable
internal fun ServiceGrid(services: List<Service>, modifier: Modifier = Modifier, chip: @Composable (Service, Modifier) -> Unit) {
    BoxWithConstraints(modifier.fillMaxWidth()) {
        val columns = if (maxWidth < 330.dp && services.any { it.title.length > 7 }) 2 else 3
        val wide = services.indexOfFirst { it.key == ReadyService.ChatGpt.key }.let { if (it < 0) -1 else it % columns }
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            services.chunked(columns).forEach { row ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    repeat(columns) { i ->
                        val cell = Modifier.weight(if (i == wide) 1.1f else 1f)
                        row.getOrNull(i)?.let { chip(it, cell) } ?: Spacer(cell)
                    }
                }
            }
        }
    }
}

@Composable
fun ServicesScreen(settings: Settings, onChange: (Settings) -> Unit, onBack: () -> Unit) {
    val c = MaterialTheme.colorScheme
    var list by remember(settings.services) { mutableStateOf(settings.services) }
    var adding by rememberSaveable { mutableStateOf(false) }
    var editing by rememberSaveable { mutableStateOf<String?>(null) }
    var deleting by remember { mutableStateOf<Service?>(null) }
    var grabbed by remember { mutableStateOf<String?>(null) }
    fun save(new: List<Service>) {
        list = new
        onChange(settings.copy(services = new))
    }
    val rows = rememberLazyListState()
    val order = rememberReorder(rows, list.map { it.key }, { from, to -> list = list.moved(from, to) }) { save(list) }
    PageScaffold(
        stringResource(R.string.servers_services),
        onBack,
        list = rows,
        floatingActionButton = { if (list.isNotEmpty()) AddFab(stringResource(R.string.services_add)) { adding = true } },
        bottom = 96.dp
    ) {
        if (list.isEmpty()) {
            item(key = "empty") {
                EmptyPage(Glyph.Apps, stringResource(R.string.services_none), stringResource(R.string.services_none_text), stringResource(R.string.services_add), Glyph.Add) { adding = true }
            }
        }
        itemsIndexed(list, key = { _, s -> s.key }) { i, s ->
            val held = order.held == s.key || grabbed == s.key
            val shape = if (held) Segments.animated(0, 1) else Segments.animated(i, list.size)
            SettingsRow(
                shape = shape,
                onClick = if (s.ready == null) ({ editing = s.key }) else null,
                leading = { RowTile(false) { ServiceIcon(s, it, 22.dp) } },
                title = s.title,
                summary = s.host,
                oneLine = true,
                color = if (held) c.surfaceContainerHighest else c.card,
                modifier = order.row(s.key, Modifier.animateItem()).padding(bottom = Segments.Gap).then(if (held) Modifier.raised(shape) else Modifier)
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val src = remember { MutableInteractionSource() }
                    IconButton(
                        onClick = { if (s.ready == null) deleting = s else save(list - s) },
                        interactionSource = src,
                        modifier = Modifier.remoteFocus(src, CircleShape, inward = true)
                    ) { Icon(Glyph.Close, stringResource(R.string.rules_remove), tint = c.onSurfaceVariant) }
                    Handle(order.handle(s.key), grabbed == s.key, { on -> if (on) grabbed = s.key else if (grabbed == s.key) grabbed = null }, up = i > 0, down = i < list.lastIndex) { step -> save(list.moved(i, i + step)) }
                }
            }
        }
    }
    if (adding) {
        AddServiceSheet(list, ::save, onOwn = {
            adding = false
            editing = Routes.newId()
        }) { adding = false }
    }
    editing?.let { key ->
        val known = list.firstOrNull { it.key == key }
        OwnServiceSheet(known ?: Service(key), known == null, onDismiss = { editing = null }) { s ->
            save(if (known == null) list + s else list.map { if (it.key == key) s else it })
        }
    }
    deleting?.let { s ->
        DeleteDialog(stringResource(R.string.services_delete), s.title, stringResource(R.string.rules_delete), { save(list.filter { it.key != s.key }) }, { deleting = null })
    }
}

@Composable
internal fun Handle(drag: Modifier, grabbed: Boolean, onGrab: (Boolean) -> Unit, up: Boolean, down: Boolean, onStep: (Int) -> Unit) {
    val ctx = LocalContext.current
    val c = MaterialTheme.colorScheme
    val tv = remember(ctx) { isTv(ctx) }
    val label = stringResource(R.string.services_move)
    val actions = listOfNotNull(
        (stringResource(R.string.services_up) to -1).takeIf { up },
        (stringResource(R.string.services_down) to 1).takeIf { down }
    )
    val src = remember { MutableInteractionSource() }
    val remote = Modifier
        .onFocusChanged { if (!it.hasFocus) onGrab(false) }
        .onPreviewKeyEvent { e ->
            val step = when (e.key) {
                Key.DirectionUp -> -1
                Key.DirectionDown -> 1
                else -> return@onPreviewKeyEvent false
            }
            if (grabbed && e.type == KeyEventType.KeyDown && (if (step < 0) up else down)) onStep(step)
            grabbed
        }
        .remoteFocus(src, CircleShape, inward = true)
        .clickable(src, ripple()) { onGrab(!grabbed) }
    Box(
        Modifier.size(48.dp).clip(CircleShape).then(if (tv) remote else drag).semantics {
            contentDescription = label
            customActions = actions.map { (name, step) ->
                CustomAccessibilityAction(name) {
                    onStep(step)
                    true
                }
            }
        },
        contentAlignment = Alignment.Center
    ) { Icon(Glyph.Handle, null, tint = if (grabbed) c.primary else c.onSurfaceVariant) }
}

@Composable
private fun AddServiceSheet(list: List<Service>, onChange: (List<Service>) -> Unit, onOwn: () -> Unit, onDismiss: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val view = LocalView.current
    val full = list.size >= Services.MAX
    var close by remember { mutableLongStateOf(0L) }
    AppSheet(
        stringResource(R.string.services_add),
        onDismiss,
        dismissRequestId = close,
        footer = {
            SheetButtons {
                PillButton(stringResource(R.string.services_own), onOwn, Modifier.weight(1f), accent = false, enabled = !full, padding = 12.dp, leading = { Icon(Glyph.Add, null, Modifier.size(20.dp)) })
                PillButton(stringResource(R.string.servers_done), { close++ }, Modifier.weight(1f), padding = 12.dp)
            }
        }
    ) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 4.dp)) {
            ServiceGrid(remember { ReadyService.entries.map { Service(it.key) } }) { s, cell ->
                val on = list.any { it.key == s.key }
                ServiceChip(
                    s,
                    cell,
                    container = if (on) c.secondaryContainer else c.surfaceContainerHighest,
                    content = if (on) c.onSecondaryContainer else c.onSurface,
                    dim = !on && full,
                    height = 48.dp,
                    onClick = if (on || !full) {
                        {
                            view.haptic(if (on) Haptic.ToggleOff else Haptic.ToggleOn)
                            onChange(if (on) list.filter { it.key != s.key } else list + s)
                        }
                    } else {
                        null
                    }
                ) { if (on) ServiceBadge(Glyph.Check, c.primary, c.onPrimary, stringResource(R.string.services_added)) }
            }
            Reveal(full) { Text(stringResource(R.string.services_limit, Services.MAX), style = MaterialTheme.typography.bodyMedium, color = c.onSurfaceVariant, modifier = Modifier.padding(start = 4.dp, top = 12.dp)) }
        }
    }
}

@Composable
private fun OwnServiceSheet(initial: Service, fresh: Boolean, onDismiss: () -> Unit, onSave: (Service) -> Unit) {
    val c = MaterialTheme.colorScheme
    val shape = MaterialTheme.shapes.large
    var address by rememberSaveable { mutableStateOf(initial.url.removePrefix("https://").removeSuffix("/")) }
    var name by rememberSaveable { mutableStateOf(initial.name.ifEmpty { null }) }
    var icon by rememberSaveable { mutableIntStateOf(initial.icon) }
    var deny by rememberSaveable { mutableStateOf(initial.deny) }
    var typing by remember { mutableStateOf(false) }
    var close by remember { mutableLongStateOf(0L) }
    val url = remember(address) { Services.address(address) }
    val auto = remember(url) { url?.let(Services::nameOf).orEmpty() }
    val draft = Service(initial.key, name.orEmpty().trim().ifEmpty { auto }, url.orEmpty(), icon, deny.trim())
    AppSheet(
        stringResource(R.string.services_own),
        onDismiss,
        dismissRequestId = close,
        imePadding = true,
        footer = {
            SheetButtons {
                PillButton(stringResource(if (fresh) R.string.services_add_own else R.string.auto_save), {
                    onSave(draft)
                    close++
                }, Modifier.weight(1f), enabled = url != null)
            }
        }
    ) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 4.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            TextField(
                address,
                { address = it },
                singleLine = true,
                label = { Text(stringResource(R.string.services_address)) },
                isError = !typing && address.isNotBlank() && url == null,
                shape = shape,
                colors = fieldColors(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                modifier = Modifier.fillMaxWidth().onFocusChanged { typing = it.hasFocus }.remoteField(shape)
            )
            Reveal(url != null) { Trial(draft) }
            LookCard(name ?: auto, icon, SET_ICONS.size + 1, { name = it.take(Services.MAX_NAME) }, { icon = it }) { i, tint, size ->
                ServiceIcon(Service("", draft.name.ifBlank { "?" }, icon = i), tint, size)
            }
            TextField(
                deny,
                { deny = it },
                singleLine = true,
                label = { Text(stringResource(R.string.services_deny)) },
                supportingText = { Text(stringResource(R.string.services_deny_hint), color = c.onSurfaceVariant) },
                shape = shape,
                colors = fieldColors(),
                modifier = Modifier.fillMaxWidth().remoteField(shape)
            )
        }
    }
}

@Composable
private fun Trial(s: Service) {
    val ctx = LocalContext.current
    val c = MaterialTheme.colorScheme
    val server by produceState<Pair<String, String>?>(null) {
        value = withContext(Dispatchers.IO) { Subs.selection(ctx)?.let { sel -> sel.sub to sel.profile } }
    }
    val label by produceState("", server) {
        value = server?.let { (sub, profile) -> withContext(Dispatchers.IO) { Subs.servers(ctx, sub).byRemarks(profile)?.name ?: profile } }.orEmpty()
    }
    var access by remember { mutableStateOf<Access?>(null) }
    LaunchedEffect(s.url, s.deny, server) {
        val (sub, profile) = server ?: return@LaunchedEffect
        if (s.url.isEmpty()) return@LaunchedEffect
        access = null
        delay(900)
        access = withContext(Dispatchers.IO) { Subs.source(ctx, sub)?.let { ServiceCheck.ask(ctx, sub, it, profile, listOf(s))[s.probe] } } ?: Access.Unknown
    }
    if (server == null) return
    SettingsRow(
        shape = RoundedCornerShape(Segments.Outer),
        onClick = null,
        leading = {
            Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) {
                when (access) {
                    null -> LoadingIndicator(Modifier.size(24.dp), color = c.primary)
                    Access.Open -> ServiceBadge(Glyph.Check, c.primary, c.onPrimary, null, 24.dp)
                    Access.Blocked, Access.Silent -> ServiceBadge(Glyph.Close, c.errorContainer, c.onErrorContainer, null, 24.dp)
                    Access.Unknown -> ServiceBadge(null, c.outlineVariant, c.onSurfaceVariant, null, 24.dp)
                }
            }
        },
        title = stringResource(
            when (access) {
                null -> R.string.services_checking
                Access.Open -> R.string.services_opens
                Access.Blocked -> R.string.servers_services_blocked
                Access.Silent -> R.string.services_silent
                Access.Unknown -> R.string.servers_services_unknown
            }
        ),
        summary = label.takeIf { it.isNotEmpty() }?.let { stringResource(R.string.services_via, it) }
    ) {}
}
