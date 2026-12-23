package dev.yzewe.rynet.vpn

import android.os.Messenger
import android.os.SystemClock
import dev.yzewe.rynet.R
import dev.yzewe.rynet.core.CaRoots
import dev.yzewe.rynet.core.Native
import dev.yzewe.rynet.core.PingSink
import dev.yzewe.rynet.data.Countries
import dev.yzewe.rynet.data.Pings
import dev.yzewe.rynet.data.Profile
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.ServiceCheck
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.Subscription
import dev.yzewe.rynet.data.Tune
import dev.yzewe.rynet.data.byRemarks
import dev.yzewe.rynet.vpn.RynetService.Companion.PING_STUCK_MS
import org.json.JSONArray
import org.json.JSONObject

internal fun RynetService.subFile(id: String): String = Subs.source(this, id) ?: error(getString(R.string.vpn_no_subscription))

internal fun RynetService.ping(sub: String, startId: Int, only: String? = null, names: List<String>? = null) {
    if (names != null && names.isEmpty()) return
    val now = SystemClock.elapsedRealtime()
    if (pinging && now - pingSince < PING_STUCK_MS) return
    pinging = true
    pingSince = now
    pingingSub = sub
    val gen = ++pingGen
    val prev = Pings.forSub(this, sub).restart(only, names)
    Pings.publish(this, prev)
    fun with(got: Map<String, Pair<Int, String?>>) = Pings(
        sub,
        prev.results + got.mapValues { it.value.first },
        errors = prev.errors.filterKeys { it !in got } + got.mapNotNull { (k, v) -> v.second?.let { k to it } }.toMap()
    )
    Thread({
        val parsed = runCatching {
            val file = subFile(sub)
            val all = Subs.servers(this, sub).let { if (Subs.split(this, sub)) Subscription.split(it) else it }
            val targets = when {
                names != null -> all.filter { it.remarks in names }
                only == null -> all
                only.endsWith(Profile.MEMBER_SEP) -> all.byRemarks(only.dropLast(1))?.members.orEmpty()
                else -> listOfNotNull(all.byRemarks(only))
            }.filter { it.supported }
            val names = targets.map { it.remarks }
            autoPrepare(targets.flatMap { it.hosts }.distinct())
            val settings = Settings.load(this)
            val live = java.util.concurrent.ConcurrentHashMap<String, Pair<Int, String?>>()
            var shownAt = 0L
            val sink = PingSink { name, ms, error ->
                live[name] = if (ms >= 0) ms to null else Pings.classify(error ?: "")
                val now = android.os.SystemClock.elapsedRealtime()
                if (gen == pingGen && (now - shownAt >= maxOf(150, names.size / 8) || live.size == names.size)) {
                    shownAt = now
                    Pings.publish(this, with(live).copy(running = true, done = live.size, total = names.size, target = only, targets = names))
                }
            }
            CaRoots.ensure()
            val json = JSONObject(
                Native.ping(
                    autoService(), file, JSONArray(names).toString(), settings.pingMode.code,
                    settings.pingParallel, settings.pingTimeout * 1000, sink, settings.pingUrl,
                    Tune.json(this, settings, chain = false, exit = null, servers = false).toString()
                )
            )
            json.keys().asSequence().associateWith { Pings.classify(json.opt(it)) }
        }.getOrElse { emptyMap() }
        if (gen != pingGen) return@Thread
        val endpoints = Countries.endpoints(Subs.profiles(this, sub))
        val ask = Settings.load(this).takeIf { it.exitFlags }?.let { s ->
            val known = Countries.load(this, sub, endpoints)
            parsed.filter { (k, v) -> v.first >= 0 && k !in known }.keys.toList().takeIf { it.isNotEmpty() }?.let { s to it }
        }
        Pings.publish(this, with(parsed))
        pinging = false
        val next = pingQueue.poll()
        if (next != null) main.post { ping(next, startId) }
        if (ask != null) {
            geo.incrementAndGet()
            runCatching {
                val (s, names) = ask
                val file = Subs.source(this, sub) ?: return@runCatching
                val json = JSONObject(
                    Native.countries(
                        autoService(),
                        file,
                        JSONArray(names).toString(),
                        s.pingParallel,
                        s.pingTimeout * 1000,
                        Tune.json(this, s, chain = false, exit = null, servers = false).toString()
                    )
                )
                Countries.put(this, sub, json.keys().asSequence().associateWith { json.getString(it) }, endpoints)
            }
            geo.decrementAndGet()
        }
        if (next == null && idle()) stopSelf(startId)
    }, "rynet-ping").start()
}

internal fun RynetService.services(sel: Selection, list: String, reply: Messenger, startId: Int) {
    geo.incrementAndGet()
    Thread({
        val answer = runCatching {
            val file = subFile(sel.sub)
            autoPrepare(Subs.servers(this, sel.sub).byRemarks(sel.profile)?.hosts.orEmpty())
            CaRoots.ensure()
            ServiceCheck.ask(this, autoService(), file, sel.profile, list)
        }.getOrDefault("")
        RynetService.answer(reply, answer)
        geo.decrementAndGet()
        if (idle()) stopSelf(startId)
    }, "rynet-services").start()
}
