package dev.yzewe.rynet.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilterChip
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Endpoints
import dev.yzewe.rynet.data.Fragment
import dev.yzewe.rynet.data.ServerDns
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Sub
import kotlinx.coroutines.delay

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun NetworkGroup(settings: Settings, onChange: (Settings) -> Unit) {
    Header("DNS")
    Group(
        top = {
            DnsCard(settings.dnsServers) { onChange(settings.copy(dnsServers = it)) }
        },
        more = listOf {
            ServerDnsCard(settings.serverDns, settings.serverDnsCustom) { mode, list -> onChange(settings.copy(serverDns = mode, serverDnsCustom = list)) }
        },
        items = listOf(
            Item(
                Glyph.Bolt,
                MaterialShapes.Cookie4Sided,
                "FakeDNS",
                stringResource(R.string.settings_net_fake_dns_summary),
                settings.fakeDns
            ) { onChange(settings.copy(fakeDns = !settings.fakeDns)) }
        )
    )
    Header(stringResource(R.string.settings_net_anti_censorship))
    Group(
        listOf(
            Item(
                Glyph.Link,
                MaterialShapes.Cookie9Sided,
                stringResource(R.string.settings_net_chain),
                stringResource(R.string.settings_net_chain_summary),
                settings.chain
            ) { onChange(settings.copy(chain = !settings.chain)) },
            Item(
                Glyph.Home,
                MaterialShapes.Cookie6Sided,
                stringResource(R.string.settings_net_chain_button),
                stringResource(R.string.settings_net_chain_button_summary),
                settings.chainButton
            ) { onChange(settings.copy(chainButton = !settings.chainButton)) },
            Item(
                Glyph.Cut,
                MaterialShapes.Cookie12Sided,
                stringResource(R.string.settings_net_fragment),
                stringResource(R.string.settings_net_fragment_summary),
                settings.fragment
            ) { onChange(settings.copy(fragment = !settings.fragment)) }
        )
    )
    Reveal(settings.fragment) { FragmentBlock(settings, onChange) }
    TrafficBlock(settings, onChange)
    Reveal(!settings.proxyMode) {
        Group(
            items = listOf(
                Item(
                    Glyph.Lock,
                    MaterialShapes.Cookie7Sided,
                    stringResource(R.string.settings_net_kill_switch),
                    stringResource(R.string.settings_net_kill_switch_summary),
                    settings.killSwitch
                ) { onChange(settings.copy(killSwitch = !settings.killSwitch)) }
            ),
            top = { MtuCard(settings.mtu) { onChange(settings.copy(mtu = it)) } }
        )
    }
}

@Composable
private fun TrafficBlock(settings: Settings, onChange: (Settings) -> Unit) {
    var port by rememberSaveable { mutableStateOf(settings.proxyPort.toString()) }
    val okPort = port.toIntOrNull()?.let { it in 1024..65535 } == true
    val latest by rememberUpdatedState(settings)
    val save by rememberUpdatedState(onChange)
    LaunchedEffect(port) {
        if (!okPort || port.toInt() == latest.proxyPort) return@LaunchedEffect
        delay(600)
        save(latest.copy(proxyPort = port.toInt()))
    }
    val res = LocalResources.current
    ChoiceBlock(
        stringResource(R.string.settings_net_mode),
        listOf(false, true),
        settings.proxyMode,
        { if (it) res.getString(R.string.settings_net_mode_proxy) else res.getString(R.string.settings_net_mode_vpn) },
        { if (it) res.getString(R.string.settings_net_mode_proxy_summary, settings.proxyPort) else res.getString(R.string.settings_net_mode_vpn_summary) },
        extra = { proxy ->
            Reveal(proxy) {
                RangeField(port, stringResource(R.string.settings_net_port), okPort, Modifier.padding(top = 12.dp).fillMaxWidth()) { v -> port = v.filter(Char::isDigit).take(5) }
            }
        }
    ) { onChange(settings.copy(proxyMode = it)) }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun FragmentBlock(settings: Settings, onChange: (Settings) -> Unit) {
    var custom by rememberSaveable { mutableStateOf(Fragment.of(settings.fragmentLength, settings.fragmentInterval) == null) }
    var length by rememberSaveable { mutableStateOf(settings.fragmentLength) }
    var interval by rememberSaveable { mutableStateOf(settings.fragmentInterval) }
    val okLength = Fragment.validRange(length, 16384)
    val okInterval = Fragment.validRange(interval, 1000)
    val latest by rememberUpdatedState(settings)
    val save by rememberUpdatedState(onChange)
    LaunchedEffect(length, interval) {
        if (!custom || !okLength || !okInterval) return@LaunchedEffect
        if (length.trim() == latest.fragmentLength && interval.trim() == latest.fragmentInterval) return@LaunchedEffect
        delay(400)
        save(latest.copy(fragmentLength = length.trim(), fragmentInterval = interval.trim()))
    }
    val res = LocalResources.current
    val selected: Fragment? = if (custom) null else Fragment.of(settings.fragmentLength, settings.fragmentInterval)
    ChoiceBlock(
        stringResource(R.string.settings_net_fragment_strength),
        Fragment.entries + listOf(null),
        selected,
        { it?.let { f -> res.getString(f.title) } ?: res.getString(R.string.settings_custom) },
        { it?.let { f -> res.getString(R.string.settings_net_fragment_preset, res.getString(f.summary), f.length, f.interval) } ?: res.getString(R.string.settings_net_fragment_custom) },
        extra = { f ->
            Reveal(f == null) {
                Row(Modifier.padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    RangeField(length, stringResource(R.string.settings_net_fragment_size), okLength, Modifier.weight(1f)) { length = it }
                    RangeField(interval, stringResource(R.string.settings_net_fragment_pause), okInterval, Modifier.weight(1f)) { interval = it }
                }
            }
        }
    ) { f ->
        custom = f == null
        if (f != null) {
            length = f.length
            interval = f.interval
            onChange(settings.copy(fragmentLength = f.length, fragmentInterval = f.interval))
        }
    }
}

@Composable
private fun RangeField(value: String, label: String, valid: Boolean, modifier: Modifier, onValue: (String) -> Unit) {
    TextField(
        value = value,
        onValueChange = onValue,
        label = { Text(label) },
        singleLine = true,
        isError = !valid,
        textStyle = MaterialTheme.typography.bodyLarge.copy(fontFamily = FontFamily.Monospace),
        shape = RoundedCornerShape(Segments.Outer),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
        colors = fieldColors(MaterialTheme.colorScheme.card),
        modifier = modifier.remoteField(RoundedCornerShape(Segments.Outer))
    )
}

@Composable
private fun fieldColors(container: Color = MaterialTheme.colorScheme.inner) = TextFieldDefaults.colors(
    focusedIndicatorColor = Color.Transparent,
    unfocusedIndicatorColor = Color.Transparent,
    errorIndicatorColor = Color.Transparent,
    focusedContainerColor = container,
    unfocusedContainerColor = container
)

private const val MTU_CUSTOM = -1
private val MTUS = listOf(0, 1500, 1400, 1280, MTU_CUSTOM)

internal val DNS_PRESETS = Endpoints.DNS
private const val DNS_SUB = "sub"
private const val DNS_CUSTOM = "custom"

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun DnsCard(value: String, onChange: (String) -> Unit) {
    val preset = DNS_PRESETS.firstOrNull { it.second == value.trim() }?.first
    var custom by rememberSaveable { mutableStateOf(value.isNotBlank() && preset == null) }
    var text by rememberSaveable { mutableStateOf(if (preset == null) value else "") }
    val valid = text.isNotBlank() && text.split(Regex("[\\s,]+")).filter { it.isNotEmpty() }.all { DNS_ADDRESS.matches(it) }
    val save by rememberUpdatedState(onChange)
    LaunchedEffect(text) {
        if (!custom || !valid || text.trim() == value.trim()) return@LaunchedEffect
        delay(600)
        save(text.trim())
    }
    val res = LocalResources.current
    val selected = when {
        custom -> DNS_CUSTOM
        preset != null -> preset
        else -> DNS_SUB
    }
    Column {
        DropdownRow(
            Glyph.Globe,
            stringResource(R.string.settings_net_site_dns),
            listOf(DNS_SUB) + DNS_PRESETS.map { it.first } + DNS_CUSTOM,
            selected,
            {
                when (it) {
                    DNS_SUB -> res.getString(R.string.settings_auto)
                    DNS_CUSTOM -> res.getString(R.string.settings_custom)
                    else -> it
                }
            }
        ) { d ->
            custom = d == DNS_CUSTOM
            when (d) {
                DNS_SUB -> onChange("")
                DNS_CUSTOM -> if (valid) onChange(text.trim())
                else -> onChange(DNS_PRESETS.first { it.first == d }.second)
            }
        }
        Fold(custom) {
            GroupCard {
                TextField(
                    value = text,
                    onValueChange = { text = it },
                    placeholder = { Text("https://dns.example/dns-query") },
                    isError = text.isNotBlank() && !valid,
                    maxLines = 4,
                    textStyle = MaterialTheme.typography.bodyLarge.copy(fontFamily = FontFamily.Monospace),
                    shape = MaterialTheme.shapes.large,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    colors = fieldColors(),
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp).remoteField(MaterialTheme.shapes.large)
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ServerDnsCard(mode: ServerDns, custom: String, onChange: (ServerDns, String) -> Unit) {
    var text by rememberSaveable { mutableStateOf(custom) }
    val valid = text.isNotBlank() && text.split(Regex("[\\s,]+")).filter { it.isNotEmpty() }.all { SERVER_DNS_ADDRESS.matches(it) }
    val latest by rememberUpdatedState(custom)
    val save by rememberUpdatedState(onChange)
    LaunchedEffect(text) {
        if (mode != ServerDns.Custom || !valid || text.trim() == latest.trim()) return@LaunchedEffect
        delay(600)
        save(ServerDns.Custom, text.trim())
    }
    val res = LocalResources.current
    Column {
        DropdownRow(
            Glyph.Link,
            stringResource(R.string.settings_net_server_dns),
            ServerDns.entries,
            mode,
            { res.getString(it.title) }
        ) { save(it, if (it == ServerDns.Custom && valid) text.trim() else custom) }
        Fold(mode == ServerDns.Custom) {
            GroupCard {
                TextField(
                    value = text,
                    onValueChange = { text = it },
                    placeholder = { Text("https://dns.example/dns-query") },
                    isError = text.isNotBlank() && !valid,
                    maxLines = 4,
                    textStyle = MaterialTheme.typography.bodyLarge.copy(fontFamily = FontFamily.Monospace),
                    shape = MaterialTheme.shapes.large,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    colors = fieldColors(),
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp).remoteField(MaterialTheme.shapes.large)
                )
            }
        }
    }
}

private val SERVER_DNS_ADDRESS = Regex("""(?i)^([0-9a-f.:\[\]]+|(udp|tls|https)://[^\s/]+(/\S*)?)$""")

internal val DNS_ADDRESS = Regex("""(?i)^(localhost|fakedns|[0-9a-f.:\[\]]+|(udp|tcp|tls|https|quic)(\+local)?://[^\s/]+(/\S*)?)$""")

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun MtuCard(mtu: Int, onChange: (Int) -> Unit) {
    var custom by rememberSaveable { mutableStateOf(mtu !in MTUS) }
    var text by rememberSaveable { mutableStateOf(if (mtu > 0) mtu.toString() else "") }
    val value = text.trim().toIntOrNull()
    val valid = value != null && value in Settings.MTU_RANGE
    val save by rememberUpdatedState(onChange)
    LaunchedEffect(text) {
        if (!custom || !valid || value == mtu) return@LaunchedEffect
        delay(400)
        save(value!!)
    }
    val res = LocalResources.current
    Column {
        DropdownRow(
            Glyph.Ruler,
            "MTU",
            MTUS,
            if (custom) MTU_CUSTOM else mtu,
            {
                when (it) {
                    0 -> res.getString(R.string.settings_auto)
                    MTU_CUSTOM -> res.getString(R.string.settings_custom)
                    else -> "$it"
                }
            },
            {
                when (it) {
                    0 -> res.getString(R.string.settings_net_mtu_auto)
                    1500 -> res.getString(R.string.settings_net_mtu_1500)
                    1400 -> res.getString(R.string.settings_net_mtu_1400)
                    1280 -> res.getString(R.string.settings_net_mtu_1280)
                    else -> res.getString(R.string.settings_net_mtu_custom, Settings.MTU_RANGE.first, Settings.MTU_RANGE.last)
                }
            }
        ) { m ->
            custom = m == MTU_CUSTOM
            if (m != MTU_CUSTOM) onChange(m)
        }
        Fold(custom) {
            GroupCard {
                TextField(
                    value = text,
                    onValueChange = { v -> text = v.filter { it.isDigit() }.take(4) },
                    placeholder = { Text("1420") },
                    singleLine = true,
                    isError = text.isNotEmpty() && !valid,
                    textStyle = MaterialTheme.typography.bodyLarge.copy(fontFamily = FontFamily.Monospace),
                    shape = MaterialTheme.shapes.large,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    colors = fieldColors(),
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp).remoteField(MaterialTheme.shapes.large)
                )
            }
        }
    }
}

@Composable
internal fun SubChips(subs: List<Sub>, current: String?, onPick: (String) -> Unit) {
    if (subs.size < 2) return
    LazyRow(
        contentPadding = PaddingValues(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        modifier = Modifier.padding(bottom = 8.dp)
    ) {
        items(subs, key = { it.id }) { s ->
            SmallChip(s.title, s.id == current, { onPick(s.id) })
        }
    }
}
