package dev.yzewe.rynet.vpn

import android.app.ActivityManager
import android.app.AlarmManager
import android.app.AppOpsManager
import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.IpPrefix
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.os.ParcelFileDescriptor
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import dev.yzewe.rynet.Lang
import dev.yzewe.rynet.R
import dev.yzewe.rynet.core.CaRoots
import dev.yzewe.rynet.core.Native
import dev.yzewe.rynet.core.PingSink
import dev.yzewe.rynet.core.SpeedSink
import dev.yzewe.rynet.data.AppIcon
import dev.yzewe.rynet.data.AutoSelect
import dev.yzewe.rynet.data.AutoState
import dev.yzewe.rynet.data.CoreProc
import dev.yzewe.rynet.data.CoreStats
import dev.yzewe.rynet.data.Countries
import dev.yzewe.rynet.data.Diag
import dev.yzewe.rynet.data.ExitIp
import dev.yzewe.rynet.data.Geo
import dev.yzewe.rynet.data.Local
import dev.yzewe.rynet.data.NetMode
import dev.yzewe.rynet.data.PingMode
import dev.yzewe.rynet.data.Pings
import dev.yzewe.rynet.data.Profile
import dev.yzewe.rynet.data.Reports
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.SpeedResult
import dev.yzewe.rynet.data.SpeedRun
import dev.yzewe.rynet.data.SpeedTest
import dev.yzewe.rynet.data.Status
import dev.yzewe.rynet.data.Store
import dev.yzewe.rynet.data.Sub
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.TunRoutes
import dev.yzewe.rynet.data.Tune
import dev.yzewe.rynet.data.VpnState
import dev.yzewe.rynet.data.WhitelistMode
import dev.yzewe.rynet.data.appBuild
import dev.yzewe.rynet.data.appVersion
import dev.yzewe.rynet.data.byRemarks
import dev.yzewe.rynet.data.strings
import dev.yzewe.rynet.ui.HomeActivity
import dev.yzewe.rynet.ui.Seed
import java.net.Inet4Address
import java.net.InetAddress
import org.json.JSONArray
import org.json.JSONObject

class RynetService : VpnService() {
    @Volatile internal var handle = 0L

    @Volatile internal var generation = 0

    @Volatile internal var destroyed = false

    @Volatile private var lastStartId = 0
    internal val lock = Any()
    private val connector = CONNECTOR
    private val livePinging = java.util.concurrent.atomic.AtomicBoolean(false)
    private val connecting = java.util.concurrent.atomic.AtomicInteger()
    internal val geo = java.util.concurrent.atomic.AtomicInteger()

    @Volatile internal var pinging = false

    @Volatile internal var pingGen = 0

    @Volatile internal var pingSince = 0L

    @Volatile internal var pingingSub: String? = null
    internal val pingQueue = java.util.concurrent.ConcurrentLinkedQueue<String>()
    internal var netCallback: ConnectivityManager.NetworkCallback? = null

    @Volatile internal var coreDns: String? = null
    internal var wifiWatch: ConnectivityManager.NetworkCallback? = null
    internal val wifiNets = HashSet<Network>()
    internal var onWifi: Boolean? = null

    @Volatile internal var wifiPaused: Selection? = null

    @Volatile internal var timedPause: Selection? = null
    internal val resume = Runnable { endPause() }
    internal val resumeExact = android.app.AlarmManager.OnAlarmListener { endPause() }
    internal var lockWatch: BroadcastReceiver? = null
    internal val wifiCheck = Runnable { checkWifi() }

    internal class Live(val sub: String, val profile: String, val title: String, val since: Long = 0, val link: String? = null)

    @Volatile internal var live: Live? = null

    @Volatile private var applied: Pair<Selection, Settings>? = null

    @Volatile internal var lastPing: Int? = null
    internal val main = Handler(Looper.getMainLooper())
    internal var prevStats: CoreStats.Snapshot? = null
    internal var statsMap: CoreStats? = null
    private var ticking = false
    internal var lastShown: String? = null
    internal var shownAs: Pair<Boolean, Boolean>? = null
    internal var promoted = false
    private val tick = object : Runnable {
        override fun run() {
            if (handle == 0L || live == null) return
            if (!getSystemService(android.os.PowerManager::class.java).isInteractive) {
                if (!screenRegistered) main.postDelayed(this, 30_000)
                return
            }
            val l = live ?: return
            val s = Settings.load(this@RynetService)
            val d = if (s.notifyDetails) details(l) else null
            val shown = "$d|${chipText(s.liveChip, l)}|${failingLive === l}"
            if (shown != lastShown) {
                getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification(connected = true, details = d))
                lastShown = shown
            }
            main.postDelayed(this, 2000)
        }
    }
    private val screen = object : android.content.BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) {
            if (i.action != Intent.ACTION_USER_PRESENT) {
                main.removeCallbacks(tick)
                Native.setQuiet(i.action == Intent.ACTION_SCREEN_OFF)
            }
            if (ticking && i.action == Intent.ACTION_SCREEN_ON) main.post(tick)
            if (autoDeferred && i.action != Intent.ACTION_SCREEN_OFF) {
                main.removeCallbacks(autoScreen)
                main.postDelayed(autoScreen, if (i.action == Intent.ACTION_USER_PRESENT) AUTO_SCREEN_MS else AUTO_SCREEN_LIT_MS)
            }
        }
    }
    private var screenRegistered = false
    internal val health = Runnable {
        if (checking.compareAndSet(false, true)) {
            Thread({
                try {
                    checkHealth()
                } finally {
                    checking.set(false)
                }
            }, "rynet-health").start()
        }
    }
    private val checking = java.util.concurrent.atomic.AtomicBoolean(false)
    private val trim = Runnable { Thread({ Runtime.getRuntime().gc() }, "rynet-trim").start() }
    internal fun trimSoon() {
        main.removeCallbacks(trim)
        main.postDelayed(trim, TRIM_MS)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val result = command(intent, startId)
        return if (working()) START_STICKY else result
    }

    private fun command(intent: Intent?, startId: Int): Int {
        lastStartId = startId
        when (intent?.action) {
            ACTION_LOCK_OFF -> {
                val locked = getSystemService(KeyguardManager::class.java)?.isKeyguardLocked == true ||
                    getSystemService(PowerManager::class.java)?.isInteractive == false
                if (locked && Settings.load(this).lockOff && (live != null || wifiPaused != null || timedPause != null)) {
                    disconnect("screen locked")
                } else if (idle()) {
                    stopSelf(startId)
                }
                return START_NOT_STICKY
            }

            ACTION_DISCONNECT -> {
                disconnect(intent.getStringExtra(EXTRA_REASON) ?: "unknown")
                return START_NOT_STICKY
            }

            ACTION_PAUSE -> {
                val l = live
                if (l == null) {
                    if (idle()) stopSelf(startId)
                    return START_NOT_STICKY
                }
                val minutes = intent.getIntExtra(EXTRA_MINUTES, 0)
                if (minutes > 0) {
                    Diag.event(this, "vpn", "state" to "off", "reason" to "pause", "minutes" to minutes)
                    pauseUntil(Selection(l.sub, l.profile), System.currentTimeMillis() + minutes * 60_000L)
                    return START_STICKY
                }
                val elapsed = if (l.since > 0) System.currentTimeMillis() - l.since else 0L
                disconnect("pause")
                notifyPaused(Selection(l.sub, l.profile), elapsed, l.title)
                return START_NOT_STICKY
            }

            ACTION_RESUME -> {
                if (timedPause == null && VpnState.load(this).paused) timedPause = Subs.selection(this)
                endPause()
                if (!idle()) return START_STICKY
                stopSelf(startId)
                return START_NOT_STICKY
            }

            ACTION_UNBLOCK -> {
                val blocked = synchronized(lock) { handle == 0L && tun != null } && connecting.get() == 0
                if (blocked && !Settings.load(this).killSwitch) {
                    if (netWait != null) closeTun() else disconnect("kill switch off")
                } else if (idle()) {
                    stopSelf(startId)
                }
                return START_NOT_STICKY
            }

            ACTION_SETTINGS -> {
                val s = Settings.load(this)
                when {
                    handle != 0L && live != null -> {
                        if (promoted && !s.requestsLiveUpdate(Build.VERSION.SDK_INT)) {
                            stopForeground(STOP_FOREGROUND_REMOVE)
                            startInForeground(connected = true)
                        } else {
                            showOngoing()
                        }
                        schedule(s)
                        if (s.wifiPause) watchWifi(s) else unwatchWifi()
                        if (s.lockOff) watchLock() else unwatchLock()
                    }

                    wifiPaused != null -> {
                        if (!s.wifiPause) {
                            disconnect("wifi pause off")
                        } else if (s.lockOff) {
                            watchLock()
                        } else {
                            unwatchLock()
                        }
                    }

                    timedPause != null -> if (s.lockOff) watchLock() else unwatchLock()

                    idle() -> stopSelf(startId)
                }
                return START_NOT_STICKY
            }

            ACTION_APPLY -> {
                val (sel, was) = applied ?: (null to null)
                if (sel != null && was != null && VpnState.load(this).status.active && (intent.getBooleanExtra(EXTRA_LISTS, false) || Settings.load(this).on(sel).tunnelDiffers(was))) connect(sel)
                if (idle()) stopSelf(startId)
                return START_NOT_STICKY
            }

            ACTION_PING_ALL -> {
                pingQueue.clear()
                intent.getStringArrayListExtra(EXTRA_SUBS)?.let { pingQueue.addAll(it) }
                if (!pinging) pingQueue.poll()?.let { ping(it, startId) } ?: run { if (idle()) stopSelf(startId) }
                return START_NOT_STICKY
            }

            ACTION_PING -> {
                pingQueue.clear()
                intent.getStringExtra(EXTRA_SUB)?.let { ping(it, startId, intent.getStringExtra(EXTRA_PROFILE), intent.getStringArrayListExtra(EXTRA_NAMES)) }
                return START_NOT_STICKY
            }

            ACTION_SPEEDTEST -> {
                val sel = intent.selection()
                if (sel != null) {
                    speedtest(sel, startId)
                } else if (idle()) {
                    stopSelf(startId)
                }
                return START_NOT_STICKY
            }

            ACTION_SERVICES -> {
                val sel = Selection(intent.getStringExtra(EXTRA_SUB).orEmpty(), intent.getStringExtra(EXTRA_PROFILE).orEmpty())
                @Suppress("DEPRECATION")
                intent.getParcelableExtra<Messenger>(EXTRA_REPLY)?.let { services(sel, intent.getStringExtra(EXTRA_SERVICES) ?: "[]", it, startId) }
                return START_NOT_STICKY
            }

            ACTION_TRAFFIC -> {
                @Suppress("DEPRECATION")
                intent.getParcelableExtra<Messenger>(EXTRA_REPLY)?.let { answer(it, runCatching { Native.traffic() }.getOrDefault("")) }
                if (idle()) stopSelf(startId)
                return START_NOT_STICKY
            }

            ACTION_PING_CANCEL -> {
                cancelPing()
                if (idle()) stopSelf(startId)
                return START_NOT_STICKY
            }

            ACTION_SPEEDTEST_CANCEL -> {
                speedCancel = true
                Native.speedtestCancel()
                if (!speeding && idle()) stopSelf(startId)
                return START_NOT_STICKY
            }

            ACTION_LIVE_PING -> {
                val l = live
                if (l != null && handle != 0L) {
                    measure(l)
                } else if (idle()) {
                    stopSelf(startId)
                }
                return START_NOT_STICKY
            }

            ACTION_PROBE -> {
                val tid = synchronized(lock) { if (handle != 0L) Native.coreTid(handle) else -1 }
                if (tid >= 0) {
                    CoreProc.sample(this, tid)
                } else if (idle()) {
                    stopSelf(startId)
                }
                return START_NOT_STICKY
            }

            ACTION_HPROF -> {
                val path = intent?.getStringExtra(EXTRA_PATH)
                if (path != null) Thread { dev.yzewe.rynet.data.Profiling.dumpHeap(java.io.File(path)) }.start()
                if (idle()) stopSelf(startId)
                return START_NOT_STICKY
            }

            ACTION_AUTO_CHECK -> {
                if (live != null && handle != 0L) autoCheck(AutoWhy.Asked) else autoLook(startId)
                return START_NOT_STICKY
            }

            ACTION_AUTO_UNDO -> {
                val sel = intent.selection()
                getSystemService(NotificationManager::class.java).cancel(AUTO_ID)
                if (sel != null && live != null) {
                    autoHoldUntil = SystemClock.elapsedRealtime() + AUTO_HOLD_MS
                    Diag.event(this, "auto", "state" to "undo", "to" to sel.profile)
                    Subs.select(this, sel)
                    connect(sel)
                } else if (idle()) {
                    stopSelf(startId)
                }
                return START_NOT_STICKY
            }

            ACTION_ICON -> {
                iconRes = 0
                val shown = shownAs
                if (!idle() && shown != null) {
                    lastShown = null
                    runCatching { getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification(shown.first, shown.second)) }
                } else if (idle()) {
                    stopSelf(startId)
                }
                return START_NOT_STICKY
            }

            ACTION_FLUSH_LOG -> {
                Native.flushLog()
                if (idle()) stopSelf(startId)
                return START_NOT_STICKY
            }

            else -> {
                runCatching { startInForeground(connected = false) }
                if (intent == null && consent(this) != null) {
                    VpnState.publish(this, VpnState(Status.Off))
                    stopForeground(STOP_FOREGROUND_REMOVE)
                    stopSelf(startId)
                    return START_NOT_STICKY
                }
                val sel = intent?.selection() ?: Subs.selection(this)
                val until = VpnState.load(this).resumeAt
                if (intent == null && sel != null && until > System.currentTimeMillis()) {
                    pauseUntil(sel, until)
                    return START_STICKY
                }
                alone = intent?.action != ACTION_CONNECT || intent.getBooleanExtra(EXTRA_ALONE, false)
                autoHoldUntil = 0L
                autoTried.clear()
                wifiPaused = null
                connect(sel, auto = Settings.load(this).autoSelect)
            }
        }
        return START_STICKY
    }

    internal fun connect(sel: Selection?, retry: Int = 0, auto: Boolean = false, keepFlows: Boolean = false) {
        if (destroyed) return
        dropPause()
        Native.syncLanguage()
        if (retry == 0) getSystemService(NotificationManager::class.java).cancel(PAUSE_ID)
        if (sel == null && auto) {
            Subs.firstSupported(this)?.let {
                return connect(it, retry, auto)
            }
        }
        if (sel == null) {
            fail(getString(R.string.vpn_no_server_selected))
            return
        }
        val gen = ++generation
        retrying = false
        failingLive = null
        serverFailing = false
        main.removeCallbacks(failingCheck)
        main.removeCallbacks(failingAgain)
        flaps.back()
        cancelFailingAlert()
        synchronized(lock) { off = false }
        val from = live?.takeIf { keepFlows && handle != 0L }
        if (from == null) {
            VpnState.publish(this, VpnState(Status.Connecting, sel.profile, error = if (retry > 0) VpnState.load(this).error else null))
            runCatching { startInForeground(connected = false) }
        }
        KeepService.on(this)
        if (Settings.load(this).debugLog) runCatching { Diag.start(this) }.onFailure { runCatching { Diag.stop() } }
        Diag.event(this, "vpn", "state" to if (from == null) "connecting" else "moving")
        stopWaitingNetwork()
        if (underlying() == null) {
            waitNetwork(sel, gen, auto)
            return
        }
        cancelPing()
        if (connecting.get() > 0) {
            runCatching {
                Native.pingCancel(Native.PING_CONNECT)
                Native.pingCancel(Native.PING_AUTO)
            }
        }
        connecting.incrementAndGet()
        connector.execute {
            try {
                if (gen == generation) {
                    if (runCatching { Settings.load(this).killSwitch }.getOrDefault(false)) runCatching { blockTraffic() }
                    runCatching { establish(if (auto) autoPick(sel, gen) else sel, gen, retry, from) }.onFailure { e ->
                        val why = e.message ?: e.toString()
                        main.post { if (gen == generation) runCatching { if (from != null && live === from && handle != 0L) stayOn(from, sel.profile, why) else fail(why) } }
                    }
                }
            } catch (_: Throwable) {
            } finally {
                connecting.decrementAndGet()
            }
        }
    }

    private fun establish(requested: Selection, gen: Int, retry: Int, from: Live?) {
        val t0 = SystemClock.elapsedRealtime()
        val file = subFile(requested.sub)
        val all = Subs.servers(this, requested.sub)
        val sel = if (all.byRemarks(requested.profile) != null) {
            requested
        } else {
            replacement(requested, all, gen)
                ?: error(getString(R.string.vpn_profile_not_found, Profile.label(requested.profile)))
        }
        val settings = Settings.load(this).on(sel)
        applied = sel to settings
        val profile = sel.profile
        val p = all.byRemarks(profile)!!
        if (!p.supported) {
            val why = p.reason?.substringBefore('`')?.trim()?.trimEnd(':')?.takeIf { it.isNotEmpty() }
            Diag.event(this, "vpn", "state" to "unsupported", "kind" to p.kind, "reason" to (why ?: ""))
            error(getString(R.string.vpn_not_supported, p.kind.ifEmpty { getString(R.string.vpn_this_profile) }) + (why?.let { ": $it" } ?: ""))
        }

        val entry = Tune.entry(this, settings, sel)
        if (settings.chainEntry() != null && settings.chainEntry() != sel && entry == null) error(getString(R.string.vpn_chain_entry_missing))
        if (entry != null && !entry.supported) error(getString(R.string.vpn_chain_entry_unsupported, entry.name))
        val names = (p.hosts + entry?.hosts.orEmpty()).distinct()
        var hosts = resolveHosts(names)
        if (from == null && handle != 0L && names.any { !hosts.has(it) }) {
            if (gen != generation) return
            stopCore()
            hosts = resolveHosts(names)
        }
        val mtu = settings.tunMtu(autoMtu())

        val tHosts = SystemClock.elapsedRealtime()
        val proxy = settings.proxyMode
        val key = if (proxy) "proxy:${settings.proxyPort}" else tunKey(settings, mtu)
        val reuse = synchronized(lock) { handle != 0L && (tun != null) != proxy && tunKey == key }
        val tEstablish: Long
        var probeTook = 0L
        var reached = 0
        if (reuse) {
            if (gen != generation) return
            val prev = live
            if (prev != null && (prev.sub != sel.sub || prev.profile != profile)) {
                Native.addHosts(hosts.toString())
                val tProbe = SystemClock.elapsedRealtime()
                reachable(file, sel, gen) { reached = it }?.let { why ->
                    if (gen == generation) {
                        pingFailed(sel, why)
                        main.post { if (gen == generation) runCatching { stayOn(prev, profile, why) } }
                    }
                    return
                }
                probeTook = SystemClock.elapsedRealtime() - tProbe
                if (gen != generation) return
            }
            CaRoots.ensure()
            val options = coreOptions(settings, sel, keepFlows = from != null)
            tEstablish = SystemClock.elapsedRealtime()
            synchronized(lock) {
                if (gen != generation || handle == 0L) return
                Native.reconfigure(this, handle, file, profile, hosts.toString(), Geo.dir(this).path, options)
            }
        } else {
            val pfd = if (proxy) {
                null
            } else {
                val builder = tunBuilder(settings, mtu)
                if (gen != generation) return
                builder.establish() ?: error(getString(R.string.vpn_no_permission))
            }
            val (prev, old) = synchronized(lock) {
                if (off) {
                    runCatching { pfd?.close() }
                    return
                }
                tunKey = key
                (tun to handle).also {
                    tun = pfd
                    handle = 0L
                }
            }
            if (prev !== pfd) prev?.let { runCatching { it.close() } }
            tEstablish = SystemClock.elapsedRealtime()
            var fd = -1
            val next = try {
                if (gen != generation) return
                fd = pfd?.dup()?.detachFd() ?: -1
                CaRoots.ensure()
                dev.yzewe.rynet.data.Plugins.init(this).forEach { Diag.event(this, "plugin", "error" to it) }
                Native.start(this, fd, file, profile, hosts.toString(), mtu, Geo.dir(this).path, coreOptions(settings, sel))
            } catch (e: Throwable) {
                if (fd >= 0) ParcelFileDescriptor.adoptFd(fd).close()
                throw e
            } finally {
                if (old != 0L) Native.stop(old)
            }
            if (!synchronized(lock) { (gen == generation).also { if (it) handle = next } }) {
                Native.stop(next)
                return
            }
            main.post { if (gen == generation) watchNetwork() }
        }
        val tStart = SystemClock.elapsedRealtime()
        val probed = reuse && live != null
        (if (probed) null else reachable(file, sel, gen) { reached = it })?.let { why ->
            if (gen == generation) {
                pingFailed(sel, why)
                if (!retryConnect(sel, why, gen, retry)) main.post { if (gen == generation) runCatching { fail(why) } }
            }
            return
        }
        if (gen != generation) return
        val sameWay = settings.pingMode == PingMode.Proxy
        val probeMs = when {
            probed && probeTook == 0L -> lastPing
            sameWay -> reached.coerceAtLeast(1)
            entry != null -> null
            else -> Pings.forSub(this, sel.sub).results[profile]?.takeIf { it > 0 }
        }
        lastPing = probeMs
        if (entry != null && sameWay && probeMs != null) {
            val p0 = Pings.forSub(this, sel.sub)
            Pings.publish(this, p0.copy(results = p0.results + (profile to probeMs), errors = p0.errors - profile))
        }
        val title = { x: dev.yzewe.rynet.data.Profile -> listOf(x.flag, x.name).filter { it.isNotBlank() }.joinToString(" ") }
        val since = from?.since?.takeIf { reuse } ?: System.currentTimeMillis()
        val connected = Live(sel.sub, profile, listOfNotNull(entry?.let(title), title(p)).joinToString(" → "), since, p.link)
        val now = SystemClock.elapsedRealtime()
        main.post {
            if (gen != generation) return@post
            runCatching {
                live = connected
                autoTried.clear()
                trimSoon()
                if (settings.debugLog) Diag.start(this) else Diag.stop()
                Diag.event(
                    this, "vpn", "state" to "on", "kind" to p.kind, "routing" to settings.routing.key, "ms" to now - t0,
                    "hosts_ms" to tHosts - t0, "tun_ms" to tEstablish - tHosts - probeTook, "core_ms" to tStart - tEstablish, "probe_ms" to now - tStart + probeTook,
                    "fakedns" to settings.fakeDns, "mtu" to mtu, "same_tun" to reuse, "chain" to (entry != null), "fragment" to settings.fragment
                )
                VpnState.publish(this, VpnState(Status.On, profile, since, ping = probeMs ?: 0))
                startInForeground(connected = true)
                if (probeMs == null) measure(connected)
                schedule(settings)
                watchWifi(settings)
                if (settings.lockOff) watchLock()
            }.onFailure { e -> runCatching { fail(e.message ?: e.toString()) } }
        }
    }

    private fun measure(l: Live) = once(livePinging, "rynet-live-ping") {
        val settings = Settings.load(this)
        val ms = (probe(l, settings, settings.pingMode) as? Number)?.toInt()?.takeIf { it >= 0 }?.coerceAtLeast(1)
        if (ms != null && live === l) {
            lastPing = ms
            publishPing(ms)
            if (settings.chainEntry().let { it != null && it != Selection(l.sub, l.profile) }) {
                val p = Pings.forSub(this, l.sub)
                Pings.publish(this, p.copy(results = p.results + (l.profile to ms), errors = p.errors - l.profile))
            }
        }
    }

    private fun pingFailed(sel: Selection, why: String) {
        val p = Pings.forSub(this, sel.sub)
        Pings.publish(this, p.copy(results = p.results + (sel.profile to Pings.classify(why).first), errors = p.errors + (sel.profile to why)))
    }

    internal fun publishConnecting(profile: String, gen: Int) {
        main.post { if (gen == generation) VpnState.publish(this, VpnState(Status.Connecting, profile)) }
    }

    internal fun replacement(gone: Selection, all: List<Profile>, gen: Int): Selection? {
        val pings = Pings.forSub(this, gone.sub).results
        val ok = all.filter { it.supported }
        val p = ok.filter { (pings[it.remarks] ?: -1) >= 0 }.minByOrNull { pings[it.remarks]!! } ?: ok.firstOrNull() ?: return null
        val next = Selection(gone.sub, p.remarks)
        Diag.event(this, "vpn", "state" to "replaced", "from" to gone.profile, "to" to p.remarks)
        if (Subs.selection(this) == gone) Subs.select(this, next)
        publishConnecting(p.remarks, gen)
        return next
    }

    private fun reachable(file: String, sel: Selection, gen: Int, reached: (Int) -> Unit): String? {
        val settings = Settings.load(this)
        val tune = Tune.json(this, settings, chain = true, exit = sel, servers = false).toString()
        var why: String? = null
        var net = underlying()
        for (timeout in listOf((settings.pingTimeout * 1000).coerceIn(3000, 6000), (settings.pingTimeout * 1000).coerceIn(6000, 10000))) {
            if (gen != generation) return null
            val r = runCatching {
                CaRoots.ensure()
                JSONObject(Native.ping(Native.PING_CONNECT, this, file, JSONArray(listOf(sel.profile)).toString(), PingMode.Proxy.code, 1, timeout, null, settings.pingUrl, tune)).opt(sel.profile)
            }.getOrElse { return it.message ?: it.toString() }
            if (r is Number && r.toInt() >= 0) {
                reached(r.toInt())
                return null
            }
            why = (r as? String)?.takeIf { it.isNotBlank() } ?: getString(R.string.vpn_timeout)
            val now = underlying()
            if (Pings.classify(why).first != Pings.TIMEOUT && now == net) break
            net = now
        }
        return why
    }

    private fun coreOptions(settings: Settings, sel: Selection, keepFlows: Boolean = false): String = settings.toJson()
        .also { o -> Tune.json(this, settings, chain = true, exit = sel).let { t -> t.keys().forEach { k -> o.put(k, t.get(k)) } } }
        .put("userRules", TunRoutes.guarded(settings.effectiveRules()))
        .also { o -> Subs.list(this).firstOrNull { it.id == sel.sub }?.info?.routing?.let { r -> runCatching { o.put("subRouting", JSONObject(r)) } } }
        .put("logDir", Diag.dir(this).path)
        .apply { if (settings.fakeDns) put("fakeDnsPath", java.io.File(filesDir, "fakedns").path) }
        .put("statsPath", CoreStats.file(this).path)
        .put("keepFlows", keepFlows)
        .put("systemDns", systemDns(null).also { coreDns = it.toString() })
        .put("dns", org.json.JSONArray(settings.dnsFor(sel)))
        .put("proxyHosts", org.json.JSONArray(listOfNotNull(runCatching { java.net.URL(settings.ipUrl.trim().ifEmpty { ExitIp.DEFAULT_URL }).host }.getOrNull()?.takeIf { it.isNotBlank() && !ExitIp.isIp(it) })))
        .toString()

    internal fun underlying(): Network? {
        val cm = getSystemService(ConnectivityManager::class.java)
        return runCatching {
            fun usable(n: Network) = cm.getNetworkCapabilities(n)?.let {
                it.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) && !it.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
            } == true
            @Suppress("DEPRECATION")
            cm.activeNetwork?.takeIf(::usable)
                ?: Companion.underlying?.takeIf(::usable)
                ?: cm.allNetworks.filter(::usable).maxByOrNull { cm.getNetworkCapabilities(it).score() }
        }.getOrNull()
    }

    internal fun systemDns(network: Network?): JSONArray {
        val cm = getSystemService(ConnectivityManager::class.java)
        val net = network ?: underlying()
        val servers = net?.let { runCatching { cm.getLinkProperties(it)?.dnsServers }.getOrNull() }.orEmpty()
        return JSONArray(servers.mapNotNull { it.hostAddress?.takeUnless { a -> '%' in a } })
    }

    internal fun resolveHosts(names: List<String>, budgetMs: Long = 15_000): JSONObject {
        val cache = Store.json(this, HOSTS) ?: JSONObject()
        val out = JSONObject()
        CaRoots.ensure()
        val settings = Settings.load(this)
        val net = underlying()
        val t0 = System.nanoTime()
        fun left(fromNs: Long, ms: Long) = (fromNs + ms * 1_000_000 - System.nanoTime()).coerceAtLeast(0)
        fun <T> java.util.concurrent.Future<T>.within(ns: Long): T? = runCatching { get(ns, java.util.concurrent.TimeUnit.NANOSECONDS) }.getOrNull()
        val budget = if (names.all { cache.has(it) }) minOf(budgetMs, KNOWN_HOSTS_MS) else budgetMs
        val r = synchronized(lock) { if (handle != 0L) Native.resolver(handle) else 0L }
        val threads = names.size.coerceIn(1, 8)
        val corePool = if (r != 0L) java.util.concurrent.Executors.newFixedThreadPool(threads) else null
        val directPool = java.util.concurrent.Executors.newFixedThreadPool(threads * 2 + 1)
        val found = try {
            val viaCore = corePool?.let { p -> names.map { h -> p.submit<String?> { runCatching { Native.resolve(r, h) }.getOrNull() } } }
            val mode = settings.serverDns.takeUnless { it == dev.yzewe.rynet.data.ServerDns.Custom && settings.serverDnsCustom.isBlank() } ?: dev.yzewe.rynet.data.ServerDns.Auto
            val direct by lazy {
                val from = System.nanoTime()
                val doh = if (mode != dev.yzewe.rynet.data.ServerDns.System) {
                    directPool.submit<JSONObject?> { runCatching { JSONObject(Native.bootstrapHosts(this, JSONArray(names).toString(), settings.serverDnsArg())) }.getOrNull() }
                } else {
                    null
                }
                val sys = if (mode == dev.yzewe.rynet.data.ServerDns.System || mode == dev.yzewe.rynet.data.ServerDns.Auto) {
                    names.map { h ->
                        directPool.submit<List<String>> {
                            runCatching { net?.getAllByName(h) ?: InetAddress.getAllByName(h) }.getOrElse { emptyArray() }
                                .sortedBy { if (it is Inet4Address) 0 else 1 }.mapNotNull { it.hostAddress }
                        }
                    }
                } else {
                    null
                }
                Triple(from, doh, sys)
            }
            names.mapIndexed { i, h ->
                val core = viaCore?.get(i)
                core?.within(left(t0, minOf(CORE_DNS_FIRST_MS, budget)))?.let { return@mapIndexed listOf(it) }
                val (from, doh, sys) = direct
                fun dohIps(ns: Long) = doh?.within(ns)?.optJSONArray(h).strings()
                var ips = dohIps(if (sys != null) minOf(left(from, DOH_FIRST_MS), left(t0, budget)) else left(t0, budget))
                if (ips.isEmpty() && sys != null) ips = sys[i].within(left(t0, budget)).orEmpty()
                if (ips.isEmpty() && sys != null) ips = dohIps(left(t0, budget))
                if (ips.isEmpty()) core?.within(left(t0, budget))?.let { ips = listOf(it) }
                ips
            }
        } finally {
            directPool.shutdownNow()
            if (corePool != null) {
                corePool.shutdownNow()
                Thread({
                    corePool.awaitTermination(15, java.util.concurrent.TimeUnit.SECONDS)
                    Native.freeResolver(r)
                }, "rynet-resolver-free").start()
            }
        }
        for ((h, ips) in names.zip(found)) {
            val got = ips
            val keep = got.filterNot { it.startsWith("198.18.") || it.startsWith("198.19.") }
            when {
                keep.isNotEmpty() -> {
                    out.put(h, JSONArray(keep))
                    cache.put(h, JSONArray(keep))
                }

                cache.has(h) -> out.put(h, cache.getJSONArray(h))
            }
        }
        Store.write(this, HOSTS, cache.toString())
        return out
    }

    @Volatile internal var speeding = false

    @Volatile internal var speedCancel = false

    private fun tunBuilder(settings: Settings, mtu: Int): Builder {
        VpnService.prepare(this)
        val builder = Builder()
            .setSession(getString(R.string.app_name))
            .setMtu(mtu)
            .addAddress("172.19.0.1", 30)
            .addDnsServer("172.19.0.2")
            .setBlocking(false)
            .setConfigureIntent(openHome())
        val only = settings.vpnOnlyApps()
        val direct = if (only.isEmpty()) settings.directApps() else emptySet()
        appSplit = only.isNotEmpty() || direct.isNotEmpty()
        routedApps = settings.ruledApps()
        owners.clear()
        if (only.isNotEmpty()) {
            if (only.count { runCatching { builder.addAllowedApplication(it) }.isSuccess } > 0) {
                builder.addAllowedApplication(packageName)
            }
        } else {
            for (pkg in direct) runCatching { builder.addDisallowedApplication(pkg) }
        }
        if (Build.VERSION.SDK_INT >= 29) {
            builder.setMetered(false)
        }
        val routes = TunRoutes.of(settings)
        if (Build.VERSION.SDK_INT >= 33) {
            builder.addRoute("0.0.0.0", 0)
            for ((a, len) in routes.excluded) builder.excludeRoute(IpPrefix(InetAddress.getByName(a), len))
        } else {
            for ((a, len) in routesExcept(routes.excluded)) builder.addRoute(a, len)
        }
        if (routes.ipv6.isNotEmpty()) {
            builder.addAddress("fdfe:dcba:9876::1", 126)
            builder.addRoute("::", 0)
        }

        return builder
    }

    @Volatile internal var tun: ParcelFileDescriptor? = null
    internal var off = false

    @Volatile private var tunKey: String? = null

    override fun protect(socket: Int): Boolean = if (tun == null && tunKey?.startsWith("proxy:") == true) true else super.protect(socket)

    private fun tunKey(settings: Settings, mtu: Int) = "$mtu|" + settings.directApps().sorted().joinToString(",") + "|" + settings.vpnOnlyApps().joinToString(",") + "|" + TunRoutes.of(settings)

    private fun working() = tunnelUp() || connecting.get() > 0 || netWait != null || wifiPaused != null || timedPause != null || retrying

    internal fun idle() = !working() && geo.get() == 0

    private fun blockTraffic(): Boolean {
        synchronized(lock) {
            if (tun != null) return true
            if (off) return false
        }
        val settings = Settings.load(this).on(Subs.active(this))
        if (settings.proxyMode) return false
        val pfd = runCatching { tunBuilder(settings, settings.tunMtu(autoMtu())).establish() }.getOrNull() ?: return false
        val kept = synchronized(lock) {
            if (tun == null && !off) {
                tun = pfd
                true
            } else {
                false
            }
        }
        if (!kept) runCatching { pfd.close() }
        Diag.event(this, "vpn", "state" to "blocked")
        return true
    }

    internal fun closeTun() {
        val t = synchronized(lock) {
            off = true
            tunKey = null
            tun.also { tun = null }
        }
        t?.let { runCatching { it.close() } }
    }

    private var wake: PowerManager.WakeLock? = null

    @Volatile private var awakeWanted = false

    @Volatile private var keepAliveLive = false

    private fun keepAliveNow(): Boolean = keepAliveLive || (coreStats()?.keepAlive ?: 0L) > 0

    @Synchronized
    private fun keepAwake(on: Boolean) {
        val w = wake
        if (on) {
            val lock = w ?: getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "ryNet:background").apply {
                setReferenceCounted(false)
            }.also { wake = it }
            val was = lock.isHeld
            lock.acquire(AWAKE_MS)
            if (!was) {
                Diag.event(this, "awake", "on" to true)
                main.removeCallbacks(awakeRenew)
                main.postDelayed(awakeRenew, AWAKE_RENEW_MS)
            }
        } else if (w != null) {
            main.removeCallbacks(awakeRenew)
            main.removeCallbacks(awakeRelease)
            if (w.isHeld) {
                runCatching { w.release() }
                Diag.event(this, "awake", "on" to false)
            }
            wake = null
        }
    }

    private val awakeRelease = Runnable { if (!(awakeWanted && live != null && keepAliveNow())) keepAwake(false) }

    private val awakeRenew = object : Runnable {
        override fun run() {
            if (awakeWanted && live != null && keepAliveNow()) {
                keepAwake(true)
                main.removeCallbacks(this)
                main.postDelayed(this, AWAKE_RENEW_MS)
            } else {
                keepAwake(false)
            }
        }
    }

    private fun updateAwake() {
        if (awakeWanted && live != null && keepAliveNow()) {
            main.removeCallbacks(awakeRelease)
            keepAwake(true)
        } else if (wake != null) {
            main.removeCallbacks(awakeRelease)
            main.postDelayed(awakeRelease, AWAKE_LINGER_MS)
        }
    }

    @Suppress("unused")
    fun onKeepAlive(on: Boolean) {
        keepAliveLive = on
        if (on && awakeWanted && live != null) keepAwake(true)
        main.post { updateAwake() }
    }

    internal fun stopCore() {
        live = null
        keepAliveLive = false
        keepAwake(false)
        healthGen++
        prevStats = null
        ticking = false
        main.removeCallbacks(tick)
        main.removeCallbacks(health)
        main.removeCallbacks(refresh)
        main.removeCallbacks(report)
        reportWorked()
        reportMark = 0L
        netCallback?.let { cb -> runCatching { getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(cb) } }
        netCallback = null
        val h = synchronized(lock) { handle.also { handle = 0 } }
        if (h != 0L) Native.stop(h)
    }

    @Volatile private var netWait: ConnectivityManager.NetworkCallback? = null

    @Volatile private var retrying = false

    @Volatile internal var alone = false

    private fun waitNetwork(sel: Selection, gen: Int, auto: Boolean) {
        Diag.event(this, "vpn", "state" to "waiting_network")
        VpnState.publish(this, VpnState(Status.Connecting, sel.profile, waiting = true))
        if (Settings.load(this).killSwitch) connector.execute { if (gen == generation) runCatching { blockTraffic() } }
        onNewNetwork(emptySet()) {
            alone = true
            if (gen == generation) connect(sel, auto = auto)
        }
    }

    private fun onNewNetwork(known: Set<Network>, then: () -> Unit) {
        val cm = getSystemService(ConnectivityManager::class.java)
        val cb = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                if (network in known) return
                main.post {
                    if (netWait !== this) return@post
                    stopWaitingNetwork()
                    then()
                }
            }
        }
        netWait = cb
        runCatching { cm.registerNetworkCallback(android.net.NetworkRequest.Builder().addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET).build(), cb) }
            .onFailure { e -> netWait = null; fail(e.message ?: e.toString()) }
    }

    private fun stopWaitingNetwork() {
        val cb = netWait ?: return
        netWait = null
        runCatching { getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(cb) }
    }

    internal fun disconnect(reason: String) {
        KeepService.off(this)
        retrying = false
        stopWaitingNetwork()
        unwatchWifi()
        unwatchLock()
        dropPause()
        generation++
        val was = VpnState.load(this).status
        stopCore()
        closeTun()
        Diag.event(this, "vpn", "state" to "off", "reason" to reason, "was" to was.name)
        Diag.stop()
        VpnState.publish(this, VpnState(Status.Off))
        getSystemService(NotificationManager::class.java).cancel(PAUSE_ID)
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf(lastStartId)
    }

    private fun retryConnect(sel: Selection, why: String, gen: Int, retry: Int): Boolean {
        if (underlying() == null) {
            main.post { if (gen == generation) connect(sel, retry, retry == 0 && Settings.load(this).autoSelect) }
            return true
        }
        val settings = Settings.load(this)
        if (settings.autoSelect && retry < CONNECT_RETRIES) {
            val next = AutoSelect.load(this)?.candidates?.filter { it.ok && it.pool && it.selection != sel && it.selection !in autoTried }?.minByOrNull { it.score }?.selection
            if (next != null) {
                autoTried += sel
                Diag.event(this, "auto", "state" to "next", "from" to sel.profile, "to" to next.profile, "error" to why)
                main.post {
                    if (gen != generation) return@post
                    Subs.select(this, next)
                    connect(next, retry + 1)
                }
                return true
            }
        }
        val quick = settings.healthCheck && retry < CONNECT_RETRIES
        if (quick && settings.autoSwitch && switchAway(Live(sel.sub, sel.profile, "", 0), why, gen, verified = true, retry = retry + 1)) return true
        if (renew(sel, gen)) {
            main.post { if (gen == generation) connect(sel, retry + 1) }
            return true
        }
        if (!quick && !alone || !retryable(why)) return false
        Diag.event(this, "vpn", "state" to "retry", "attempt" to retry + 1, "error" to why)
        main.post {
            if (gen != generation) return@post
            retrying = true
            stopCore()
            if (!quick && !settings.killSwitch) closeTun()
            VpnState.publish(this, VpnState(Status.Connecting, sel.profile, error = if (quick) getString(R.string.vpn_retry_of, why, retry + 1, CONNECT_RETRIES) else why))
            val again = { if (gen == generation) connect(sel, retry + 1, !quick && settings.autoSelect) }
            @Suppress("DEPRECATION")
            onNewNetwork(getSystemService(ConnectivityManager::class.java).allNetworks.toSet(), again)
            main.postDelayed(again, if (quick) CONNECT_RETRY_MS * (retry + 1) else retryDelay(retry))
        }
        return true
    }

    private fun stayOn(prev: Live, tried: String, why: String) {
        Diag.event(this, "vpn", "state" to "kept", "tried" to tried, "error" to why)
        schedule(Settings.load(this))
        Subs.select(this, Selection(prev.sub, prev.profile))
        VpnState.publish(this, VpnState(Status.On, prev.profile, prev.since, error = getString(R.string.vpn_switch_failed, Profile.label(tried), why)))
        runCatching { startInForeground(connected = true) }
        val gen = generation
        main.postDelayed({ if (gen == generation && live === prev) VpnState.publish(this, VpnState(Status.On, prev.profile, prev.since)) }, 8000)
    }

    private fun fail(msg: String) {
        retrying = false
        stopWaitingNetwork()
        generation++
        val blocked = Settings.load(this).killSwitch && blockTraffic()
        stopCore()
        Diag.event(this, "vpn", "state" to "error", "error" to msg)
        Diag.stop()
        if (blocked) {
            VpnState.publish(this, VpnState(Status.Error, Subs.selection(this)?.profile, error = msg, blocked = true))
            runCatching { startInForeground(connected = false, blocked = true) }
            return
        }
        closeTun()
        VpnState.publish(this, VpnState(Status.Error, Subs.selection(this)?.profile, error = msg))
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf(lastStartId)
    }

    override fun onRevoke() {
        main.post { disconnect("revoked") }
    }

    override fun onCreate() {
        super.onCreate()
        Diag.catchCrashes(this) { runCatching { Native.flushLog() } }
    }

    override fun onDestroy() {
        KeepService.off(this)
        stopWaitingNetwork()
        destroyed = true
        generation++
        main.removeCallbacksAndMessages(null)
        unwatchWifi()
        unwatchLock()
        dropPause()
        stopCore()
        closeTun()
        runCatching { if (VpnState.load(this).run { status.active || paused }) VpnState.publish(this, VpnState(Status.Off)) }
        Diag.stop()
        if (screenRegistered) runCatching { unregisterReceiver(screen) }
        super.onDestroy()
    }

    private val owners = java.util.concurrent.ConcurrentHashMap<Int, String>()

    @Volatile private var appSplit = false

    @Volatile private var routedApps = emptySet<String>()

    @Suppress("unused")
    fun onCoreExit(tid: Int, reason: String) {
        main.post {
            val ours = synchronized(lock) { handle.let { h -> h != 0L && Native.coreTid(h) == tid } }
            if (ours) {
                Diag.event(this, "vpn", "state" to "core-exit", "error" to reason)
                runCatching { fail(getString(R.string.vpn_core_stopped, reason)) }
            }
        }
    }

    private fun hasCode(pkg: String): Boolean =
        runCatching { packageManager.getApplicationInfo(pkg, 0).flags and android.content.pm.ApplicationInfo.FLAG_HAS_CODE != 0 }.getOrDefault(false)

    fun ownerPackage(tcp: Boolean, src: String, sport: Int, dst: String, dport: Int): String? {
        if (Build.VERSION.SDK_INT < 29) return null
        return runCatching {
            val uid = getSystemService(ConnectivityManager::class.java).getConnectionOwnerUid(
                if (tcp) android.system.OsConstants.IPPROTO_TCP else android.system.OsConstants.IPPROTO_UDP,
                java.net.InetSocketAddress(InetAddress.getByName(src), sport),
                java.net.InetSocketAddress(InetAddress.getByName(dst), dport)
            )
            if (uid < 0) return if (appSplit) OUTSIDE_APP else null
            owners.getOrPut(uid) {
                val all = runCatching { packageManager.getPackagesForUid(uid) }.getOrNull() ?: packageManager.getPackagesForUid(uid % PER_USER) ?: return null
                all.firstOrNull { it in routedApps } ?: all.firstOrNull(::hasCode) ?: all.firstOrNull() ?: return null
            }
        }.getOrNull()
    }

    internal fun schedule(settings: Settings) {
        awakeWanted = settings.background
        updateAwake()
        healthGen++
        main.removeCallbacks(tick)
        main.removeCallbacks(health)
        main.removeCallbacks(refresh)
        if (settings.autoUpdate) main.postDelayed(refresh, 60_000L)
        main.removeCallbacks(report)
        reportWorked()
        reportMark = if (settings.sendLogs && settings.debugLog) SystemClock.elapsedRealtime() else 0L
        if (reportMark != 0L) main.postDelayed(report, REPORT_TICK_MS)
        ticking = settings.notifyDetails || settings.requestsLiveUpdate(Build.VERSION.SDK_INT) && settings.liveChip in setOf(dev.yzewe.rynet.data.LiveChip.Ping, dev.yzewe.rynet.data.LiveChip.Traffic, dev.yzewe.rynet.data.LiveChip.Connections)
        if (!screenRegistered) {
            val f = android.content.IntentFilter().apply {
                addAction(Intent.ACTION_SCREEN_ON)
                addAction(Intent.ACTION_SCREEN_OFF)
                addAction(Intent.ACTION_USER_PRESENT)
            }
            screenRegistered = runCatching {
                androidx.core.content.ContextCompat.registerReceiver(this, screen, f, androidx.core.content.ContextCompat.RECEIVER_NOT_EXPORTED)
            }.isSuccess
        }
        Native.setQuiet(!getSystemService(PowerManager::class.java).isInteractive)
        if (ticking) main.postDelayed(tick, 2000)
        if (settings.healthCheck) main.postDelayed(health, settings.healthSec.coerceAtLeast(Settings.HEALTH_MIN_SEC) * 1000L)
        main.removeCallbacks(autoTick)
        if (settings.autoSelect) {
            if (!autoWasOn) main.postDelayed(autoTick, 1500) else autoDelay(settings, AutoSelect.load(this)?.mode)?.let { main.postDelayed(autoTick, it) }
        }
        autoWasOn = settings.autoSelect
    }

    internal val refreshing = java.util.concurrent.atomic.AtomicBoolean(false)

    @Volatile private var reportMark = 0L
    private var reportRetryAt = 0L
    private val reporting = java.util.concurrent.atomic.AtomicBoolean(false)

    private fun reportWorked(): Boolean {
        if (reportMark == 0L) return false
        val now = SystemClock.elapsedRealtime()
        val ms = now - reportMark
        reportMark = now
        return runCatching { Reports.worked(this, ms) }.getOrDefault(false)
    }

    private val report = object : Runnable {
        override fun run() {
            main.postDelayed(this, REPORT_TICK_MS)
            if (live == null || !reportWorked() || SystemClock.elapsedRealtime() < reportRetryAt) return
            once(reporting, "rynet-report") {
                runCatching { Native.flushLog() }
                val ok = runCatching { Reports.send(this@RynetService, appVersion()?.let { "android $it (${appBuild()})" } ?: "android") }.getOrDefault(false)
                Diag.event(this@RynetService, "report", "sent" to ok)
                if (!ok) reportRetryAt = SystemClock.elapsedRealtime() + REPORT_RETRY_MS
            }
        }
    }

    @Volatile internal var healthGen = 0

    @Volatile internal var healthMark: CoreStats.Snapshot? = null

    private val subRetry = java.util.concurrent.ConcurrentHashMap<String, Pair<Int, Long>>()

    internal val renewed = java.util.concurrent.ConcurrentHashMap<String, Long>()

    private val refresh = object : Runnable {
        override fun run() {
            main.postDelayed(this, 30 * 60_000L)
            if (live != null) once(refreshing, "rynet-subs") { refreshSubs() }
        }
    }

    private fun refreshSubs() {
        if (!Settings.load(this).autoUpdate) return
        if (getSystemService(android.os.PowerManager::class.java).isDeviceIdleMode) return
        val now = System.currentTimeMillis()
        for (sub in Subs.list(this)) {
            if (Local.isLocal(sub)) continue
            val every = (sub.info.updateIntervalHours ?: 24).coerceAtLeast(1) * 3_600_000L
            if (now - sub.info.updatedAt <= every) continue
            subRetry[sub.id]?.let { (_, next) -> if (now < next) continue }
            refreshSub(sub, now)
        }
    }

    internal fun refreshSub(sub: Sub, now: Long, direct: Boolean = false) {
        val host = runCatching { java.net.URL(sub.info.url.trim()).host }.getOrNull().orEmpty()
        runCatching { Subs.fetch(this, sub.info.url, sub.id, direct) }
            .onSuccess {
                subRetry.remove(sub.id)
                Diag.event(this, "sub", "state" to "refreshed", "sub" to sub.id, "host" to host)
            }
            .onFailure {
                val n = (subRetry[sub.id]?.first ?: 0) + 1
                subRetry[sub.id] = n to now + (30 * 60_000L shl (n - 1).coerceAtMost(4)).coerceAtMost(6 * 3_600_000L)
                val why = generateSequence(it) { e -> e.cause }.take(3)
                    .joinToString(" ← ") { e -> "${e.javaClass.simpleName}: ${e.message.orEmpty()}" }
                    .replace(URL_IN_TEXT, "$1").take(300)
                Diag.event(this, "sub", "state" to "refresh_failed", "sub" to sub.id, "host" to host, "error" to why)
            }
        trimSoon()
    }

    @Suppress("unused")
    fun onServerBack() {
        serverFailing = false
        flaps.back()
        val l = live ?: return
        main.post { if (live === l && !serverFailing) runCatching { clearFailing() } }
    }

    @Suppress("unused")
    fun onServerFailing() {
        serverFailing = true
        val l = live ?: return
        if (underlying() == null) return
        val gen = generation
        Diag.event(this, "vpn", "state" to "failing", "profile" to l.profile)
        reactFailing(l, gen)
    }

    private fun reactFailing(l: Live, gen: Int) {
        val settings = Settings.load(this)
        val now = SystemClock.elapsedRealtime()
        val sel = Selection(l.sub, l.profile)
        val again = flaps.repeated(sel, now)
        val early = !again && now - lastAutoSwitch < AUTO_SWITCH_GAP_MS
        val showOnly = { main.post { if (gen == generation) runCatching { showFailing(l) } } }
        if (settings.autoSelect) {
            if (early) {
                showOnly()
                reactLater(now)
                return
            }
            lastAutoSwitch = now
            once(switching, "rynet-autocheck") {
                if (gen != generation || follow(l, gen)) return@once
                if (!again && answers(l, settings)) {
                    flaps.answered(sel, SystemClock.elapsedRealtime())
                    Diag.event(this, "vpn", "state" to "auto-switch", "result" to "server answers")
                    return@once
                }
                showOnly()
                autoCheck(AutoWhy.Failing)
            }
            return
        }
        if (!settings.healthCheck) {
            showOnly()
            once(switching, "rynet-renew") { if (!follow(l, gen) && renew(sel, gen)) follow(l, gen) }
            return
        }
        if (settings.healthIdle || early) {
            showOnly()
            if (settings.autoSwitch && !settings.healthIdle) reactLater(now)
            return
        }
        if (!settings.autoSwitch) {
            lastAutoSwitch = now
            main.post {
                if (gen == generation) {
                    main.removeCallbacks(health)
                    health.run()
                }
            }
            return
        }
        once(switching, "rynet-autoswitch") {
            if (follow(l, gen) || switchAway(l, getString(R.string.vpn_connections_failing), gen, verified = again) || switchMissed == "server answers") return@once
            showOnly()
            if (renew(sel, gen)) follow(l, gen)
        }
    }

    private fun reactLater(now: Long) {
        main.removeCallbacks(failingAgain)
        main.postDelayed(failingAgain, lastAutoSwitch + AUTO_SWITCH_GAP_MS - now)
    }

    private val failingAgain = Runnable {
        val l = live
        if (l != null && serverFailing && underlying() != null) reactFailing(l, generation)
    }

    internal val flaps = Flaps()

    internal fun once(flag: java.util.concurrent.atomic.AtomicBoolean, name: String, work: () -> Unit): Boolean {
        if (!flag.compareAndSet(false, true)) return false
        Thread({
            try {
                work()
            } finally {
                flag.set(false)
            }
        }, name).start()
        return true
    }

    @Volatile internal var switchMissed: String? = null

    private val switching = java.util.concurrent.atomic.AtomicBoolean(false)

    @Volatile internal var lastAutoSwitch = 0L

    @Volatile internal var failingLive: Live? = null
    @Volatile internal var serverFailing = false
    internal var failingCore: Long? = null
    internal var failingAlerted = false

    internal val failingCheck = object : Runnable {
        override fun run() {
            val l = failingLive ?: return
            if (live !== l) {
                failingLive = null
                cancelFailingAlert()
                return
            }
            if (coreStats()?.generation != failingCore) {
                clearFailing()
                return
            }
            failingAlerted = true
            if (Settings.load(this@RynetService).run { healthIdle || healthNotify }) runCatching { notifyStillFailing(l) }
        }
    }

    internal enum class AutoWhy { Periodic, Network, Failing, Dead, Asked }

    @Volatile internal var autoHoldUntil = 0L

    @Volatile internal var autoFullAt = 0L

    @Volatile internal var autoDeepAt = 0L
    internal var autoWasOn = false
    internal val autoRunning = java.util.concurrent.atomic.AtomicBoolean(false)

    @Volatile internal var autoAgain: AutoWhy? = null
    private val autoTried: MutableSet<Selection> = java.util.Collections.synchronizedSet(mutableSetOf())
    internal val autoTick = Runnable { autoCheck(AutoWhy.Periodic) }
    internal val autoNet = Runnable { autoCheck(AutoWhy.Network) }

    @Volatile internal var autoDeferred = false
    private val autoScreen = Runnable {
        if (autoDeferred && getSystemService(PowerManager::class.java).isInteractive) {
            autoDeferred = false
            autoCheck(AutoWhy.Periodic)
        }
    }

    internal data class Details(val title: String, val text: String, val big: String?)

    internal var iconRes = 0

    companion object {
        private const val OUTSIDE_APP = "\u0001outside"
        private const val PER_USER = 100_000
        private val CONNECTOR = java.util.concurrent.Executors.newSingleThreadExecutor { r -> Thread(r, "rynet-connect") }
        private val URL_IN_TEXT = Regex("(?i)\\b[a-z][a-z0-9+.-]*://(?:[^\\s/?#@]*@)?([^\\s/?#:]+)\\S*")

        internal const val PING_STUCK_MS = 120_000L
        const val ACTION_CONNECT = "dev.yzewe.rynet.CONNECT"
        const val ACTION_DISCONNECT = "dev.yzewe.rynet.DISCONNECT"
        const val ACTION_PAUSE = "dev.yzewe.rynet.PAUSE"
        const val ACTION_RESUME = "dev.yzewe.rynet.RESUME"
        const val ACTION_LOCK_OFF = "dev.yzewe.rynet.LOCK_OFF"
        internal const val EXTRA_REASON = "reason"
        private const val EXTRA_MINUTES = "minutes"
        private const val EXTRA_LISTS = "lists"
        private const val CORE_DNS_FIRST_MS = 1500L
        private const val DOH_FIRST_MS = 1500L
        private const val KNOWN_HOSTS_MS = 4000L
        internal const val PING_HOSTS_MS = 3000L
        private const val AUTO_SWITCH_GAP_MS = 120_000L
        internal const val FAILING_ALERT_MS = 3 * 60_000L
        internal const val FAILING_ALERT_ID = 6
        private const val CONNECT_RETRIES = 3
        private const val CONNECT_RETRY_MS = 5_000L
        private const val REPORT_TICK_MS = 10 * 60_000L
        private const val TRIM_MS = 10_000L
        private const val AWAKE_MS = 10 * 60_000L
        private const val AWAKE_RENEW_MS = 4 * 60_000L
        private const val AWAKE_LINGER_MS = 5_000L
        private const val REPORT_RETRY_MS = 30 * 60_000L
        private const val RETRY_LATER_MS = 5 * 60_000L
        private val RETRYABLE = listOf(
            "Таймаут", "Timeout", "Соединение сброшено", "Соединение прервано", "Сервер недоступен из этой сети", "Нет сети",
            "Разрыв TLS", "Не удалось найти адрес сервера", "Сервер оборвал поток",
            "Connection reset", "Connection aborted", "The server is unreachable from this network", "No network",
            "TLS dropped", "Could not find the server address", "The server dropped the stream"
        )

        internal fun retryable(why: String) = RETRYABLE.any { why.startsWith(it) }

        internal fun retryDelay(retry: Int) = (CONNECT_RETRY_MS shl retry.coerceIn(0, 6)).coerceAtMost(RETRY_LATER_MS)
        internal const val AUTO_SWITCH_CANDIDATES = 6
        const val ACTION_UNBLOCK = "dev.yzewe.rynet.UNBLOCK"

        @Volatile var underlying: Network? = null
        const val ACTION_SETTINGS = "dev.yzewe.rynet.SETTINGS"
        const val ACTION_APPLY = "dev.yzewe.rynet.APPLY"
        const val ACTION_PING = "dev.yzewe.rynet.PING"
        const val ACTION_PING_ALL = "dev.yzewe.rynet.PING_ALL"
        const val ACTION_SERVICES = "dev.yzewe.rynet.SERVICES"
        const val ACTION_TRAFFIC = "dev.yzewe.rynet.TRAFFIC"
        const val ACTION_PING_CANCEL = "dev.yzewe.rynet.PING_CANCEL"
        const val ACTION_SPEEDTEST = "dev.yzewe.rynet.SPEEDTEST"
        const val ACTION_SPEEDTEST_CANCEL = "dev.yzewe.rynet.SPEEDTEST_CANCEL"
        const val ACTION_FLUSH_LOG = "dev.yzewe.rynet.FLUSH_LOG"
        const val ACTION_ICON = "dev.yzewe.rynet.ICON"
        internal const val BRAND_ACCENT = 0xFF106B57.toInt()
        const val ACTION_PROBE = "dev.yzewe.rynet.PROBE"
        const val ACTION_LIVE_PING = "dev.yzewe.rynet.LIVE_PING"
        const val ACTION_HPROF = "dev.yzewe.rynet.HPROF"
        const val ACTION_AUTO_CHECK = "dev.yzewe.rynet.AUTO_CHECK"
        const val ACTION_AUTO_UNDO = "dev.yzewe.rynet.AUTO_UNDO"
        internal const val AUTO = "auto"
        internal const val AUTO_ID = 4
        private const val AUTO_HOLD_MS = 3_600_000L
        internal const val AUTO_WHITELIST_MS = 5 * 60_000L
        private const val AUTO_SCREEN_MS = 5_000L
        private const val AUTO_SCREEN_LIT_MS = 30_000L
        internal const val AUTO_DEEP_MS = 60 * 60_000L
        internal const val AUTO_NET_MS = 4_000L
        const val EXTRA_PATH = "path"
        const val EXTRA_PROFILE = "profile"
        private const val EXTRA_ALONE = "alone"
        private const val EXTRA_REPLY = "reply"
        private const val EXTRA_SERVICES = "services"
        private const val EXTRA_NAMES = "names"
        private const val EXTRA_SUBS = "subs"
        const val EXTRA_SUB = "sub"
        internal const val CHANNEL = "vpn"
        internal const val ALERTS = "alerts"
        internal const val NOTIFICATION_ID = 1
        internal const val ALERT_ID = 2
        internal const val PAUSE_ID = 3
        internal const val WIFI_SETTLE_MS = 5_000L
        internal const val LOCK_OFF_MS = 30 * 60_000L
        internal const val PAUSED = "paused"
        private const val HOSTS = "hosts.json"

        const val MTU = 65535

        const val HUAWEI_MTU = 1500

        fun autoMtu(manufacturer: String? = Build.MANUFACTURER, brand: String? = Build.BRAND): Int = if (listOf(manufacturer, brand).any { it.orEmpty().trim().lowercase() in setOf("huawei", "honor") }) HUAWEI_MTU else MTU

        internal fun failoverRounds(remarks: List<String>, pings: Map<String, Int>, lastResort: Set<String>, n: Int): List<List<String>> {
            val byPing = remarks.sortedBy { r -> pings[r]?.takeIf { it >= 0 } ?: Int.MAX_VALUE }
            val (spare, usual) = byPing.partition { it in lastResort }
            return listOf(usual.take(n), spare.take(n)).filter { it.isNotEmpty() }
        }

        internal fun routesExcept(skip: List<Pair<String, Int>>): List<Pair<String, Int>> {
            fun ip(a: String) = a.split('.').fold(0L) { n, b -> n shl 8 or b.toLong() }
            val ranges = skip.map { (a, len) -> ip(a) to (ip(a) + (1L shl (32 - len))) }
            val out = mutableListOf<Pair<String, Int>>()
            fun cover(base: Long, len: Int) {
                val end = base + (1L shl (32 - len))
                when {
                    ranges.any { (s, e) -> s <= base && end <= e } -> {}

                    ranges.none { (s, e) -> s < end && base < e } ->
                        out += (0..3).joinToString(".") { (base shr (24 - 8 * it) and 255).toString() } to len

                    else -> {
                        cover(base, len + 1)
                        cover(base + (1L shl (31 - len)), len + 1)
                    }
                }
            }
            cover(0, 0)
            return out
        }

        internal fun intent(ctx: Context, action: String, sel: Selection? = null): Intent = Intent(ctx, RynetService::class.java).setAction(action)
            .apply { sel?.let { putExtra(EXTRA_SUB, it.sub).putExtra(EXTRA_PROFILE, it.profile) } }

        private fun Intent.selection(): Selection? = getStringExtra(EXTRA_SUB)?.let { sub -> getStringExtra(EXTRA_PROFILE)?.let { Selection(sub, it) } }

        private fun send(ctx: Context, action: String, sel: Selection? = null, extras: Intent.() -> Unit = {}) {
            ctx.startService(intent(ctx, action, sel).apply(extras))
        }

        fun connect(ctx: Context, sel: Selection, alone: Boolean = false) {
            androidx.core.content.ContextCompat.startForegroundService(ctx, intent(ctx, ACTION_CONNECT, sel).putExtra(EXTRA_ALONE, alone))
        }

        fun pause(ctx: Context, minutes: Int) = send(ctx, ACTION_PAUSE) { putExtra(EXTRA_MINUTES, minutes) }

        fun ping(ctx: Context, sub: String, profile: String? = null, names: List<String>? = null) {
            if (names != null && names.isEmpty()) return
            send(ctx, ACTION_PING) {
                putExtra(EXTRA_SUB, sub).putExtra(EXTRA_PROFILE, profile)
                names?.let { putStringArrayListExtra(EXTRA_NAMES, ArrayList(it)) }
            }
        }

        fun consent(ctx: Context): Intent? = if (Settings.load(ctx).proxyMode) null else VpnService.prepare(ctx)

        fun allowed(ctx: Context): Boolean = runCatching {
            @Suppress("DEPRECATION")
            ctx.getSystemService(AppOpsManager::class.java).checkOpNoThrow("android:activate_vpn", Process.myUid(), ctx.packageName) == AppOpsManager.MODE_ALLOWED
        }.getOrDefault(false)

        fun settle(ctx: Context): Boolean {
            @Suppress("DEPRECATION")
            val alive = ctx.getSystemService(ActivityManager::class.java).getRunningServices(Int.MAX_VALUE).any { it.pid != 0 && it.service.className == RynetService::class.java.name }
            val s = VpnState.load(ctx)
            if (!s.status.active && !s.blocked && !s.paused) return alive
            val cm = ctx.getSystemService(ConnectivityManager::class.java)

            @Suppress("DEPRECATION")
            val vpnUp = cm.allNetworks.any { cm.getNetworkCapabilities(it)?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true }
            if (!alive || s.status == Status.On && !vpnUp && !Settings.load(ctx).proxyMode) VpnState.dropStale(ctx)
            return alive
        }

        fun pingAll(ctx: Context, subs: List<String>) {
            if (subs.isNotEmpty()) send(ctx, ACTION_PING_ALL) { putStringArrayListExtra(EXTRA_SUBS, ArrayList(subs)) }
        }

        fun speedtest(ctx: Context, sel: Selection) = send(ctx, ACTION_SPEEDTEST, sel)

        fun services(ctx: Context, sel: Selection, list: String): String = ask(ctx, ACTION_SERVICES, sel, 20) { putExtra(EXTRA_SERVICES, list) }

        fun traffic(ctx: Context): String = ask(ctx, ACTION_TRAFFIC, null, 3) {}

        internal fun answer(to: Messenger, text: String) {
            runCatching { to.send(Message.obtain().apply { data = Bundle().apply { putString(EXTRA_REPLY, text) } }) }
        }

        private fun ask(ctx: Context, action: String, sel: Selection?, seconds: Long, extra: Intent.() -> Unit): String {
            val answer = java.util.concurrent.ArrayBlockingQueue<String>(1)
            val reply = Messenger(
                Handler(Looper.getMainLooper()) {
                    answer.offer(it.data.getString(EXTRA_REPLY).orEmpty())
                    true
                }
            )
            send(ctx, action, sel) { putExtra(EXTRA_REPLY, reply).extra() }
            return answer.poll(seconds, java.util.concurrent.TimeUnit.SECONDS).orEmpty()
        }

        fun cancelPing(ctx: Context) = send(ctx, ACTION_PING_CANCEL)

        fun cancelSpeedtest(ctx: Context) = send(ctx, ACTION_SPEEDTEST_CANCEL)

        fun iconChanged(ctx: Context) = send(ctx, ACTION_ICON)

        fun flushLog(ctx: Context) = send(ctx, ACTION_FLUSH_LOG)

        fun autoCheck(ctx: Context) = send(ctx, ACTION_AUTO_CHECK)

        fun livePing(ctx: Context) {
            runCatching { send(ctx, ACTION_LIVE_PING) }
        }

        fun probe(ctx: Context) = send(ctx, ACTION_PROBE)

        fun dumpHeap(ctx: Context, path: String) = send(ctx, ACTION_HPROF) { putExtra(EXTRA_PATH, path) }

        fun applySettings(ctx: Context) = send(ctx, ACTION_SETTINGS)

        fun applyTunnel(ctx: Context) {
            if (VpnState.load(ctx).status.active) runCatching { send(ctx, ACTION_APPLY) }
        }

        fun applyLists(ctx: Context) {
            if (VpnState.load(ctx).status.active) runCatching { send(ctx, ACTION_APPLY) { putExtra(EXTRA_LISTS, true) } }
        }

        fun unblock(ctx: Context) = send(ctx, ACTION_UNBLOCK)

        fun disconnect(ctx: Context, reason: String) {
            try {
                send(ctx, ACTION_DISCONNECT) { putExtra(EXTRA_REASON, reason) }
            } catch (_: IllegalStateException) {
                VpnState.publish(ctx, VpnState(Status.Off))
            }
        }
    }
}
