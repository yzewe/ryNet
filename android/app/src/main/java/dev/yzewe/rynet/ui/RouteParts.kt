package dev.yzewe.rynet.ui

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.content.res.Resources
import android.os.Build
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.graphics.drawable.toBitmap
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Part
import dev.yzewe.rynet.data.Piece
import dev.yzewe.rynet.data.Profile
import dev.yzewe.rynet.data.ReadyService
import dev.yzewe.rynet.data.Route
import dev.yzewe.rynet.data.Routes
import dev.yzewe.rynet.data.RuleAction
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.Subscription
import dev.yzewe.rynet.data.What
import dev.yzewe.rynet.data.byRemarks
import java.net.IDN
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal data class App(val pkg: String, val label: String, val system: Boolean = false)

@Composable
internal fun rememberApps(): List<App> {
    val ctx = LocalContext.current
    val apps by produceState<List<App>>(emptyList()) {
        val pm = ctx.packageManager
        val launcher = withContext(Dispatchers.IO) {
            pm.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0)
                .map { App(it.activityInfo.packageName, it.loadLabel(pm).toString()) }
                .filter { it.pkg != ctx.packageName }
                .distinctBy { it.pkg }
                .sortedBy { it.label.lowercase() }
        }
        value = launcher
        value = withContext(Dispatchers.IO) {
            val known = launcher.mapTo(HashSet()) { it.pkg } + ctx.packageName
            val all = if (Build.VERSION.SDK_INT >= 33) {
                pm.getInstalledApplications(PackageManager.ApplicationInfoFlags.of(0))
            } else {
                @Suppress("DEPRECATION")
                pm.getInstalledApplications(0)
            }
            val system = all.filter { it.packageName !in known && it.flags and ApplicationInfo.FLAG_HAS_CODE != 0 }
                .map { App(it.packageName, runCatching { it.loadLabel(pm).toString() }.getOrDefault(it.packageName), system = true) }
            (launcher + system).sortedBy { it.label.lowercase() }
        }
    }
    return apps
}

@Composable
internal fun rememberAppIcon(pkg: String?, px: Int): State<ImageBitmap?> {
    val ctx = LocalContext.current
    return produceState(null, pkg) {
        value = pkg?.let { withContext(Dispatchers.IO) { runCatching { ctx.packageManager.getApplicationIcon(it).toBitmap(px, px).asImageBitmap() }.getOrNull() } }
    }
}

internal val SET_ICONS: List<ImageVector>
    get() = listOf(
        Glyph.Grid, Glyph.Globe, Glyph.Lock, Glyph.Bolt, Glyph.Smartphone, Glyph.Megaphone,
        Glyph.Home, Glyph.Work, Glyph.School, Glyph.Bank, Glyph.Cart, Glyph.Mail,
        Glyph.Chat, Glyph.Movie, Glyph.Music, Glyph.Tv, Glyph.Game, Glyph.Code,
        Glyph.Cloud, Glyph.Shield, Glyph.Block, Glyph.Flight, Glyph.Star
    )

private const val NAME_MAX = 24

internal fun setIcon(i: Int) = SET_ICONS.let { it[i.mod(it.size)] }

internal class Named(val name: String, val pieces: List<Piece>, val icon: ImageVector = Glyph.Globe, val service: ReadyService? = null, val app: String? = null)

private val SERVICES = ReadyService.entries.associateBy { it.category }
private val CATEGORIES = mapOf(
    "category-ru" to R.string.routes_look_ru,
    "category-ai-!cn" to R.string.routes_look_ai,
    "category-ads-all" to R.string.routes_look_ads,
    "category-games" to R.string.routes_look_games,
    "category-bank-ru" to R.string.routes_look_banks,
    "category-gov-ru" to R.string.routes_look_gov
)

internal fun country(code: String): String = Locale.Builder().setRegion(code).build().displayCountry

internal fun Resources.look(p: Piece, labels: Map<String, String>): Named = when (p.part) {
    Part.Category -> SERVICES[p.value]?.let { Named(it.title, listOf(p), service = it) } ?: Named(CATEGORIES[p.value]?.let(::getString) ?: p.value.removePrefix("category-"), listOf(p), Glyph.List)

    Part.App -> Named(labels[p.value] ?: p.value, listOf(p), app = p.value)

    Part.Site -> Named(IDN.toUnicode(p.value).let { if ('.' in it) it else ".$it" }, listOf(p))

    Part.Word -> Named("*${p.value}*", listOf(p), Glyph.Search)

    Part.Net -> Named(
        if (p.value.startsWith(Routes.GEOIP)) {
            val name = p.value.removePrefix(Routes.GEOIP)
            getString(R.string.routes_look_net, if (name.length == 2) country(name) else name.replaceFirstChar { it.uppercase() })
        } else {
            p.value.removeSuffix("/32").removeSuffix("/128")
        },
        listOf(p),
        Glyph.Lan
    )

    Part.Port -> {
        val port = p.value.substringAfter(':').replace('-', '–')
        Named(if (':' in p.value) "${p.value.substringBefore(':').uppercase()} $port" else getString(R.string.routes_look_port, port), listOf(p), Glyph.Route)
    }
}

internal fun Resources.looks(what: What, labels: Map<String, String>): List<Named> {
    val all = what.pieces.map { look(it, labels) }
    val services = all.filter { it.service != null }
    if (services.isEmpty()) return all
    val inside = all.filter { it.service == null }.associateWith { l -> services.firstOrNull { s -> l.app != null && l.name.equals(s.name, true) || l.pieces[0] in s.service!!.pieces } }
    return all.filter { inside[it] == null }.map { s -> if (s.service == null) s else Named(s.name, s.pieces + inside.filterValues { it === s }.keys.flatMap { it.pieces }, service = s.service) }
}

internal fun Resources.title(r: Route, looks: List<Named>): String = r.name.ifBlank {
    val names = looks.map { l -> l.name.let { if (it.length > NAME_MAX) it.take(NAME_MAX - 1) + "…" else it } }.distinct()
    val more = names.size - 2
    when {
        names.isNotEmpty() -> names.take(2).joinToString(", ") + if (more > 0) " +$more" else ""
        r.rows.isNotEmpty() -> getString(R.string.routes_own_text)
        else -> getString(R.string.routes_new)
    }
}

@Composable
internal fun rememberLooks(what: What, labels: Map<String, String>): List<Named> {
    val res = LocalResources.current
    return remember(what, labels, res) { res.looks(what, labels) }
}

@Composable
internal fun Mark(look: Named, size: Dp, ring: Color? = null) {
    val c = MaterialTheme.colorScheme
    val icon by rememberAppIcon(look.app, 96)
    Box(
        Modifier.size(size).then(if (ring != null) Modifier.clip(CircleShape).background(ring).padding(2.dp) else Modifier).clip(CircleShape).background(c.inner),
        contentAlignment = Alignment.Center
    ) {
        val shown = icon
        when {
            shown != null -> Image(shown, null, Modifier.fillMaxSize())
            look.service != null -> Icon(painterResource(look.service.icon), null, tint = c.onSurface, modifier = Modifier.size(size * 0.52f))
            else -> Icon(if (look.app != null) Glyph.Apps else look.icon, null, tint = c.onSurfaceVariant, modifier = Modifier.size(size * 0.55f))
        }
    }
}

@Composable
internal fun Stack(looks: List<Named>, size: Dp = 28.dp, ring: Color = MaterialTheme.colorScheme.card) {
    val c = MaterialTheme.colorScheme
    val shown = if (looks.size > 4) 3 else looks.size
    Row(horizontalArrangement = Arrangement.spacedBy((-8).dp), verticalAlignment = Alignment.CenterVertically) {
        looks.take(shown).forEach { Mark(it, size, ring) }
        val more = looks.size - shown
        if (more > 0) {
            Box(Modifier.heightIn(min = size).clip(CircleShape).background(ring).padding(2.dp).clip(CircleShape).background(c.secondaryContainer), contentAlignment = Alignment.Center) {
                Text(if (more > 99) "99+" else "+$more", color = c.onSecondaryContainer, style = MaterialTheme.typography.labelSmall, maxLines = 1, modifier = Modifier.padding(horizontal = 6.dp, vertical = 4.dp))
            }
        }
    }
}

@Composable
internal fun PieceChip(look: Named, container: Color, onRemove: (() -> Unit)?) {
    val c = MaterialTheme.colorScheme
    val view = LocalView.current
    val src = remember { MutableInteractionSource() }
    val click = if (onRemove == null) {
        Modifier
    } else {
        Modifier.remoteFocus(src, PIECE, inward = true).clickable(src, ripple(), onClickLabel = stringResource(R.string.rules_remove)) {
            view.haptic(Haptic.Tap)
            onRemove()
        }
    }
    Row(
        Modifier.heightIn(min = 40.dp).clip(PIECE).background(container).then(click).padding(start = 6.dp, end = if (onRemove == null) 14.dp else 10.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        if (look.service != null || look.app != null) Mark(look, 28.dp) else Icon(look.icon, null, tint = c.onSurfaceVariant, modifier = Modifier.padding(horizontal = 4.dp).size(18.dp))
        Spacer(Modifier.width(6.dp))
        Text(look.name, color = c.onSurface, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.weight(1f, fill = false))
        if (onRemove != null) Icon(Glyph.Close, null, tint = c.onSurfaceVariant, modifier = Modifier.padding(start = 6.dp).size(16.dp))
    }
}

private val PIECE = RoundedCornerShape(12.dp)

@Composable
internal fun PlusChip(text: String, icon: ImageVector = Glyph.Add, on: Boolean = false, onClick: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val view = LocalView.current
    val src = remember { MutableInteractionSource() }
    Row(
        Modifier.heightIn(min = 40.dp).clip(PIECE).background(if (on) c.primary else c.secondaryContainer).remoteFocus(src, PIECE, inward = true).clickable(src, ripple()) {
            view.haptic(Haptic.Tap)
            onClick()
        }.padding(start = 10.dp, end = 14.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Icon(icon, null, tint = if (on) c.onPrimary else c.onSecondaryContainer, modifier = Modifier.size(18.dp))
        Text(text, color = if (on) c.onPrimary else c.onSecondaryContainer, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 6.dp))
    }
}

internal class Dest(val action: RuleAction, val name: String, val flag: String = "", val more: Int = 0, val gone: Boolean = false) {
    val icon: ImageVector
        get() = when (action) {
            RuleAction.Proxy -> Glyph.Shield
            RuleAction.Direct -> Glyph.Swap
            RuleAction.Block -> Glyph.Block
            RuleAction.Server -> Glyph.Auto
        }
    val text: String get() = if (more > 0) "$name +$more" else name
}

private fun server(ctx: Context, sel: Selection, all: List<Profile>?): Dest {
    val (flag, name) = if (sel.profile.isEmpty()) "" to ctx.getString(R.string.routes_best) else all?.byRemarks(sel.profile)?.let { it.flag to it.name } ?: Subscription.splitName(sel.profile)
    return Dest(RuleAction.Server, name, flag, gone = all != null && sel.profile.isNotEmpty() && all.byRemarks(sel.profile) == null)
}

@Composable
internal fun rememberServerDests(servers: List<Selection>): List<Dest> {
    val ctx = LocalContext.current
    val dests by produceState(remember(servers) { servers.map { server(ctx, it, null) } }, servers) {
        value = withContext(Dispatchers.IO) {
            val subs = servers.map { it.sub }.distinct().associateWith { runCatching { Subs.profiles(ctx, it) }.getOrDefault(emptyList()) }
            servers.map { server(ctx, it, subs[it.sub]) }
        }
    }
    return if (dests.size == servers.size) dests else servers.map { server(ctx, it, null) }
}

@Composable
internal fun rememberDest(action: RuleAction, servers: List<Selection>): Dest {
    val name = stringResource(action.title)
    val first = rememberServerDests(if (action == RuleAction.Server) servers.take(1) else emptyList()).firstOrNull() ?: return Dest(action, name)
    return Dest(action, first.name, first.flag, servers.size - 1, first.gone)
}

@Composable
private fun ink(a: RuleAction): Pair<Color, Color> {
    val c = MaterialTheme.colorScheme
    return when (a) {
        RuleAction.Proxy -> c.primaryContainer to c.onPrimaryContainer
        RuleAction.Direct -> c.inner to c.onSurface
        RuleAction.Block -> c.errorContainer to c.onErrorContainer
        RuleAction.Server -> c.tertiaryContainer to c.onTertiaryContainer
    }
}

@Composable
internal fun DestIcon(d: Dest, size: Dp) {
    if (d.flag.isNotEmpty()) {
        FlagIcon(d.flag, Modifier.size(size, size * 0.75f), MaterialTheme.shapes.small)
        return
    }
    val (bg, fg) = ink(d.action)
    Box(Modifier.size(size).clip(RoundedCornerShape(size * 0.32f)).background(bg), contentAlignment = Alignment.Center) {
        FilledIcon(d.icon, null, fg, Modifier.size(size * 0.55f))
    }
}

@Composable
internal fun DestPill(d: Dest, modifier: Modifier = Modifier, height: Dp = 36.dp, onClick: (() -> Unit)? = null) {
    val (bg, fg) = ink(d.action)
    val view = LocalView.current
    val src = remember { MutableInteractionSource() }
    val click = if (onClick == null) {
        Modifier
    } else {
        Modifier.remoteFocus(src, CircleShape, inward = true).clickable(src, ripple()) {
            view.haptic(Haptic.Tap)
            onClick()
        }
    }
    Row(modifier.heightIn(min = height).clip(CircleShape).background(bg).then(click).padding(start = 12.dp, end = if (onClick != null) 6.dp else 12.dp), verticalAlignment = Alignment.CenterVertically) {
        DestText(d, fg, Modifier.weight(1f, fill = false))
        if (onClick != null) Icon(Glyph.ExpandMore, null, tint = fg, modifier = Modifier.size(20.dp))
    }
}

@Composable
internal fun DestText(d: Dest, color: Color, modifier: Modifier = Modifier, style: androidx.compose.ui.text.TextStyle = MaterialTheme.typography.labelLarge) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        if (d.flag.isNotEmpty()) {
            FlagIcon(d.flag, Modifier.size(18.dp, 13.dp), RoundedCornerShape(3.dp))
            Spacer(Modifier.width(6.dp))
        }
        Text(d.text, color = color, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
internal fun FindField(value: String, hint: String, modifier: Modifier = Modifier, onValue: (String) -> Unit) {
    val c = MaterialTheme.colorScheme
    TextField(
        value,
        onValue,
        placeholder = { Text(hint, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingIcon = { Icon(Glyph.Search, null, tint = c.onSurfaceVariant) },
        trailingIcon = if (value.isEmpty()) null else ({ IconButton(onClick = { onValue("") }) { Icon(Glyph.Close, stringResource(R.string.routes_clear), tint = c.onSurfaceVariant) } }),
        singleLine = true,
        shape = CircleShape,
        colors = fieldColors(c.card),
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Text),
        modifier = modifier.fillMaxWidth().remoteField(CircleShape)
    )
}

@Composable
internal fun Line(
    index: Int,
    count: Int,
    leading: @Composable () -> Unit,
    title: String,
    note: String? = null,
    modifier: Modifier = Modifier,
    error: Boolean = false,
    container: Color = MaterialTheme.colorScheme.card,
    onClick: (() -> Unit)? = null,
    trailing: @Composable () -> Unit = {}
) {
    val c = MaterialTheme.colorScheme
    val view = LocalView.current
    val src = remember { MutableInteractionSource() }
    val shape = Segments.shape(index, count)
    val click = if (onClick == null) {
        Modifier
    } else {
        Modifier.remoteFocus(src, shape, inward = true).clickable(src, ripple()) {
            view.haptic(Haptic.Tap)
            onClick()
        }
    }
    Row(modifier.padding(bottom = Segments.Gap).fillMaxWidth().clip(shape).background(container).then(click).heightIn(min = 64.dp).padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        leading()
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = PageType.rowTitle, color = c.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
            note?.let { Text(it, style = PageType.rowSummary, color = if (error) c.error else c.onSurfaceVariant, maxLines = 2, overflow = TextOverflow.Ellipsis) }
        }
        Spacer(Modifier.width(12.dp))
        trailing()
    }
}

@Composable
internal fun ActionTag(a: RuleAction, modifier: Modifier = Modifier) = DestPill(Dest(a, stringResource(a.title)), modifier, 32.dp)
