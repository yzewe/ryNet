package dev.yzewe.rynet.vpn

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.annotation.StringRes
import dev.yzewe.rynet.Lang
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.AppIcon
import dev.yzewe.rynet.data.Diag
import dev.yzewe.rynet.data.LiveChip
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.ui.HomeActivity
import dev.yzewe.rynet.ui.Seed
import dev.yzewe.rynet.vpn.RynetService.Companion.ACTION_CONNECT
import dev.yzewe.rynet.vpn.RynetService.Companion.ACTION_DISCONNECT
import dev.yzewe.rynet.vpn.RynetService.Companion.ACTION_PAUSE
import dev.yzewe.rynet.vpn.RynetService.Companion.ALERTS
import dev.yzewe.rynet.vpn.RynetService.Companion.ALERT_ID
import dev.yzewe.rynet.vpn.RynetService.Companion.BRAND_ACCENT
import dev.yzewe.rynet.vpn.RynetService.Companion.CHANNEL
import dev.yzewe.rynet.vpn.RynetService.Companion.EXTRA_REASON
import dev.yzewe.rynet.vpn.RynetService.Companion.FAILING_ALERT_ID
import dev.yzewe.rynet.vpn.RynetService.Companion.FAILING_ALERT_MS
import dev.yzewe.rynet.vpn.RynetService.Companion.NOTIFICATION_ID
import dev.yzewe.rynet.vpn.RynetService.Companion.PAUSED
import dev.yzewe.rynet.vpn.RynetService.Companion.PAUSE_ID
import dev.yzewe.rynet.vpn.RynetService.Details
import dev.yzewe.rynet.vpn.RynetService.Live

internal fun RynetService.builder(channel: String): Notification.Builder = (
    if (Build.VERSION.SDK_INT >= 26) {
        Notification.Builder(this, channel)
    } else {
        @Suppress("DEPRECATION")
        Notification.Builder(
            this
        )
    }
    )
    .apply { accent(Settings.load(this@builder))?.let(::setColor) }

internal fun RynetService.accent(s: Settings): Int? = when {
    s.wallpaperColors && Build.VERSION.SDK_INT >= 31 -> null
    s.seedColor != 0 -> Seed.accent(s.seedColor)
    else -> BRAND_ACCENT
}

private const val UPDATE = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT

internal fun RynetService.openHome(): PendingIntent = PendingIntent.getActivity(this, 0, Intent(this, HomeActivity::class.java), PendingIntent.FLAG_IMMUTABLE)

internal fun RynetService.openHome(code: Int, extra: String): PendingIntent =
    PendingIntent.getActivity(this, code, Intent(this, HomeActivity::class.java).putExtra(extra, true).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), UPDATE)

internal fun RynetService.command(code: Int, action: String, sel: Selection? = null): PendingIntent = PendingIntent.getService(this, code, RynetService.intent(this, action, sel), UPDATE)

internal fun RynetService.reconnect(code: Int, sel: Selection): PendingIntent =
    if (Build.VERSION.SDK_INT >= 26) PendingIntent.getForegroundService(this, code, RynetService.intent(this, ACTION_CONNECT, sel), UPDATE) else command(code, ACTION_CONNECT, sel)

internal fun RynetService.turnOff(code: Int): PendingIntent =
    PendingIntent.getService(this, code, RynetService.intent(this, ACTION_DISCONNECT).putExtra(EXTRA_REASON, "notification"), PendingIntent.FLAG_IMMUTABLE)

internal fun RynetService.action(@StringRes text: Int, run: PendingIntent): Notification.Action = Notification.Action.Builder(null, getString(text), run).build()

internal fun RynetService.channel(id: String, @StringRes name: Int, importance: Int, badge: Boolean = true) {
    val nm = getSystemService(NotificationManager::class.java)
    if (Build.VERSION.SDK_INT >= 26 && nm.getNotificationChannel(id) == null) {
        nm.createNotificationChannel(NotificationChannel(id, getString(name), importance).apply { setShowBadge(badge) })
    }
}

internal fun RynetService.post(id: Int, channel: String, title: String, text: String, open: PendingIntent, big: Boolean = true, actions: List<Notification.Action> = emptyList()) {
    val b = builder(channel)
        .setSmallIcon(notifIcon())
        .setContentTitle(title)
        .setContentText(text)
        .setContentIntent(open)
        .setAutoCancel(true)
    if (big) b.setStyle(Notification.BigTextStyle().bigText(text))
    actions.forEach(b::addAction)
    getSystemService(NotificationManager::class.java).notify(id, b.build())
}

private fun RynetService.alert(id: Int, title: String, text: String, open: PendingIntent = openHome(), big: Boolean = true, actions: List<Notification.Action> = emptyList()) {
    channel(ALERTS, R.string.notif_alerts_channel, NotificationManager.IMPORTANCE_DEFAULT)
    post(id, ALERTS, title, text, open, big, actions)
}

private fun Notification.Builder.promote() {
    try {
        setRequestPromotedOngoing(true)
    } catch (_: NoSuchMethodError) {
        addExtras(android.os.Bundle().apply { putBoolean(Notification.EXTRA_REQUEST_PROMOTED_ONGOING, true) })
    }
}

internal fun RynetService.notifyPaused(sel: Selection, elapsed: Long = 0, title: String = "") {
    getSystemService(NotificationManager::class.java).notify(PAUSE_ID, pausedNotification(sel, wifi = false, elapsed = elapsed, title = title))
}

internal fun RynetService.pausedNotification(sel: Selection, wifi: Boolean, elapsed: Long = 0, title: String = ""): Notification {
    channel(PAUSED, R.string.notif_pause_channel, NotificationManager.IMPORTANCE_LOW)
    val b = builder(PAUSED)
        .setSmallIcon(notifIcon())
        .setContentTitle(if (wifi) getString(R.string.notif_paused_wifi) else getString(R.string.notif_paused))
        .setContentIntent(openHome())
        .setWhen(System.currentTimeMillis())
        .setShowWhen(true)
        .setUsesChronometer(true)
        .addAction(action(R.string.notif_resume, reconnect(3, sel)))
    val off = action(R.string.notif_turn_off, turnOff(4))
    val settings = Settings.load(this)
    val live = !wifi && Build.VERSION.SDK_INT >= 36 && settings.requestsLiveUpdate(Build.VERSION.SDK_INT)
    if (wifi) {
        b.setContentText(getString(R.string.notif_paused_wifi_text))
        b.addAction(off)
    } else if (live && Build.VERSION.SDK_INT >= 36) {
        if (title.isNotBlank()) b.setContentText(title)
        val flag = if (settings.liveChip == LiveChip.Flag) FlagPair.find(title)?.value else null
        b.setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
            .setUsesChronometer(false)
            .setShortCriticalText(flag ?: dev.yzewe.rynet.ui.uptime(resources, elapsed))
            .addAction(off)
            .promote()
    }
    return b.build()
}

internal fun RynetService.notifySwitched(from: String, to: String, why: String) = alert(ALERT_ID, getString(R.string.notif_switched, from, to), why, big = false)

internal fun RynetService.notifyStillFailing(l: Live) {
    val pick = openHome(9, HomeActivity.EXTRA_SERVERS)
    val text = getString(if (Settings.load(this).autoSelect) R.string.notif_failing_auto else R.string.notif_failing, (FAILING_ALERT_MS / 60_000L).toInt())
    Diag.event(this, "vpn", "state" to "failing_alert", "profile" to l.profile)
    alert(
        FAILING_ALERT_ID, getString(R.string.notif_failing_title, l.title), text, pick,
        actions = listOf(action(R.string.notif_retry, reconnect(10, Selection(l.sub, l.profile))), action(R.string.notif_another_server, pick))
    )
}

internal fun RynetService.notifyDead(why: String) = alert(ALERT_ID, getString(R.string.notif_dead), why)

internal fun RynetService.details(l: Live): Details {
    val stats = coreStats()
    val prev = prevStats
    prevStats = stats
    val (down, up) = if (stats != null && prev != null && stats.generation == prev.generation && stats.at > prev.at) {
        val sec = (stats.at - prev.at) / 1000.0
        ((stats.down - prev.down) / sec).toLong().coerceAtLeast(0) to ((stats.up - prev.up) / sec).toLong().coerceAtLeast(0)
    } else {
        0L to 0L
    }
    val ping = lastPing?.let { getString(R.string.notif_ping, it) }.orEmpty()
    val text = "↓ ${speed(down)} · ↑ ${speed(up)}$ping"
    val big = stats?.let { text + "\n" + getString(R.string.notif_traffic, size(it.down), size(it.up)) }
    return Details(l.title, text, big)
}

internal fun RynetService.notifIcon(): Int = iconRes.takeIf { it != 0 } ?: AppIcon.notif(this).also { iconRes = it }

internal fun RynetService.notification(connected: Boolean, blocked: Boolean = false, details: Details? = null): Notification {
    val b = builder(CHANNEL)
        .setSmallIcon(notifIcon())
        .setContentTitle(if (blocked) getString(R.string.notif_blocked) else getString(if (connected) R.string.status_on else R.string.status_connecting))
        .setContentIntent(openHome())
        .setOngoing(true)
        .setOnlyAlertOnce(true)
        .setShowWhen(connected)
    if (connected && !blocked) {
        b.addAction(action(R.string.notif_pause, PendingIntent.getService(this, 2, RynetService.intent(this, ACTION_PAUSE), PendingIntent.FLAG_IMMUTABLE)))
    }
    b.addAction(action(R.string.disconnect, turnOff(1)))
    val l = live
    val settings = Settings.load(this)
    promoted = connected && !blocked && settings.requestsLiveUpdate(Build.VERSION.SDK_INT)
    val chip = if (promoted && l != null) chipText(settings.liveChip, l) else null
    if (chip != null && Build.VERSION.SDK_INT >= 36) {
        b.setShowWhen(false)
        b.setShortCriticalText(chip)
    } else if (connected && !blocked && l != null && l.since > 0) {
        b.setWhen(l.since).setUsesChronometer(true)
    }
    if (promoted) b.promote()
    if (connected && !blocked && l != null && !settings.notifyDetails && settings.requestsLiveUpdate(Build.VERSION.SDK_INT) && l.title.isNotBlank()) b.setContentText(l.title)
    if (connected && l != null && settings.notifyDetails) {
        val d = details ?: details(l)
        b.setContentTitle(d.title).setContentText(d.text).setSubText(getString(R.string.status_on))
        d.big?.let { b.setStyle(Notification.BigTextStyle().bigText(it)) }
    }
    failingNotice(b, connected && !blocked)
    return b.build()
}

internal fun RynetService.fgsType(): Int = if (RynetService.allowed(this)) ServiceInfo.FOREGROUND_SERVICE_TYPE_SYSTEM_EXEMPTED else ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE

internal fun RynetService.startInForeground(connected: Boolean, blocked: Boolean = false) {
    channel(CHANNEL, R.string.channel_vpn, NotificationManager.IMPORTANCE_LOW, badge = false)
    val n = notification(connected, blocked)
    lastShown = null
    shownAs = connected to blocked
    foreground(n)
}

internal fun RynetService.foreground(n: Notification) {
    if (Build.VERSION.SDK_INT >= 34) startForeground(NOTIFICATION_ID, n, fgsType()) else startForeground(NOTIFICATION_ID, n)
}

internal fun RynetService.size(b: Long): String = when {
    b >= 1L shl 30 -> getString(R.string.notif_size_gb).format(Lang.locale, b / (1L shl 30).toDouble())
    b >= 1L shl 20 -> getString(R.string.notif_size_mb).format(Lang.locale, b / (1L shl 20).toDouble())
    b >= 1L shl 10 -> getString(R.string.notif_size_kb).format(Lang.locale, b shr 10)
    else -> getString(R.string.notif_size_b, b)
}

internal fun RynetService.speed(bps: Long): String = size(bps) + getString(R.string.notif_per_second)

private val FlagPair = Regex("[\\x{1F1E6}-\\x{1F1FF}]{2}")

internal fun RynetService.chipText(kind: LiveChip, l: RynetService.Live): String? = when (kind) {
    LiveChip.Timer -> null
    LiveChip.Flag -> FlagPair.find(l.title)?.value
    LiveChip.Ping -> lastPing?.takeIf { it > 0 }?.let { getString(R.string.notif_chip_ping, it) }
    LiveChip.Traffic -> coreStats()?.let { size(it.up + it.down) }
    LiveChip.Connections -> coreStats()?.let { (it.tcpActive + it.udpActive).toString() }
}
