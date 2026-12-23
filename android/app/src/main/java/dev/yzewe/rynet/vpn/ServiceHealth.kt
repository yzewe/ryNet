package dev.yzewe.rynet.vpn

import android.app.Notification
import android.app.NotificationManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.PowerManager
import android.os.SystemClock
import dev.yzewe.rynet.R
import dev.yzewe.rynet.core.CaRoots
import dev.yzewe.rynet.core.Native
import dev.yzewe.rynet.data.AutoSelect
import dev.yzewe.rynet.data.CoreStats
import dev.yzewe.rynet.data.Diag
import dev.yzewe.rynet.data.NetMode
import dev.yzewe.rynet.data.PingMode
import dev.yzewe.rynet.data.Pings
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Status
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.Tune
import dev.yzewe.rynet.data.VpnState
import dev.yzewe.rynet.ui.HomeActivity
import dev.yzewe.rynet.vpn.RynetService.AutoWhy
import dev.yzewe.rynet.vpn.RynetService.Companion.AUTO_SWITCH_CANDIDATES
import dev.yzewe.rynet.vpn.RynetService.Companion.FAILING_ALERT_ID
import dev.yzewe.rynet.vpn.RynetService.Companion.FAILING_ALERT_MS
import dev.yzewe.rynet.vpn.RynetService.Companion.NOTIFICATION_ID
import dev.yzewe.rynet.vpn.RynetService.Companion.failoverRounds
import dev.yzewe.rynet.vpn.RynetService.Companion.underlying
import dev.yzewe.rynet.vpn.RynetService.Live
import org.json.JSONArray
import org.json.JSONObject

internal fun RynetService.checkHealth() {
    val l = live ?: return
    val gen = generation
    val hg = healthGen
    val settings = Settings.load(this)
    if (!settings.healthCheck) return
    fun again(first: () -> Unit = {}) {
        main.post {
            if (gen != generation || hg != healthGen) return@post
            first()
            main.postDelayed(health, settings.healthSec.coerceAtLeast(Settings.HEALTH_MIN_SEC) * 1000L)
        }
    }
    if (getSystemService(android.os.PowerManager::class.java).isDeviceIdleMode || underlying() == null) return again()
    val stats = coreStats()
    val mark = healthMark
    healthMark = stats
    CoreStats.healthSkip(mark, stats)?.let { skip ->
        Diag.event(this, "vpn", "state" to "check_skipped", "why" to skip.why, "tried" to skip.tried, "ok" to skip.ok)
        return again()
    }
    var why: String? = null
    for (attempt in 0 until 2) {
        if (attempt > 0) Thread.sleep(5000)
        if (gen != generation || handle == 0L) return
        val t0 = SystemClock.elapsedRealtime()
        val r = probe(l, settings)
        if (r is Number && r.toInt() >= 0) {
            lastPing = r.toInt().takeIf { it > 0 } ?: (SystemClock.elapsedRealtime() - t0).toInt()
            lastPing?.let { publishPing(it) }
            why = null
            break
        }
        why = (r as? String)?.takeIf { it.isNotBlank() } ?: getString(R.string.vpn_timeout)
    }
    trimSoon()
    if (gen != generation) return
    if (why == null) return again()
    Diag.event(this, "vpn", "state" to "dead", "error" to why)
    if (settings.autoSelect) {
        lastAutoSwitch = SystemClock.elapsedRealtime()
        autoCheck(AutoWhy.Dead, why)
        return
    }
    if (settings.healthIdle) return again { notifyDead(why) }
    if (settings.autoSwitch && switchAway(l, why, gen, verified = true)) return
    main.post {
        if (gen != generation) return@post
        if (settings.healthNotify) notifyDead(why)
        connect(Selection(l.sub, l.profile))
    }
}

private fun RynetService.pingVia(file: String, names: List<String>, exit: Selection?, settings: Settings): JSONObject {
    CaRoots.ensure()
    val tune = Tune.json(this, settings, chain = exit != null, exit = exit, servers = false).toString()
    return JSONObject(Native.ping(this, file, JSONArray(names).toString(), PingMode.Proxy.code, names.size.coerceIn(1, AUTO_SWITCH_CANDIDATES), (settings.pingTimeout * 1000).coerceAtLeast(5000), null, settings.pingUrl, tune))
}

internal fun RynetService.probe(l: Live, settings: Settings): Any? = runCatching {
    Subs.source(this, l.sub)?.let { pingVia(it, listOf(l.profile), Selection(l.sub, l.profile), settings).opt(l.profile) }
}.getOrNull()

internal fun RynetService.answers(l: Live, settings: Settings): Boolean = (probe(l, settings) as? Number)?.toInt()?.let { it >= 0 } == true

internal fun RynetService.coreStats() = (statsMap ?: CoreStats.open(this)?.also { statsMap = it })?.read()

internal fun RynetService.showFailing(l: Live) {
    if (destroyed || !serverFailing || live !== l || failingLive === l) return
    failingLive = l
    failingCore = coreStats()?.generation
    failingAlerted = false
    main.removeCallbacks(failingCheck)
    main.postDelayed(failingCheck, FAILING_ALERT_MS)
    Diag.event(this, "vpn", "state" to "failing_shown", "profile" to l.profile)
    VpnState.publish(this, VpnState(Status.On, l.profile, l.since, failing = true))
    showOngoing()
}

internal fun RynetService.clearFailing() {
    val l = failingLive ?: return
    failingLive = null
    main.removeCallbacks(failingCheck)
    cancelFailingAlert()
    if (live !== l) return
    Diag.event(this, "vpn", "state" to "failing_cleared", "profile" to l.profile)
    VpnState.publish(this, VpnState(Status.On, l.profile, l.since))
    showOngoing()
}

internal fun RynetService.cancelFailingAlert() {
    if (!failingAlerted) return
    failingAlerted = false
    runCatching { getSystemService(NotificationManager::class.java).cancel(FAILING_ALERT_ID) }
}

internal fun RynetService.showOngoing() {
    runCatching {
        lastShown = null
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification(connected = true))
    }
}

internal fun RynetService.failingNotice(b: Notification.Builder, connected: Boolean) {
    val l = failingLive?.takeIf { connected && it === live } ?: return
    b.setContentTitle(getString(R.string.notif_server_down))
    if (!Settings.load(this).notifyDetails) b.setContentText(l.title) else b.setSubText(null)
    b.setActions(
        action(R.string.notif_retry, reconnect(7, Selection(l.sub, l.profile))),
        action(R.string.notif_another_server, openHome(8, HomeActivity.EXTRA_SERVERS)),
        action(R.string.disconnect, turnOff(1))
    )
}

internal fun RynetService.switchAway(l: Live, why: String, gen: Int, verified: Boolean, retry: Int = 0): Boolean {
    lastAutoSwitch = SystemClock.elapsedRealtime()
    val cm = getSystemService(ConnectivityManager::class.java)
    val caps = underlying()?.let { cm.getNetworkCapabilities(it) }
    switchMissed = null
    if (caps == null || caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_CAPTIVE_PORTAL)) {
        Diag.event(this, "vpn", "state" to "auto-switch", "result" to "no network")
        switchMissed = "no network"
        return false
    }
    val settings = Settings.load(this)
    val file = Subs.source(this, l.sub) ?: return false
    fun probe(names: List<String>, exit: Selection?): Map<String, Int> = runCatching {
        val json = pingVia(file, names, exit, settings)
        names.associateWith { (json.opt(it) as? Number)?.toInt() ?: -1 }
    }.getOrDefault(emptyMap())
    if (!verified && (probe(listOf(l.profile), Selection(l.sub, l.profile))[l.profile] ?: -1) >= 0) {
        Diag.event(this, "vpn", "state" to "auto-switch", "result" to "server answers")
        switchMissed = "server answers"
        return false
    }
    val pings = Pings.forSub(this, l.sub).results
    val netMode = AutoSelect.load(this)?.mode
    val others = Subs.servers(this, l.sub).filter {
        it.supported && it.remarks != l.profile &&
            !AutoSelect.heldBack(settings, netMode ?: NetMode.Free, AutoSelect.reserve(settings, l.sub, it))
    }
    val lastResort = if (netMode == NetMode.Whitelist) {
        emptySet()
    } else {
        val learned = AutoSelect.learned(this)
        others.filter { forWhitelists(settings, l.sub, it, learned) }.map { it.remarks }.toSet()
    }
    var best: String? = null
    for (round in failoverRounds(others.map { it.remarks }, pings, lastResort, AUTO_SWITCH_CANDIDATES)) {
        if (gen != generation) break
        val res = probe(round, null)
        best = round.filter { (res[it] ?: -1) >= 0 }.minByOrNull { res[it] ?: Int.MAX_VALUE }
        if (best != null) break
    }
    if (best == null || gen != generation || (live != null && live !== l)) {
        switchMissed = if (best == null) "no candidates" else "superseded"
        Diag.event(this, "vpn", "state" to "auto-switch", "result" to switchMissed)
        return false
    }
    Diag.event(this, "vpn", "state" to "auto-switch", "from" to l.profile, "to" to best, "why" to why)
    main.post {
        if (gen != generation) return@post
        Subs.select(this, Selection(l.sub, best))
        if (settings.healthNotify) notifySwitched(l.profile, best, why)
        connect(Selection(l.sub, best), retry)
    }
    return true
}

internal fun RynetService.publishPing(ms: Int) {
    main.post {
        val s = VpnState.load(this)
        if (live != null && s.status == Status.On && s.ping != ms) VpnState.publish(this, s.copy(ping = ms))
    }
}
