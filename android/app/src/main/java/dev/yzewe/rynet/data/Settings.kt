package dev.yzewe.rynet.data

import android.content.Context
import android.content.res.Resources
import androidx.annotation.StringRes
import dev.yzewe.rynet.Lang
import dev.yzewe.rynet.R
import org.json.JSONArray
import org.json.JSONObject

enum class RoutingMode(
    override val key: String,
    @StringRes val title: Int,
    @StringRes val summary: Int
) : Keyed {
    Smart("smart", R.string.routes_rest_smart, R.string.routes_rest_smart_text),
    Subscription("subscription", R.string.routes_rest_sub, R.string.routes_rest_sub_text),
    Global("global", R.string.routes_to_vpn, R.string.routes_rest_vpn_text),
    Direct("direct", R.string.routes_to_direct, R.string.routes_rest_direct_text)
    ;

    companion object : ByKey<RoutingMode>({ entries })
}

enum class PingMode(
    val code: Int,
    override val key: String,
    @StringRes val title: Int
) : Keyed {
    Tcp(0, "tcp", R.string.settings_ping_mode_tcp),
    Icmp(2, "icmp", R.string.settings_ping_mode_icmp),
    Proxy(1, "proxy", R.string.settings_ping_mode_proxy),
    ProxyWarm(3, "proxy2", R.string.settings_ping_mode_proxy_warm)
    ;

    companion object : ByKey<PingMode>({ entries })
}

enum class ThemeMode(override val key: String, @StringRes val title: Int, val summary: String) : Keyed {
    System("system", R.string.settings_theme_auto, ""),
    Light("light", R.string.settings_theme_light, ""),
    Dark("dark", R.string.settings_theme_dark, ""),
    Amoled("amoled", R.string.settings_theme_amoled, "")
    ;

    companion object : ByKey<ThemeMode>({ entries })
}

enum class ServerSort(override val key: String, @StringRes val title: Int) : Keyed {
    Default("default", R.string.settings_sort_default),
    Ping("ping", R.string.settings_sort_ping),
    Name("name", R.string.settings_sort_name)
    ;

    companion object : ByKey<ServerSort>({ entries })
}

enum class SubClient(override val key: String, @StringRes val title: Int) : Keyed {
    RyNet("rynet", R.string.settings_sub_client_rynet),
    Happ("happ", R.string.settings_sub_client_happ),
    Custom("custom", R.string.settings_sub_client_custom)
    ;

    companion object : ByKey<SubClient>({ entries })
}

enum class ServerView(override val key: String, @StringRes val title: Int) : Keyed {
    Groups("groups", R.string.settings_view_groups),
    Single("single", R.string.settings_view_single)
    ;

    companion object : ByKey<ServerView>({ entries })
}

enum class ServerInfo(override val key: String, @StringRes val title: Int) : Keyed {
    Description("description", R.string.settings_server_info_description),
    Protocol("protocol", R.string.settings_server_info_protocol)
    ;

    companion object : ByKey<ServerInfo>({ entries })
}

enum class ServerGrid(override val key: String, @StringRes val title: Int, val columns: Int?) : Keyed {
    Auto("auto", R.string.settings_grid_auto, null),
    One("1x1", R.string.settings_grid_one, 1),
    Two("2x1", R.string.settings_grid_two, 2),
    Three("3x1", R.string.settings_grid_three, 3)
    ;

    fun fixed(widthDp: Int): Int? = columns?.takeIf { it < 3 || widthDp >= 560 }
    fun beside(): Int = (columns ?: 1).coerceAtMost(2)
    companion object : ByKey<ServerGrid>({ entries })
}

enum class HomeBg(override val key: String, @StringRes val title: Int) : Keyed {
    Dots("dots", R.string.settings_home_bg_dots),
    Smooth("smooth", R.string.settings_home_bg_smooth),
    Plain("plain", R.string.settings_home_bg_plain)
    ;

    companion object : ByKey<HomeBg>({ entries })
}

enum class HomeButton(override val key: String, @StringRes val title: Int) : Keyed {
    Routes("routes", R.string.routes_title),
    Speed("speed", R.string.home_speed),
    Pause("pause", R.string.notif_pause)
    ;

    companion object : ByKey<HomeButton>({ entries })
}

enum class LiveChip(override val key: String, @StringRes val title: Int, val sample: String) : Keyed {
    Timer("timer", R.string.settings_live_chip_timer, "1:23:45"),
    Flag("flag", R.string.settings_live_chip_flag, "\uD83C\uDDEB\uD83C\uDDEE"),
    Ping("ping", R.string.settings_live_chip_ping, "48"),
    Traffic("traffic", R.string.settings_live_chip_traffic, ""),
    Connections("conns", R.string.settings_live_chip_connections, "12")
    ;

    fun example(res: Resources): String = when (this) {
        Ping -> res.getString(R.string.settings_live_chip_ms, sample)
        Traffic -> res.getString(R.string.settings_live_chip_gb, "%.1f".format(Lang.locale, 1.2))
        else -> sample
    }

    companion object : ByKey<LiveChip>({ entries })
}

enum class SectionDivider(override val key: String, @StringRes val title: Int) : Keyed {
    None("none", R.string.settings_divider_none),
    Gap("gap", R.string.settings_divider_gap)
    ;

    companion object : ByKey<SectionDivider>({ entries })
}

enum class Fragment(
    @StringRes val title: Int,
    val length: String,
    val interval: String,
    @StringRes val summary: Int
) {
    Light(R.string.settings_fragment_light, "100-200", "10-20", R.string.settings_fragment_light_summary),
    Medium(R.string.settings_fragment_medium, "30-60", "10-30", R.string.settings_fragment_medium_summary),
    Strong(R.string.settings_fragment_strong, "5-20", "20-50", R.string.settings_fragment_strong_summary)
    ;

    companion object {
        fun of(length: String, interval: String) = entries.firstOrNull { it.length == length && it.interval == interval }

        fun validRange(v: String, max: Int): Boolean {
            val parts = v.trim().split('-').map { it.trim().toIntOrNull() }
            if (parts.isEmpty() || parts.size > 2 || parts.any { it == null }) return false
            val a = parts.first()!!
            val b = parts.last()!!
            return a in 1..max && b in a..max
        }
    }
}

data class Settings(
    val routing: RoutingMode = RoutingMode.Subscription,
    val routingFor: Map<String, RoutingMode> = emptyMap(),
    val pingMode: PingMode = PingMode.ProxyWarm,
    val pingOnStart: Boolean = false,
    val sort: ServerSort = ServerSort.Default,
    val view: ServerView = ServerView.Groups,
    val sectionRadius: Int = 20,
    val sectionDivider: SectionDivider = SectionDivider.Gap,
    val serverInfo: ServerInfo = ServerInfo.Description,
    val grid: ServerGrid = ServerGrid.Auto,
    val homeBg: HomeBg = HomeBg.Dots,
    val homeButton: HomeButton = HomeButton.Speed,
    val exitFlags: Boolean = false,
    val pingParallel: Int = 16,
    val pingTimeout: Int = 5,
    val pingUrl: String = "",
    val ipUrl: String = "",
    val fakeDns: Boolean = false,
    val serverDns: ServerDns = ServerDns.Auto,
    val serverDnsCustom: String = "",
    val dnsServers: String = "",
    val pins: Map<String, List<String>> = emptyMap(),
    val perServerDns: Map<String, Map<String, String>> = emptyMap(),
    val hwid: String = "",
    val autoUpdate: Boolean = true,
    val subRenew: Boolean = false,
    val sendHwid: Boolean = true,
    val subClient: SubClient = SubClient.Happ,
    val subHeaders: String = "",
    val routes: List<Route> = emptyList(),
    val subPlugins: Map<String, String> = emptyMap(),
    val services: List<Service> = Services.DEFAULT,
    val geoSources: List<GeoSource> = emptyList(),
    val autostart: Boolean = false,
    val wifiPause: Boolean = false,
    val lockOff: Boolean = false,
    val proxyMode: Boolean = false,
    val proxyPort: Int = 10808,
    val remoteControl: Boolean = false,
    val theme: ThemeMode = ThemeMode.System,
    val wallpaperColors: Boolean = true,
    val seedColor: Int = 0,
    val debugLog: Boolean = false,
    val sendLogs: Boolean = false,
    val uiDebug: Boolean = false,
    val healthCheck: Boolean = false,
    val healthSec: Int = 300,
    val healthNotify: Boolean = true,
    val autoSwitch: Boolean = false,
    val healthIdle: Boolean = false,
    val killSwitch: Boolean = false,
    val vpnAppsOnly: Boolean = false,
    val background: Boolean = false,
    val notifyDetails: Boolean = false,
    val liveUpdate: Boolean = true,
    val liveChip: LiveChip = LiveChip.Timer,
    val refreshNotices: Boolean = false,
    val orbStyle: String = "wave",
    val mtu: Int = 0,
    val fragment: Boolean = false,
    val fragmentLength: String = Fragment.Light.length,
    val fragmentInterval: String = Fragment.Light.interval,
    val chain: Boolean = false,
    val chainSub: String = "",
    val chainProfile: String = "",
    val autoSelect: Boolean = false,
    val autoFeature: Boolean = false,
    val autoSkipSubs: List<String> = emptyList(),
    val autoSkip: Map<String, List<String>> = emptyMap(),
    val autoSkipCountries: List<String> = emptyList(),
    val autoSkipNames: String = "",
    val autoWlSubs: List<String> = emptyList(),
    val autoWl: Map<String, List<String>> = emptyMap(),
    val autoPins: Boolean = true,
    val autoTransports: List<String> = emptyList(),
    val autoWhitelist: WhitelistMode = WhitelistMode.Auto,
    val autoHome: String = AUTO_HOME,
    val autoFree: String = AUTO_FREE,
    val autoInterval: Int = 15,
    val autoMargin: Int = 50,
    val reserveOnlyOnWhitelists: Boolean = false,
    val autoSpeed: Boolean = true,
    val autoSaveData: Boolean = false,
    val autoNotify: Boolean = true,
    val dismissedNotices: List<String> = emptyList()
) {
    fun chainEntry(): Selection? = if (chain && chainSub.isNotEmpty() && chainProfile.isNotEmpty()) Selection(chainSub, chainProfile) else null

    fun serverDnsArg(): String = when {
        serverDns != ServerDns.Custom -> serverDns.key
        serverDnsCustom.isBlank() -> ServerDns.Auto.key
        else -> "custom:" + serverDnsCustom.trim()
    }

    fun ownDns(): List<String> = dnsList(dnsServers)

    fun dnsFor(sel: Selection?): List<String> = sel?.let { s -> perServerDns[s.sub]?.let { m -> m[s.profile] ?: Profile.parentOf(s.profile)?.let(m::get) } }
        ?.let(::dnsList)?.takeIf { it.isNotEmpty() } ?: ownDns()

    fun requestsLiveUpdate(sdk: Int): Boolean = liveUpdate && sdk >= LIVE_UPDATE_SDK

    fun noticeHidden(key: String): Boolean = key in dismissedNotices

    fun dismissNotice(key: String): Settings = if (key in dismissedNotices) this else copy(dismissedNotices = (dismissedNotices + key).takeLast(NOTICES_KEPT))

    fun pinned(sub: String?): List<String> = sub?.let { pins[it] }.orEmpty()

    private fun Map<String, List<String>>.toggled(sub: String, remarks: String, on: Boolean): Map<String, List<String>> {
        val now = this[sub].orEmpty().filter { it != remarks } + if (on) listOf(remarks) else emptyList()
        return if (now.isEmpty()) this - sub else this + (sub to now)
    }

    fun reset(): Settings = Settings(
        routing = routing,
        routingFor = routingFor,
        routes = routes,
        vpnAppsOnly = vpnAppsOnly,
        geoSources = geoSources,
        pins = pins,
        perServerDns = perServerDns,
        hwid = hwid,
        subPlugins = subPlugins,
        dismissedNotices = dismissedNotices
    )

    fun pin(sub: String, remarks: String, on: Boolean): Settings = copy(pins = pins.toggled(sub, remarks, on))

    fun serverDns(sub: String, remarks: String, dns: String): Settings {
        val now = perServerDns[sub].orEmpty().let { if (dns.isBlank()) it - remarks else it + (remarks to dns.trim()) }
        return copy(perServerDns = if (now.isEmpty()) perServerDns - sub else perServerDns + (sub to now))
    }

    fun tunMtu(auto: Int): Int = mtu.takeIf { it in MTU_RANGE } ?: auto

    fun toJson(): JSONObject = JSONObject()
        .put("routingMode", routing.key)
        .put("routingFor", JSONObject(routingFor.mapValues { it.value.key }))
        .put("pingMode", pingMode.key)
        .put("pingOnStart", pingOnStart)
        .put("sort", sort.key)
        .put("view", view.key)
        .put("cardRadius", sectionRadius)
        .put("sectionDivider", sectionDivider.key)
        .put("serverInfo", serverInfo.key)
        .put("grid", grid.key)
        .put("homeBg", homeBg.key)
        .put("homeButton", homeButton.key)
        .put("exitFlags", exitFlags)
        .put("pingParallel", pingParallel)
        .put("pingTimeout", pingTimeout)
        .put("pingUrl", pingUrl)
        .put("ipUrl", ipUrl)
        .put("fakeDns", fakeDns)
        .put("serverDns", serverDns.key)
        .put("serverDnsCustom", serverDnsCustom)
        .put("dnsServers", dnsServers)
        .put("pins", JSONObject(pins))
        .put("perServerDns", JSONObject(perServerDns))
        .put("hwid", hwid)
        .put("sendHwid", sendHwid)
        .put("autoUpdate", autoUpdate)
        .put("subRenew", subRenew)
        .put("subHeaders", subHeaders)
        .put("subClient", subClient.key)
        .put("geoSources", JSONArray(geoSources.map { it.toJson() }))
        .put("sets", Routes.toJson(routes))
        .put("subPlugins", JSONObject(subPlugins))
        .put("services", Services.toJson(services))
        .put("autostart", autostart)
        .put("wifiPause", wifiPause)
        .put("lockOff", lockOff)
        .put("proxyMode", proxyMode)
        .put("proxyPort", proxyPort)
        .put("remoteControl", remoteControl)
        .put("theme", theme.key)
        .put("wallpaperColors", wallpaperColors)
        .put("seedColor", seedHex(seedColor))
        .put("debugLog", debugLog)
        .put("sendLogs", sendLogs)
        .put("uiDebug", uiDebug)
        .put("orbStyle", orbStyle)
        .put("healthCheck", healthCheck)
        .put("healthSec", healthSec)
        .put("healthNotify", healthNotify)
        .put("autoSwitch", autoSwitch)
        .put("healthIdle", healthIdle)
        .put("killSwitch", killSwitch)
        .put("background", background)
        .put("notifyDetails", notifyDetails)
        .put("liveUpdate", liveUpdate)
        .put("liveChip", liveChip.key)
        .put("refreshNotices", refreshNotices)
        .put("mtu", mtu)
        .put("vpnAppsOnly", vpnAppsOnly)
        .put("fragment", fragment)
        .put("fragmentLength", fragmentLength)
        .put("fragmentInterval", fragmentInterval)
        .put("chain", chain)
        .put("chainSub", chainSub)
        .put("chainProfile", chainProfile)
        .put("autoSelect", autoSelect)
        .put("autoFeature", autoFeature)
        .put("autoSkipSubs", JSONArray(autoSkipSubs))
        .put("autoSkip", JSONObject(autoSkip))
        .put("autoSkipCountries", JSONArray(autoSkipCountries))
        .put("autoSkipNames", autoSkipNames)
        .put("autoWlSubs", JSONArray(autoWlSubs))
        .put("autoWl", JSONObject(autoWl))
        .put("autoPins", autoPins)
        .put("autoTransports", JSONArray(autoTransports))
        .put("autoWhitelist", autoWhitelist.key)
        .put("autoHome", autoHome)
        .put("autoFree", autoFree)
        .put("autoInterval", autoInterval)
        .put("autoMargin", autoMargin)
        .put("reserveOnlyOnWhitelists", reserveOnlyOnWhitelists)
        .put("autoSpeed", autoSpeed)
        .put("autoSaveData", autoSaveData)
        .put("autoNotify", autoNotify)
        .put("dismissedNotices", JSONArray(dismissedNotices))

    fun tunnelDiffers(other: Settings): Boolean = routing != other.routing || effectiveRules() != other.effectiveRules() ||
        Routes.servers(routes) != Routes.servers(other.routes) ||
        (geoSources.map { it.id } != other.geoSources.map { it.id } && effectiveRules().contains("geo", true)) ||
        debugLog != other.debugLog || fakeDns != other.fakeDns || serverDns != other.serverDns || serverDnsCustom != other.serverDnsCustom || mtu != other.mtu ||
        ownDns() != other.ownDns() || perServerDns != other.perServerDns ||
        fragment != other.fragment || fragmentLength != other.fragmentLength || fragmentInterval != other.fragmentInterval ||
        chainEntry() != other.chainEntry() || background != other.background ||
        vpnOnlyApps() != other.vpnOnlyApps() || proxyMode != other.proxyMode || proxyPort != other.proxyPort

    fun autoSkipped(sub: String): List<String> = autoSkip[sub].orEmpty()

    fun autoSkip(sub: String, remarks: String, on: Boolean): Settings = copy(autoSkip = autoSkip.toggled(sub, remarks, on))

    val autoSkipWords: List<String> get() = autoSkipNames.split(',', ';', '\n').map { it.trim() }.filter { it.isNotEmpty() }

    fun autoSkips(p: Profile): Boolean = p.country in autoSkipCountries || autoSkipWords.any { p.remarks.contains(it, ignoreCase = true) }

    fun autoSkipMany(sub: String, remarks: List<String>, on: Boolean): Settings = (autoSkipped(sub) - remarks.toSet() + if (on) remarks else emptyList()).let { copy(autoSkip = if (it.isEmpty()) autoSkip - sub else autoSkip + (sub to it)) }

    fun autoSkipAll(sub: String, remarks: List<String>, on: Boolean): Settings = copy(autoSkip = if (on) autoSkip + (sub to remarks.distinct()) else autoSkip - sub)

    val autoWlMarked: Boolean get() = autoWlSubs.isNotEmpty() || autoWl.values.any { it.isNotEmpty() }

    fun autoWlServers(sub: String): List<String> = autoWl[sub].orEmpty()

    fun isAutoWl(sub: String, remarks: String): Boolean = sub in autoWlSubs || remarks in autoWlServers(sub)

    fun lastInList(sub: String, p: Profile): Boolean = p.group == Group.Whitelist || isAutoWl(sub, p.remarks)

    fun autoWlMany(sub: String, remarks: List<String>, on: Boolean): Settings = (autoWlServers(sub) - remarks.toSet() + if (on) remarks else emptyList()).let { copy(autoWl = if (it.isEmpty()) autoWl - sub else autoWl + (sub to it)) }

    fun autoWlSub(sub: String, on: Boolean): Settings = copy(autoWlSubs = autoWlSubs.filter { it != sub } + if (on) listOf(sub) else emptyList(), autoWl = if (on) autoWl - sub else autoWl)

    fun on(sel: Selection?): Settings = if (sel == null) {
        this
    } else {
        copy(routing = mode(sel.sub), routingFor = emptyMap(), routes = routes.filter { it.enabled && it.worksFor(sel) })
    }

    fun mode(sub: String?): RoutingMode = routingFor[sub] ?: routing

    fun onlySubs(ids: Set<String>): Settings = copy(
        routingFor = routingFor.filterKeys { it in ids },
        subPlugins = subPlugins.filterKeys { it in ids },
        routes = if (ids.isEmpty()) {
            routes
        } else {
            routes.map { r -> r.scope.filter { it.sub in ids }.let { if (it.size == r.scope.size) r else r.copy(scope = it, enabled = r.enabled && it.isNotEmpty()) } }
        },
        autoSkipSubs = autoSkipSubs.filter { it in ids },
        autoSkip = autoSkip.filterKeys { it in ids },
        autoWlSubs = autoWlSubs.filter { it in ids },
        autoWl = autoWl.filterKeys { it in ids }
    )

    fun serviceDiffers(other: Settings): Boolean = autoSelect != other.autoSelect || autoInterval != other.autoInterval || reserveOnlyOnWhitelists != other.reserveOnlyOnWhitelists || autoWhitelist != other.autoWhitelist ||
        healthCheck != other.healthCheck || healthSec != other.healthSec || notifyDetails != other.notifyDetails || liveUpdate != other.liveUpdate || liveChip != other.liveChip ||
        background != other.background || autoUpdate != other.autoUpdate || wifiPause != other.wifiPause || lockOff != other.lockOff || sendLogs != other.sendLogs

    private fun appsInVpn(): List<String> = routes.filter { it.enabled && it.action != RuleAction.Direct }.flatMap { it.what.of(Part.App) }.distinct().sorted()

    val appRoutes: Boolean get() = appsInVpn().isNotEmpty()

    fun vpnOnlyApps(): List<String> = if (vpnAppsOnly) appsInVpn() else emptyList()

    fun directApps(): Set<String> {
        val out = mutableSetOf<String>()
        val decided = mutableSetOf<String>()
        var limited = false
        for (line in effectiveRules().lines()) {
            val rule = line.trim().removePrefix("-").trim()
            if (rule.isEmpty() || rule.startsWith("#")) continue
            if (rule.startsWith("ROUTE", ignoreCase = true)) limited = '(' in rule
            val m = PROCESS_RULE.matchEntire(rule) ?: continue
            val (app, action) = m.destructured
            if (decided.add(app) && !limited && action.equals("DIRECT", ignoreCase = true)) out += app
        }
        return out
    }

    fun effectiveRules(): String = Routes.mihomo(routes, appsOnly = vpnAppsOnly)

    fun ruledApps(): Set<String> = PROCESS.findAll(effectiveRules()).mapTo(HashSet()) { it.groupValues[1] }

    fun ruleSetUrls(): List<String> = buildList { RULE_SET.each(effectiveRules()) { add(it.group(1)!!) } }

    companion object {
        val MTU_RANGE = 576..9000
        const val HEALTH_MIN_SEC = 3
        val HEALTH_STEPS = listOf(3, 5, 10, 15, 30, 60, 120, 300, 600, 3600)
        const val AUTO_HOME = "yandex.ru, vk.ru, max.ru, gosuslugi.ru"
        private val AUTO_HOME_OLD = setOf(
            "ya.ru, gosuslugi.ru, vk.com",
            "yandex.ru, vk.com, max.ru, gosuslugi.ru",
            "yandex.ru, vk.ru, vk.com, max.ru, gosuslugi.ru"
        )
        const val AUTO_FREE = "google.com, cloudflare.com"
        private const val FILE = "settings.json"
        private const val NOTICES_KEPT = 200

        const val LIVE_UPDATE_SDK = 36

        fun noticeKey(scope: String, text: String): String = scope + ":" + digest(text.trim(), 8, "SHA-1")

        fun dnsList(text: String): List<String> = text.split(Regex("[\\s,]+")).filter { it.isNotEmpty() }
        private val PROCESS = Regex("""(?i)PROCESS-NAME\s*,\s*([\w.]+)""")
        private val PROCESS_RULE = Regex("""(?i)PROCESS-NAME\s*,\s*([\w.]+)\s*,\s*(\w+).*""")
        private val RULE_SET = Regex("""(?im)^\s*-?\s*RULE-SET\s*,\s*(https?://[^,\s]+)""")

        private val saved = Store.Cached(FILE) { text -> jsonOrNull(text)?.let { runCatching { fromJson(it) }.getOrNull() } }

        fun load(ctx: Context): Settings = saved.load(ctx) ?: Settings()

        fun fromJson(o: JSONObject): Settings {
            val (mode, text) = oldMode(o)
            return Settings(
                routing = mode,
                routingFor = o.optJSONObject("routingFor").texts().mapNotNull { (id, key) -> RoutingMode.of(key)?.let { id to it } }.toMap(),
                pingMode = PingMode.of(o.optString("pingMode")) ?: PingMode.ProxyWarm,
                pingOnStart = o.optBoolean("pingOnStart", false),
                sort = ServerSort.of(o.optString("sort")) ?: ServerSort.Default,
                view = ServerView.of(o.optString("view")) ?: ServerView.Groups,
                sectionRadius = o.optInt("cardRadius", o.optInt("sectionRadius", 16).takeIf { it != 16 } ?: 20).coerceIn(0, 32),
                sectionDivider = SectionDivider.of(o.optString("sectionDivider")) ?: SectionDivider.Gap,
                serverInfo = ServerInfo.of(o.optString("serverInfo")) ?: ServerInfo.Description,
                grid = ServerGrid.of(o.optString("grid")) ?: ServerGrid.Auto,
                homeBg = HomeBg.of(o.optString("homeBg")) ?: HomeBg.Dots,
                homeButton = HomeButton.of(o.optString("homeButton")) ?: HomeButton.Speed,
                exitFlags = o.optBoolean("exitFlags", false),
                pingParallel = o.optInt("pingParallel", 16).let { if (it == 0) 32 else it },
                pingTimeout = o.optInt("pingTimeout", 5),
                pingUrl = o.optString("pingUrl"),
                ipUrl = o.optString("ipUrl"),
                fakeDns = o.optBoolean("fakeDns", false),
                serverDns = ServerDns.of(o.optString("serverDns")) ?: ServerDns.Auto,
                serverDnsCustom = o.optString("serverDnsCustom"),
                dnsServers = o.optString("dnsServers"),
                pins = o.optJSONObject("pins").lists(),
                perServerDns = o.optJSONObject("perServerDns").entries { optJSONObject(it).texts() }.filterValues { it.isNotEmpty() },
                hwid = o.optString("hwid"),
                sendHwid = o.optBoolean("sendHwid", true),
                autoUpdate = o.optBoolean("autoUpdate", true),
                subRenew = o.optBoolean("subRenew", false),
                subHeaders = o.optString("subHeaders"),
                subClient = SubClient.of(o.optString("subClient")) ?: SubClient.Happ,
                geoSources = GeoSource.fromJson(o.optJSONArray("geoSources")),
                routes = Routes.old(o) + Routes.fromJson(o.optJSONArray("sets")) + listOf(Routes.text("oldtext", text)).filterNot { it.empty },
                subPlugins = o.optJSONObject("subPlugins").texts(),
                services = Services.fromJson(o.optJSONArray("services")),
                autostart = o.optBoolean("autostart", false),
                wifiPause = o.optBoolean("wifiPause", false),
                lockOff = o.optBoolean("lockOff", false),
                proxyMode = o.optBoolean("proxyMode", false),
                proxyPort = o.optInt("proxyPort", 10808).takeIf { it in 1024..65535 } ?: 10808,
                remoteControl = o.optBoolean("remoteControl", false),
                theme = ThemeMode.of(o.optString("theme")) ?: ThemeMode.System,
                wallpaperColors = o.optBoolean("wallpaperColors", true),
                seedColor = seedOf(o.optString("seedColor")),
                debugLog = o.optBoolean("debugLog", false),
                sendLogs = o.optBoolean("sendLogs", false),
                uiDebug = o.optBoolean("uiDebug", false),
                orbStyle = o.optString("orbStyle", "wave"),
                healthCheck = o.optBoolean("healthCheck", false),
                healthSec = o.optInt("healthSec", o.optInt("healthInterval", 5) * 60).let { s -> HEALTH_STEPS.minBy { kotlin.math.abs(it - s) } },
                healthNotify = o.optBoolean("healthNotify", true),
                autoSwitch = o.optBoolean("autoSwitch", false),
                healthIdle = o.optBoolean("healthIdle", false),
                killSwitch = o.optBoolean("killSwitch", false),
                background = o.optBoolean("background", false),
                notifyDetails = o.optBoolean("notifyDetails", false),
                liveUpdate = o.optBoolean("liveUpdate", true),
                liveChip = LiveChip.of(o.optString("liveChip")) ?: LiveChip.Timer,
                refreshNotices = o.optBoolean("refreshNotices", false),
                mtu = o.optInt("mtu", 0),
                vpnAppsOnly = o.optBoolean("vpnAppsOnly", false),
                fragment = o.optBoolean("fragment", false),
                fragmentLength = o.optString("fragmentLength", Fragment.Light.length),
                fragmentInterval = o.optString("fragmentInterval", Fragment.Light.interval),
                chain = o.optBoolean("chain", false),
                chainSub = o.optString("chainSub"),
                chainProfile = o.optString("chainProfile"),
                autoSelect = o.optBoolean("autoSelect", false),
                autoFeature = o.optBoolean("autoFeature", o.optBoolean("autoSelect", false)),
                autoSkipSubs = o.optJSONArray("autoSkipSubs").names(),
                autoWlSubs = o.optJSONArray("autoWlSubs").names(),
                autoWl = o.optJSONObject("autoWl").lists(),
                autoSkip = o.optJSONObject("autoSkip").lists(),
                autoSkipCountries = o.optJSONArray("autoSkipCountries").names(),
                autoSkipNames = o.optString("autoSkipNames"),
                autoPins = o.optBoolean("autoPins", true),
                autoTransports = o.optJSONArray("autoTransports").names(),
                autoWhitelist = WhitelistMode.of(o.optString("autoWhitelist")) ?: WhitelistMode.Auto,
                autoHome = o.optString("autoHome", AUTO_HOME).takeIf { it.isNotBlank() && it !in AUTO_HOME_OLD } ?: AUTO_HOME,
                autoFree = o.optString("autoFree", AUTO_FREE).ifBlank { AUTO_FREE },
                autoInterval = o.optInt("autoInterval", 15),
                autoMargin = o.optInt("autoMargin", 50),
                reserveOnlyOnWhitelists = o.optBoolean("reserveOnlyOnWhitelists", false),
                autoSpeed = o.optBoolean("autoSpeed", true),
                autoSaveData = o.optBoolean("autoSaveData", false),
                autoNotify = o.optBoolean("autoNotify", true),
                dismissedNotices = o.optJSONArray("dismissedNotices").names()
            )
        }

        private fun oldMode(o: JSONObject): Pair<RoutingMode, String> {
            val key = o.optString("routingMode")
            val mode = RoutingMode.of(key) ?: if (key != "custom" && o.optBoolean("subscriptionRules", true)) RoutingMode.Subscription else RoutingMode.Global
            val text = o.optString("userRules").trim()
            val rows = Routes.rows(text)
            val last = rows.lastOrNull()?.removePrefix("-")?.replace(" ", "")
            return when {
                last.equals("MATCH,DIRECT", true) -> RoutingMode.Direct to text.substringBeforeLast(rows.last()).trim()
                key == "custom" && o.optString("rest") == RuleAction.Direct.key && rows.none { it.startsWith("MATCH", true) } -> RoutingMode.Direct to text
                else -> mode to text
            }
        }

        fun save(ctx: Context, s: Settings) = Store.write(ctx, FILE, s.toJson().toString())

        fun seedHex(argb: Int): String = if (argb == 0) "" else "#%06x".format(argb and 0xFFFFFF)

        fun seedOf(hex: String?): Int = hex?.trim()?.removePrefix("#")?.takeIf { it.length == 6 }?.toIntOrNull(16)?.let { it or (0xFF shl 24) } ?: 0

        fun pruneSubs(ctx: Context) {
            val s = load(ctx)
            val kept = s.onlySubs(Subs.list(ctx).map { it.id }.toSet())
            if (kept != s) save(ctx, kept)
        }

        fun change(ctx: Context, old: Settings, new: Settings) {
            save(ctx, new)
            if (old.serviceDiffers(new) && VpnState.load(ctx).run { status == Status.On || paused || status == Status.Off && old.wifiPause }) {
                runCatching { dev.yzewe.rynet.vpn.RynetService.applySettings(ctx) }
            }
            if (old.exitFlags && !new.exitFlags) Countries.clear(ctx)
            if (old.killSwitch && !new.killSwitch) {
                runCatching { dev.yzewe.rynet.vpn.RynetService.unblock(ctx) }
            }
            val gone = old.geoSources.map { it.id } - new.geoSources.map { it.id }.toSet()
            if (new.effectiveRules() != old.effectiveRules() || new.geoSources != old.geoSources) {
                val app = ctx.applicationContext
                Thread {
                    gone.forEach { GeoDat.remove(app, it) }
                    runCatching {
                        val sub = Subs.selection(app)?.let { sel -> Subs.list(app).firstOrNull { it.id == sel.sub } }
                        if (Geo.update(app, sub?.let { Subs.geoTexts(app, it) }.orEmpty())) dev.yzewe.rynet.vpn.RynetService.applyLists(app)
                    }
                }.start()
            }
        }
    }
}

enum class ServerDns(override val key: String, @StringRes val title: Int) : Keyed {
    Auto("auto", R.string.settings_dns_auto),
    Cloudflare("cloudflare", R.string.settings_dns_cloudflare),
    Google("google", R.string.settings_dns_google),
    System("system", R.string.settings_dns_system),
    Custom("custom", R.string.settings_dns_custom);

    companion object : ByKey<ServerDns>({ entries })
}
