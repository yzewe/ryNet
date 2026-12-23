package dev.yzewe.rynet.vpn

import android.app.AlarmManager
import android.app.KeyguardManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import dev.yzewe.rynet.core.Native
import dev.yzewe.rynet.data.Diag
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Status
import dev.yzewe.rynet.data.VpnState
import dev.yzewe.rynet.vpn.RynetService.Companion.ACTION_LOCK_OFF
import dev.yzewe.rynet.vpn.RynetService.Companion.AUTO_NET_MS
import dev.yzewe.rynet.vpn.RynetService.Companion.LOCK_OFF_MS
import dev.yzewe.rynet.vpn.RynetService.Companion.WIFI_SETTLE_MS
import dev.yzewe.rynet.vpn.RynetService.Companion.underlying
import java.net.Inet4Address
import java.net.InetAddress

internal fun NetworkCapabilities?.score(): Int =
    (if (this?.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) == true) 2 else 0) + (if (this?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) == true) 1 else 0)

internal fun moved(was: List<InetAddress>, now: List<InetAddress>): Boolean =
    was.groupBy { it is Inet4Address }.values.any { family -> family.none { it in now } }

private fun RynetService.tellCore(network: Network, cut: Boolean) {
    val dns = systemDns(network).toString()
    if (!cut && dns == coreDns) return
    coreDns = dns
    synchronized(lock) { if (handle != 0L) Native.networkChanged(handle, dns, cut) }
    Diag.event(this, "net", "state" to if (cut) "changed" else "dns")
    if (!cut) return
    main.removeCallbacks(autoNet)
    if (Settings.load(this).autoSelect) main.postDelayed(autoNet, AUTO_NET_MS)
}

internal fun RynetService.watchNetwork() {
    if (netCallback != null) return
    val cm = getSystemService(ConnectivityManager::class.java)
    var current: Network? = null
    var addresses = emptyList<InetAddress>()
    val onBest = { network: Network ->
        if (current != network) {
            tellCore(network, cut = current != null)
            addresses = emptyList()
        }
        current = network
        underlying = network
    }
    val onLink = { network: Network, link: LinkProperties ->
        if (network == current) {
            val now = link.linkAddresses.map { it.address }.filterNot { it.isLinkLocalAddress }
            tellCore(network, cut = moved(addresses, now))
            addresses = now
        }
    }
    val request = NetworkRequest.Builder()
        .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
        .addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
        .build()
    val cb = if (Build.VERSION.SDK_INT >= 31) {
        object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = onBest(network)
            override fun onLinkPropertiesChanged(network: Network, link: LinkProperties) = onLink(network, link)
        }
    } else {
        object : ConnectivityManager.NetworkCallback() {
            private val seen = HashMap<Network, NetworkCapabilities>()
            private fun pick() {
                seen.entries.maxByOrNull { it.value.score() }?.let { onBest(it.key) }
            }
            override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                seen[network] = caps
                pick()
            }
            override fun onLinkPropertiesChanged(network: Network, link: LinkProperties) = onLink(network, link)
            override fun onLost(network: Network) {
                seen.remove(network)
                pick()
            }
        }
    }
    runCatching {
        if (Build.VERSION.SDK_INT >= 31) {
            cm.registerBestMatchingNetworkCallback(request, cb, Handler(Looper.getMainLooper()))
        } else if (Build.VERSION.SDK_INT >= 26) {
            cm.registerNetworkCallback(request, cb, Handler(Looper.getMainLooper()))
        } else {
            cm.registerNetworkCallback(request, cb)
        }
    }.onSuccess { netCallback = cb }
}

internal fun RynetService.lockAlarm(): PendingIntent = command(7, ACTION_LOCK_OFF)

internal fun RynetService.watchLock() {
    if (lockWatch != null) return
    val r = object : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) {
            val am = getSystemService(AlarmManager::class.java) ?: return
            when (i.action) {
                Intent.ACTION_SCREEN_OFF -> am.setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + LOCK_OFF_MS, lockAlarm())
                Intent.ACTION_USER_PRESENT -> am.cancel(lockAlarm())
                Intent.ACTION_SCREEN_ON -> if (getSystemService(KeyguardManager::class.java)?.isKeyguardLocked != true) am.cancel(lockAlarm())
            }
        }
    }
    val filter = IntentFilter().apply {
        addAction(Intent.ACTION_SCREEN_OFF)
        addAction(Intent.ACTION_SCREEN_ON)
        addAction(Intent.ACTION_USER_PRESENT)
    }
    runCatching { if (Build.VERSION.SDK_INT >= 33) registerReceiver(r, filter, Context.RECEIVER_NOT_EXPORTED) else registerReceiver(r, filter) }.onSuccess { lockWatch = r }
}

internal fun RynetService.unwatchLock() {
    lockWatch?.let { runCatching { unregisterReceiver(it) } }
    lockWatch = null
    runCatching { getSystemService(AlarmManager::class.java)?.cancel(lockAlarm()) }
}

internal fun RynetService.watchWifi(settings: Settings) {
    if (wifiWatch != null || !settings.wifiPause) return
    val cm = getSystemService(ConnectivityManager::class.java)
    val request = NetworkRequest.Builder()
        .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
        .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
        .addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
        .build()
    val cb = object : ConnectivityManager.NetworkCallback() {
        override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
            val ok = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
            main.post { if (if (ok) wifiNets.add(network) else wifiNets.remove(network)) settleWifi() }
        }
        override fun onLost(network: Network) {
            main.post { if (wifiNets.remove(network)) settleWifi() }
        }
    }
    runCatching { cm.registerNetworkCallback(request, cb) }.onSuccess { wifiWatch = cb }
    main.postDelayed(wifiCheck, WIFI_SETTLE_MS)
}

internal fun RynetService.settleWifi() {
    main.removeCallbacks(wifiCheck)
    main.postDelayed(wifiCheck, if (onWifi == null) 0L else WIFI_SETTLE_MS)
}

internal fun RynetService.unwatchWifi() {
    main.removeCallbacks(wifiCheck)
    wifiWatch?.let { cb -> runCatching { getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(cb) } }
    wifiWatch = null
    wifiNets.clear()
    onWifi = null
    wifiPaused = null
}

internal fun RynetService.checkWifi() {
    val now = wifiNets.isNotEmpty()
    val was = onWifi
    onWifi = now
    if (was == null || was == now || destroyed) return
    if (now) {
        val l = live ?: return
        if (Build.VERSION.SDK_INT >= 29 && isLockdownEnabled) return
        val sel = Selection(l.sub, l.profile)
        wifiPaused = sel
        generation++
        stopCore()
        closeTun()
        Diag.event(this, "vpn", "state" to "off", "reason" to "wifi")
        VpnState.publish(this, VpnState(Status.Off))
        val n = pausedNotification(sel, wifi = true)
        runCatching { foreground(n) }
    } else {
        val sel = wifiPaused ?: return
        wifiPaused = null
        alone = true
        connect(sel)
    }
}
