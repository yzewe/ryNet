package dev.yzewe.rynet.vpn

import android.app.NotificationManager
import android.net.VpnService
import android.os.PowerManager
import android.os.SystemClock
import dev.yzewe.rynet.R
import dev.yzewe.rynet.core.Native
import dev.yzewe.rynet.data.AutoSelect
import dev.yzewe.rynet.data.AutoState
import dev.yzewe.rynet.data.Diag
import dev.yzewe.rynet.data.NetMode
import dev.yzewe.rynet.data.Profile
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.WhitelistMode
import dev.yzewe.rynet.data.text
import dev.yzewe.rynet.ui.HomeActivity
import dev.yzewe.rynet.vpn.RynetService.AutoWhy
import dev.yzewe.rynet.vpn.RynetService.Companion.ACTION_AUTO_UNDO
import dev.yzewe.rynet.vpn.RynetService.Companion.AUTO
import dev.yzewe.rynet.vpn.RynetService.Companion.AUTO_DEEP_MS
import dev.yzewe.rynet.vpn.RynetService.Companion.AUTO_ID
import dev.yzewe.rynet.vpn.RynetService.Companion.AUTO_WHITELIST_MS
import dev.yzewe.rynet.vpn.RynetService.Companion.PING_HOSTS_MS
import dev.yzewe.rynet.vpn.RynetService.Companion.underlying
import dev.yzewe.rynet.vpn.RynetService.Live

internal fun RynetService.forWhitelists(s: Settings, sub: String, p: Profile, learned: AutoSelect.Learned): Boolean =
    AutoSelect.sig(p) in learned.yes || AutoSelect.reserve(s, sub, p)

internal fun RynetService.autoDelay(s: Settings, mode: NetMode?): Long? {
    val full = s.autoInterval.takeIf { it > 0 }?.let { it * 60_000L }
    return if (mode == NetMode.Whitelist && s.autoWhitelist == WhitelistMode.Auto) minOf(full ?: Long.MAX_VALUE, AUTO_WHITELIST_MS) else full
}

internal fun RynetService.tunnelUp(): Boolean = synchronized(lock) { tun != null || handle != 0L }

internal fun RynetService.autoPrepare(names: List<String>) {
    if (tunnelUp()) Native.addHosts(resolveHosts(names, budgetMs = PING_HOSTS_MS).toString())
}

internal fun RynetService.autoService(): VpnService? = if (tunnelUp()) this else null

internal fun RynetService.autoPick(requested: Selection, gen: Int): Selection {
    val s = Settings.load(this)
    val t0 = SystemClock.elapsedRealtime()
    autoWasOn = true
    val prev = AutoSelect.load(this)
    AutoSelect.publish(this, (prev ?: AutoState()).copy(running = true))
    val st = runCatching {
        AutoSelect.evaluate(this, s, AutoSelect.Run(underlying(), requested, quick = true, service = autoService(), prepare = ::autoPrepare, alive = { gen == generation }))
    }.onFailure { Diag.event(this, "auto", "state" to "error", "error" to it.text()) }.getOrNull()
    autoFullAt = SystemClock.elapsedRealtime()
    if (st == null) {
        AutoSelect.publish(this, (prev ?: AutoState()).copy(running = false))
        return requested
    }
    AutoSelect.publish(this, st.copy(next = System.currentTimeMillis() + (autoDelay(s, st.mode) ?: 0L).coerceAtMost(24 * 3_600_000L)))
    val to = st.chosen ?: return requested
    Diag.event(this, "auto", "state" to "picked", "mode" to st.mode.key, "to" to to.profile, "pool" to st.total, "ms" to SystemClock.elapsedRealtime() - t0)
    if (gen == generation && to != requested) {
        Subs.select(this, to)
        publishConnecting(to.profile, gen)
    }
    return to
}

internal fun RynetService.autoCheck(why: AutoWhy, error: String? = null) {
    val l = live ?: return
    val gen = generation
    if (!autoRunning.compareAndSet(false, true)) {
        if (why != AutoWhy.Periodic) autoAgain = why
        return
    }
    Thread({
        try {
            autoRun(l, gen, why, error)
        } catch (e: Throwable) {
            Diag.event(this, "auto", "state" to "error", "error" to e.text())
            main.post { if (gen == generation) schedule(Settings.load(this)) }
        } finally {
            AutoSelect.load(this)?.takeIf { it.running }?.let { AutoSelect.publish(this, it.copy(running = false)) }
            autoRunning.set(false)
            autoAgain?.let { again ->
                autoAgain = null
                main.post { autoCheck(again) }
            }
        }
    }, "rynet-auto").start()
}

internal fun RynetService.autoRun(l: Live, gen: Int, why: AutoWhy, error: String?) {
    val s = Settings.load(this)
    if (!s.autoSelect) return
    val failed = why == AutoWhy.Failing || why == AutoWhy.Dead
    val prev = AutoSelect.load(this) ?: AutoState()
    fun plan(st: AutoState) = AutoSelect.publish(this, st.copy(next = System.currentTimeMillis() + (autoDelay(s, st.mode) ?: 0L)))
    fun later() {
        main.post {
            if (gen != generation) return@post
            main.removeCallbacks(autoTick)
            autoDelay(Settings.load(this), AutoSelect.load(this)?.mode)?.let { main.postDelayed(autoTick, it) }
        }
    }
    if (!failed && why != AutoWhy.Asked && getSystemService(PowerManager::class.java).isDeviceIdleMode) return later()
    if (why == AutoWhy.Periodic && !getSystemService(PowerManager::class.java).isInteractive) {
        if (!autoDeferred) Diag.event(this, "auto", "state" to "deferred")
        autoDeferred = true
        plan(prev)
        return later()
    }
    autoDeferred = false
    val net = underlying()
    if (why == AutoWhy.Periodic && prev.mode == NetMode.Whitelist) {
        val dueFull = s.autoInterval > 0 && SystemClock.elapsedRealtime() - autoFullAt >= s.autoInterval * 60_000L
        if (!dueFull && !AutoSelect.freeAgain(s, net)) {
            plan(prev)
            return later()
        }
    }
    val current = Selection(l.sub, l.profile)
    AutoSelect.publish(this, prev.copy(running = true))
    val light = why == AutoWhy.Periodic && SystemClock.elapsedRealtime() - autoDeepAt < AUTO_DEEP_MS
    val st = AutoSelect.evaluate(this, s, AutoSelect.Run(net, current, failed = failed, light = light, service = autoService(), prepare = ::autoPrepare, alive = { gen == generation }))
    trimSoon()
    if (!light) autoDeepAt = SystemClock.elapsedRealtime()
    autoFullAt = SystemClock.elapsedRealtime()
    if (gen != generation) return
    plan(st)
    val to = st.chosen
    val held = !failed && why != AutoWhy.Asked && SystemClock.elapsedRealtime() < autoHoldUntil && st.mode == prev.mode
    Diag.event(this, "auto", "state" to "checked", "why" to why.name.lowercase(), "mode" to st.mode.key, "from" to l.profile, "to" to (to?.profile ?: ""), "held" to held, "light" to light)
    if (to == null || to == current || held) {
        if (to == null && failed) {
            main.post {
                if (gen != generation) return@post
                if (s.healthNotify && error != null) notifyDead(error)
                connect(current)
            }
            return
        }
        return later()
    }
    main.post {
        if (gen != generation) return@post
        Subs.select(this, to)
        if (s.autoNotify) notifyAuto(prev, st, current, to, failed)
        connect(to)
    }
}

internal fun RynetService.autoLook(startId: Int) {
    if (!autoRunning.compareAndSet(false, true)) return
    Thread({
        try {
            val s = Settings.load(this)
            val prev = AutoSelect.load(this) ?: AutoState()
            AutoSelect.publish(this, prev.copy(running = true))
            val st = runCatching { AutoSelect.evaluate(this, s, AutoSelect.Run(underlying(), Subs.selection(this), service = autoService(), prepare = ::autoPrepare)) }.getOrNull()
            AutoSelect.publish(this, st ?: prev.copy(running = false))
            trimSoon()
        } finally {
            autoRunning.set(false)
            val again = autoAgain.also { autoAgain = null }
            main.post {
                if (again != null) autoCheck(again)
                if (idle()) stopSelf(startId)
            }
        }
    }, "rynet-auto").start()
}

internal fun RynetService.notifyAuto(prev: AutoState, st: AutoState, from: Selection, to: Selection, failed: Boolean) {
    channel(AUTO, R.string.auto_channel, NotificationManager.IMPORTANCE_LOW)
    val new = st.candidates.firstOrNull { it.selection == to }
    val old = st.candidates.firstOrNull { it.selection == from }
    val toName = new?.let { listOf(it.flag, it.name).filter(String::isNotBlank).joinToString(" ") } ?: to.profile
    val toMs = new?.ms?.takeIf { it >= 0 }?.let { getString(R.string.auto_notif_ms, it) }.orEmpty()
    val fromName = old?.name ?: from.profile
    val fromMs = old?.ms?.takeIf { it >= 0 }
    val (title, text) = when {
        st.mode == NetMode.Whitelist && prev.mode != NetMode.Whitelist ->
            getString(R.string.auto_notif_whitelists_title) to
                getString(R.string.auto_notif_whitelists_text, toName, toMs)

        st.mode == NetMode.Free && prev.mode == NetMode.Whitelist ->
            getString(R.string.auto_notif_free_title) to
                getString(R.string.auto_notif_free_text, toName, toMs)

        failed -> getString(R.string.auto_notif_failed_title, fromName) to getString(R.string.auto_notif_switched, toName, toMs)

        else -> getString(R.string.auto_notif_faster_title) to
            (
                fromMs?.let { getString(R.string.auto_notif_faster_text, toName, toMs, it, fromName) }
                    ?: getString(R.string.auto_notif_switched, toName, toMs)
                )
    }
    val why = openHome(6, HomeActivity.EXTRA_AUTO_WHY)
    post(
        AUTO_ID, AUTO, title, text, why,
        actions = listOfNotNull(if (failed) null else action(R.string.auto_notif_undo, command(5, ACTION_AUTO_UNDO, from)), action(R.string.auto_notif_why, why))
    )
}
