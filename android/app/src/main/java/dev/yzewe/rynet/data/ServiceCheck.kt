package dev.yzewe.rynet.data

import android.content.Context
import android.net.VpnService
import dev.yzewe.rynet.core.Native
import dev.yzewe.rynet.vpn.RynetService
import java.util.concurrent.ConcurrentHashMap
import org.json.JSONArray
import org.json.JSONObject

object ServiceCheck {
    enum class Access(override val key: String) : Keyed {
        Open("ok"),
        Blocked("blocked"),
        Silent("silent"),
        Unknown("unknown");

        companion object : ByKey<Access>({ entries })
    }

    private val cache = ConcurrentHashMap<String, Map<String, Access>>()

    fun key(p: Profile) = p.remarks + "\n" + p.link.orEmpty()

    fun cached(p: Profile): Map<String, Access> = cache[key(p)].orEmpty()

    fun ask(ctx: Context, service: VpnService?, file: String, remarks: String, services: String): String = Native.services(
        service,
        file,
        remarks,
        12_000,
        Tune.json(ctx, Settings.load(ctx), chain = false, exit = null, servers = false).put("services", JSONArray(services)).toString()
    )

    fun ask(ctx: Context, sub: String?, file: String, remarks: String, services: List<Service>): Map<String, Access> {
        val query = JSONArray(services.map(Service::query)).toString()
        val json = runCatching {
            JSONObject(if (sub != null && VpnState.load(ctx).let { it.status.active || it.blocked }) RynetService.services(ctx, Selection(sub, remarks), query) else ask(ctx, null, file, remarks, query))
        }.getOrNull()
        return services.associate { it.probe to (Access.of(json?.optString(it.key)) ?: Access.Unknown) }
    }

    fun run(ctx: Context, sub: String?, file: String, p: Profile, services: List<Service>): Map<String, Access> {
        val found = cached(p) + ask(ctx, sub, file, p.remarks, services)
        cache[key(p)] = found
        return found
    }

    fun shown(services: List<Service>, found: Map<String, Access>): Map<String, Access> {
        val alive = services.any { found[it.probe].let { a -> a == Access.Open || a == Access.Blocked } }
        return found.mapValues { (_, a) -> if (a != Access.Silent) a else if (alive) Access.Blocked else Access.Unknown }
    }
}
