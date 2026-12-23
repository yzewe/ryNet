package dev.yzewe.rynet.data

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

data class CoverSource(val entry: ModeEntry, val route: Route? = null, val not: List<ModeEntry> = emptyList()) {
    fun json(): JSONObject = key(entry).put("user", route != null).apply { if (not.isNotEmpty()) put("not", JSONArray(not.map(::key))) }

    private fun key(e: ModeEntry) = JSONObject().put("k", e.kind.name.lowercase()).put("v", e.value)
}

data class SubscriptionView(val name: String, val entries: List<ModeEntry>, val rest: RuleAction?)

object RuleCover {
    private val KINDS = mapOf(Part.Site to "domain", Part.Net to "ip", Part.App to "app")

    fun find(ctx: Context, geo: List<GeoSource>, pieces: List<Piece>, sources: List<CoverSource>): Map<Piece, CoverSource> {
        if (pieces.isEmpty() || sources.isEmpty()) return emptyMap()
        val list = JSONArray(sources.map { it.json() })
        return pieces.filter { it.part in KINDS && !it.value.startsWith(Routes.GEOIP) }.groupBy { it.part }.flatMap { (part, all) ->
            all.zip(GeoDat.cover(ctx, geo, KINDS.getValue(part), all.map { it.value }, list)).mapNotNull { (p, at) -> sources.getOrNull(at)?.let { p to it } }
        }.toMap()
    }

    fun of(routes: List<Route>): List<CoverSource> = routes.filter { it.enabled }.flatMap { r ->
        val not = r.except.pieces.mapNotNull { entry(it, r.action) }
        (r.what.pieces.mapNotNull { entry(it, r.action) } + r.rows.mapNotNull { row(it, r.action) }).map { CoverSource(it, r, not) }
    }

    fun of(mode: RoutingMode, subscription: SubscriptionView?): List<CoverSource> = when (mode) {
        RoutingMode.Smart -> ModeRules.smart()
        RoutingMode.Subscription -> subscription?.entries.orEmpty()
        else -> emptyList()
    }.map(::CoverSource)

    fun rest(mode: RoutingMode, subscription: SubscriptionView?): RuleAction = when (mode) {
        RoutingMode.Direct -> RuleAction.Direct
        RoutingMode.Subscription -> subscription?.rest ?: RuleAction.Proxy
        else -> RuleAction.Proxy
    }

    fun subscription(ctx: Context, sel: Selection?): SubscriptionView? {
        val sub = Subs.list(ctx).firstOrNull { it.id == sel?.sub } ?: return null
        val happ = SubscriptionRules.parse(sub.info.routing)
        val own = ModeRules.fromConfig(Subs.rawProfile(ctx, sub.id, sel?.profile?.ifEmpty { null }), sel?.profile?.ifEmpty { null })
        return when {
            own != null -> SubscriptionView(happ?.name.orEmpty(), own.first, own.second)
            happ != null -> SubscriptionView(happ.name, ModeRules.subscription(happ), happ.rest)
            else -> null
        }
    }

    private fun entry(p: Piece, action: RuleAction): ModeEntry? = when (p.part) {
        Part.Category -> ModeEntry(ModeEntry.Kind.GeoSite, p.value, action)
        Part.App -> ModeEntry(ModeEntry.Kind.App, p.value, action)
        Part.Site -> ModeEntry(ModeEntry.Kind.Suffix, p.value, action)
        Part.Word -> ModeEntry(ModeEntry.Kind.Keyword, p.value, action)
        Part.Net -> ModeRules.ip(p.value, action)
        Part.Port -> null
    }

    private fun row(row: String, action: RuleAction): ModeEntry? {
        val f = row.removePrefix("-").split(',').map { it.trim() }
        val v = f.getOrNull(1)?.takeIf { it.isNotEmpty() } ?: return null
        val to = when (if (Routes.aimed(row)) f.getOrNull(2)?.uppercase() else null) {
            null -> action
            "DIRECT" -> RuleAction.Direct
            "REJECT", "REJECT-DROP" -> RuleAction.Block
            else -> RuleAction.Proxy
        }
        val kind = when (f[0].uppercase()) {
            "DOMAIN" -> ModeEntry.Kind.Full
            "DOMAIN-SUFFIX" -> ModeEntry.Kind.Suffix
            "DOMAIN-KEYWORD" -> ModeEntry.Kind.Keyword
            "GEOSITE" -> ModeEntry.Kind.GeoSite
            "GEOIP" -> ModeEntry.Kind.GeoIp
            "IP-CIDR", "IP-CIDR6" -> ModeEntry.Kind.Cidr
            "PROCESS-NAME" -> ModeEntry.Kind.App
            else -> return null
        }
        return ModeEntry(kind, if (kind == ModeEntry.Kind.App) v else v.lowercase(), to)
    }
}
