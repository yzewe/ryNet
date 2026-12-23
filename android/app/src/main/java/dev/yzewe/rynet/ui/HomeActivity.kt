package dev.yzewe.rynet.ui

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.remember
import androidx.core.content.ContextCompat
import dev.yzewe.rynet.data.AutoSelect
import dev.yzewe.rynet.data.Countries
import dev.yzewe.rynet.data.DeepLink
import dev.yzewe.rynet.data.Local
import dev.yzewe.rynet.data.Pings
import dev.yzewe.rynet.data.Routes
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.TvLink
import dev.yzewe.rynet.data.Usage
import dev.yzewe.rynet.data.VpnState
import dev.yzewe.rynet.data.daemon
import dev.yzewe.rynet.vpn.RynetService

private val pingIo = java.util.concurrent.Executors.newSingleThreadExecutor(daemon("rynet-pings"))

open class HomeActivity : ComponentActivity() {
    private lateinit var state: UiState
    protected open val only: Screen? get() = null
    internal val single: Boolean get() = only != null

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            when (intent.action) {
                VpnState.ACTION -> {
                    state.vpn = VpnState.load(context)
                    state.selection = Subs.selection(context)
                }

                Pings.ACTION -> if (pingsQueued.compareAndSet(false, true)) {
                    pingIo.execute {
                        pingsQueued.set(false)
                        val p = Pings.load(context)
                        runOnUiThread { state.updatePings(p) }
                    }
                }

                AutoSelect.ACTION -> state.auto = AutoSelect.load(context)

                Countries.ACTION -> state.reloadSubs(context)

                else -> state.reload(context)
            }
        }
    }
    private val pingsQueued = java.util.concurrent.atomic.AtomicBoolean(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        state = UiState(this)
        if (only == Screen.Servers) {
            state.screen = Screen.Servers
            state.shown = state.shown ?: Usage.ALL_TAB
        } else if (only == Screen.Speed) {
            state.screen = Screen.Speed
            state.speedTarget = SpeedActivity.target(intent) ?: state.selection
        } else {
            val replayed = intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0 || savedInstanceState != null && lastNonConfigurationInstance == null
            if (!replayed) {
                state.incoming = serverLink(intent)
                state.incomingSub = subLink(intent)
                state.tvOffer = tvLink(intent)
                openSet(intent)
            }
            openAuto(intent)
            openServerList(intent)
            openShortcut(intent)
            Shortcuts.publish(this)
        }
        setContent {
            if (!single && state.incoming == null && state.incomingSub == null && state.tvOffer == null) {
                SideEffect { if (intent.action == Intent.ACTION_VIEW) intent = Intent(this, javaClass) }
            }
            AppFrame(state.settings) {
                val notices = remember(state.settings.dismissedNotices) {
                    Notices(state.settings.dismissedNotices) { key ->
                        val old = state.settings
                        val new = old.dismissNotice(key)
                        Settings.change(this, old, new)
                        state.settings = new
                    }
                }
                CompositionLocalProvider(LocalNotices provides notices) { App(state, only) }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        serverLink(intent)?.let { state.incoming = it }
        subLink(intent)?.let { state.incomingSub = it }
        tvLink(intent)?.let { state.tvOffer = it }
        openSet(intent)
        openAuto(intent)
        openServerList(intent)
        openShortcut(intent)
    }

    private fun openServerList(intent: Intent?) {
        if (intent?.getBooleanExtra(EXTRA_SERVERS, false) != true) return
        intent.removeExtra(EXTRA_SERVERS)
        if (state.subs.isEmpty()) return
        state.screen = Screen.Home
        state.sheet = Sheet.None
        startActivity(Intent(this, ServersActivity::class.java))
    }

    private fun openShortcut(intent: Intent?) {
        when (intent?.getStringExtra(Shortcuts.EXTRA)) {
            Shortcuts.REFRESH -> state.refreshAll = true
            Shortcuts.SPEED -> state.speedNow = true
            else -> return
        }
        intent.removeExtra(Shortcuts.EXTRA)
    }

    private fun openAuto(intent: Intent?) {
        if (intent?.getBooleanExtra(EXTRA_AUTO_WHY, false) != true) return
        intent.removeExtra(EXTRA_AUTO_WHY)
        state.screen = Screen.Home
        state.sheet = Sheet.AutoWhy
    }

    private fun viewLink(intent: Intent?): String? = intent?.takeIf { it.action == Intent.ACTION_VIEW }?.dataString

    private fun openSet(intent: Intent?) {
        val link = viewLink(intent)?.takeIf { Routes.isLink(it) } ?: return
        startActivity(SettingsActivity.importRoute(this, link))
    }

    private fun serverLink(intent: Intent?): String? {
        val link = viewLink(intent) ?: return null
        return link.takeIf { Local.isServers(it) } ?: (DeepLink.parse(link) as? DeepLink.Target.Servers)?.text
    }

    private fun tvLink(intent: Intent?): TvLink.Offer? = viewLink(intent)?.let { TvLink.parse(it) }

    private fun subLink(intent: Intent?): DeepLink.Target.Subscription? = viewLink(intent)?.let { DeepLink.parse(it) as? DeepLink.Target.Subscription }

    override fun onStart() {
        super.onStart()
        if (!RynetService.settle(this)) Pings.load(this).takeIf { it.running }?.let { Pings.publish(this, it.copy(running = false)) }
        state.reload(this)
        state.selection = Subs.selection(this)
        if (Subs.list(this) != state.subs) state.reloadSubs(this)
        if (state.screen == Screen.AddSub && state.subs.isEmpty() && Subs.list(this).isNotEmpty()) {
            state.reloadSubs(this)
            state.screen = Screen.Home
        }
        val old = state.settings
        Settings.pruneSubs(this)
        val new = Settings.load(this)
        state.settings = new
        if (old.exitFlags != new.exitFlags) state.reloadSubs(this)
        val sel = Subs.active(this)
        if (old.on(sel).tunnelDiffers(new.on(sel)) && state.vpn.status.active) {
            state.selection?.let { RynetService.connect(this, it) }
        }
        state.auto = AutoSelect.load(this)
        val filter = IntentFilter(VpnState.ACTION).apply {
            addAction(Pings.ACTION)
            addAction(AutoSelect.ACTION)
            addAction(Countries.ACTION)
        }
        ContextCompat.registerReceiver(this, receiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
    }

    override fun onStop() {
        unregisterReceiver(receiver)
        super.onStop()
    }

    companion object {
        const val EXTRA_AUTO_WHY = "auto_why"
        const val EXTRA_SERVERS = "servers"
    }
}

class ServersActivity : HomeActivity() {
    override val only: Screen get() = Screen.Servers
}

class SpeedActivity : HomeActivity() {
    override val only: Screen get() = Screen.Speed

    companion object {
        private const val EXTRA_SUB = "sub"
        private const val EXTRA_PROFILE = "profile"
        fun intent(ctx: Context, target: Selection): Intent = Intent(ctx, SpeedActivity::class.java).putExtra(EXTRA_SUB, target.sub).putExtra(EXTRA_PROFILE, target.profile)
        fun target(intent: Intent): Selection? {
            val sub = intent.getStringExtra(EXTRA_SUB) ?: return null
            val profile = intent.getStringExtra(EXTRA_PROFILE) ?: return null
            return Selection(sub, profile)
        }
    }
}
