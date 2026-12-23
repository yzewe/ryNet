@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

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
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.GeoDat
import dev.yzewe.rynet.data.ModeEntry
import dev.yzewe.rynet.data.ModeRules
import dev.yzewe.rynet.data.RuleAction
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.SubscriptionRules
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
internal fun ModeRulesSheet(title: String, rules: List<ModeEntry>, rest: RuleAction?, onDismiss: () -> Unit, privateNets: List<String> = emptyList()) {
    val uri = androidx.compose.ui.platform.LocalUriHandler.current
    AppSheet(title, onDismiss) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                stringResource(R.string.rules_builtin),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            listOf(RuleAction.Block, RuleAction.Proxy, RuleAction.Direct).forEach { action ->
                val own = rules.filter { it.action == action }
                if (own.isEmpty()) return@forEach
                Header(stringResource(action.title))
                SECTIONS.forEach { (name, kinds) ->
                    val items = own.filter { it.kind in kinds }
                    if (items.isNotEmpty()) {
                        Text(
                            "${stringResource(name)} · ${items.size}",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(start = 4.dp, top = 4.dp)
                        )
                        var expanded by remember(action, name) { mutableStateOf(false) }
                        val shown = if (expanded) items else items.take(30)
                        val more = !expanded && items.size > 30
                        val n = shown.size + if (more) 1 else 0
                        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(Segments.Outer)), verticalArrangement = Arrangement.spacedBy(Segments.Gap)) {
                            shown.forEachIndexed { i, e ->
                                EntryRow(e, Segments.shape(i, n), privateNets.takeIf { e.kind == ModeEntry.Kind.GeoIp && e.value == "private" }) {
                                    runCatching { uri.openUri(geoLink(if (e.kind == ModeEntry.Kind.GeoIp) "geoip" else "geosite", e.value)) }
                                }
                            }
                            if (more) {
                                Box(
                                    Modifier.fillMaxWidth().clip(Segments.shape(n - 1, n)).background(MaterialTheme.colorScheme.card)
                                        .clickable { expanded = true }.padding(horizontal = 16.dp, vertical = 14.dp)
                                ) {
                                    Text(stringResource(R.string.rules_show_all, items.size), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
                                }
                            }
                        }
                    }
                }
            }
            if (rest != null) {
                Header(stringResource(R.string.rules_everything_else))
                ActionTag(rest)
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}

private val SECTIONS: List<Pair<Int, Set<ModeEntry.Kind>>> = listOf(
    R.string.rules_sites to setOf(ModeEntry.Kind.Suffix, ModeEntry.Kind.Full, ModeEntry.Kind.Keyword, ModeEntry.Kind.Regex),
    R.string.rules_site_categories to setOf(ModeEntry.Kind.GeoSite),
    R.string.rules_networks to setOf(ModeEntry.Kind.Cidr, ModeEntry.Kind.GeoIp),
    R.string.rules_apps to setOf(ModeEntry.Kind.App),
    R.string.rules_protocols to setOf(ModeEntry.Kind.Protocol)
)

@Composable
private fun EntryRow(e: ModeEntry, shape: androidx.compose.ui.graphics.Shape, note: List<String>?, onOpen: () -> Unit) {
    val ctx = LocalContext.current
    val c = MaterialTheme.colorScheme
    val kind = if (e.kind == ModeEntry.Kind.GeoIp) "geoip" else "geosite"
    val count by produceState<Int?>(null, kind, e.value, e.geo) {
        if (!e.geo) return@produceState
        value = withContext(Dispatchers.IO) { GeoDat.counts(ctx, Settings.load(ctx).geoSources, listOf(kind to e.value)).first() }
    }
    Row(
        Modifier.fillMaxWidth().clip(shape).background(c.card)
            .then(if (e.geo) Modifier.clickable(onClick = onOpen) else Modifier)
            .heightIn(min = 52.dp).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(Modifier.weight(1f)) {
            Text(e.text, style = MaterialTheme.typography.bodyLarge, color = c.onSurface)
            note?.let { Text(it.joinToString(", "), style = MaterialTheme.typography.bodySmall, color = c.onSurfaceVariant) }
        }
        if (e.geo) {
            Text(
                when (count) {
                    null -> ""
                    -1 -> stringResource(R.string.rules_not_loaded)
                    else -> pluralStringResource(R.plurals.rules_entries, count!!, count!!)
                },
                style = MaterialTheme.typography.labelLarge,
                color = c.onSurfaceVariant,
                modifier = Modifier.padding(start = 12.dp)
            )
        }
    }
}
