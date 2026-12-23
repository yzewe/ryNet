package dev.yzewe.rynet.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Pings
import dev.yzewe.rynet.data.Profile
import dev.yzewe.rynet.data.RuleAction
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Sub
import dev.yzewe.rynet.data.Subs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private class Shelf(val sub: Sub, val profiles: List<Profile>, val pings: Map<String, Int>)

@Composable
private fun rememberShelves(): List<Shelf> {
    val ctx = LocalContext.current
    val shelves by produceState(emptyList<Shelf>()) {
        value = withContext(Dispatchers.IO) {
            Subs.list(ctx).map { s -> Shelf(s, runCatching { Subs.profiles(ctx, s.id) }.getOrDefault(emptyList()).filter { it.usable }, Pings.forSub(ctx, s.id).results) }.filter { it.profiles.isNotEmpty() }
        }
    }
    return shelves
}

@Composable
internal fun WhereSheet(action: RuleAction, servers: List<Selection>, onDismiss: () -> Unit, title: String = stringResource(R.string.routes_where_title), top: (@Composable (close: () -> Unit) -> Unit)? = null, onPick: (RuleAction, List<Selection>) -> Unit) {
    var close by remember { mutableLongStateOf(0L) }
    var chosen by remember { mutableStateOf(if (action == RuleAction.Server) servers else emptyList()) }
    AppSheet(title, onDismiss, dismissRequestId = close, footer = { SheetButtons { PillButton(stringResource(R.string.rules_done), { close++ }, Modifier.weight(1f)) } }) {
        ServerShelves(chosen, before = {
            top?.invoke { close++ }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(RuleAction.Proxy, RuleAction.Direct, RuleAction.Block).forEach { a ->
                    WhereTile(a, chosen.isEmpty() && a == action, Modifier.weight(1f)) {
                        onPick(a, emptyList())
                        close++
                    }
                }
            }
        }) { list ->
            chosen = list
            if (list.isEmpty()) onPick(RuleAction.Proxy, list) else onPick(RuleAction.Server, list)
        }
    }
}

@Composable
internal fun ScopeSheet(scope: List<Selection>, onDismiss: () -> Unit, onPick: (List<Selection>) -> Unit) {
    var close by remember { mutableLongStateOf(0L) }
    var chosen by remember { mutableStateOf(scope) }
    AppSheet(stringResource(R.string.routes_for), onDismiss, dismissRequestId = close, footer = { SheetButtons { PillButton(stringResource(R.string.rules_done), { close++ }, Modifier.weight(1f)) } }) {
        ServerShelves(chosen, ordered = false) { list ->
            chosen = list
            onPick(list)
        }
    }
}

@Composable
private fun ServerShelves(chosen: List<Selection>, ordered: Boolean = true, before: (@Composable () -> Unit)? = null, onChange: (List<Selection>) -> Unit) {
    val shelves = rememberShelves()
    LazyColumn(contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 8.dp)) {
        if (before != null) item(key = "before") { Column(verticalArrangement = Arrangement.spacedBy(12.dp)) { before() } }
        shelves.forEach { shelf ->
            val count = shelf.profiles.size + 1
            item(key = "h:${shelf.sub.id}") { Header(shelf.sub.title) }
            item(key = "best:${shelf.sub.id}") {
                val sel = Selection(shelf.sub.id, "")
                ServerLine(
                    0,
                    count,
                    Dest(RuleAction.Server, stringResource(if (ordered) R.string.routes_best else R.string.routes_for_sub)),
                    if (ordered) stringResource(R.string.routes_best_text) else null,
                    chosen.indexOf(sel),
                    ordered
                ) { onChange(if (sel in chosen) chosen - sel else if (ordered) chosen + sel else chosen.filter { it.sub != sel.sub } + sel) }
            }
            itemsIndexed(shelf.profiles, key = { i, p -> "$i:${shelf.sub.id}:${p.remarks}" }) { i, p ->
                val sel = Selection(shelf.sub.id, p.remarks)
                ServerLine(i + 1, count, Dest(RuleAction.Server, p.name, p.flag), shelf.pings[p.remarks]?.takeIf { it >= 0 }?.let { stringResource(R.string.auto_ms, it) }, chosen.indexOf(sel), ordered) {
                    onChange(if (sel in chosen) chosen - sel else (if (ordered) chosen else chosen - Selection(sel.sub, "")) + sel)
                }
            }
        }
    }
}

@Composable
private fun ServerLine(index: Int, count: Int, d: Dest, note: String?, rank: Int, ordered: Boolean, onClick: () -> Unit) {
    Line(index, count, { DestIcon(d, 36.dp) }, d.name, note, Modifier.semantics { selected = rank >= 0 }, onClick = onClick) {
        if (rank >= 0 && ordered) Number(rank + 1) else if (rank >= 0) Tick(true)
    }
}

@Composable
internal fun Number(n: Int) {
    val c = MaterialTheme.colorScheme
    Box(Modifier.size(28.dp).clip(CircleShape).background(c.primary), contentAlignment = Alignment.Center) { Text("$n", color = c.onPrimary, style = MaterialTheme.typography.labelLarge) }
}

@Composable
private fun WhereTile(a: RuleAction, on: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val view = LocalView.current
    val shape = RoundedCornerShape(20.dp)
    val src = remember { MutableInteractionSource() }
    Column(
        modifier.heightIn(min = 96.dp).clip(shape).background(if (on) c.secondaryContainer else c.card).remoteFocus(src, shape, inward = true).clickable(src, ripple()) {
            view.haptic(Haptic.Segment)
            onClick()
        }.semantics { selected = on }.padding(horizontal = 4.dp, vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterVertically)
    ) {
        val d = Dest(a, stringResource(a.title))
        DestIcon(d, 40.dp)
        Text(d.name, style = MaterialTheme.typography.labelLarge, color = if (on) c.onSecondaryContainer else c.onSurface, maxLines = 1)
    }
}
