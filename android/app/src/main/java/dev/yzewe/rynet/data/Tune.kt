package dev.yzewe.rynet.data

import android.content.Context
import org.json.JSONObject

object Tune {
    fun json(ctx: Context, s: Settings, chain: Boolean, exit: Selection?, servers: Boolean = true): JSONObject {
        val o = JSONObject().put("serverDns", s.serverDnsArg())
        val entry = s.chainEntry()
        if (chain && entry != null && entry != exit) {
            server(ctx, entry)?.let { o.put("chain", it) }
        }
        val list = org.json.JSONArray()
        if (servers) {
            for ((group, tag) in Routes.servers(s.routes)) {
                val found = group.flatMap { Subs.best(ctx, it) }.distinct().mapNotNull { server(ctx, it) }
                val first = found.firstOrNull()?.put("tag", tag) ?: continue
                if (found.size > 1) first.put("backups", org.json.JSONArray(found.drop(1)))
                list.put(first)
            }
        }
        if (list.length() > 0) o.put("servers", list)
        if (s.fragment) {
            o.put("fragment", JSONObject().put("length", s.fragmentLength.trim()).put("interval", s.fragmentInterval.trim()))
        }
        if (s.background) o.put("keepalive", true)
        return o
    }

    private fun server(ctx: Context, sel: Selection): JSONObject? = Subs.source(ctx, sel.sub)?.let { JSONObject().put("file", it).put("profile", sel.profile) }

    fun entry(ctx: Context, s: Settings, exit: Selection?): Profile? {
        val e = s.chainEntry()?.takeIf { it != exit } ?: return null
        return Subs.servers(ctx, e.sub).byRemarks(e.profile)
    }
}
