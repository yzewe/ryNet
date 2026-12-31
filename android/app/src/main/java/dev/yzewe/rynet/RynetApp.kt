package dev.yzewe.rynet

import android.app.Activity
import android.app.Application
import android.os.Bundle
import dev.yzewe.rynet.data.AppIcon
import dev.yzewe.rynet.data.Diag
import dev.yzewe.rynet.data.IdleWatch
import dev.yzewe.rynet.data.Plugins
import dev.yzewe.rynet.ui.leaveDotsAfterCrash
import dev.yzewe.rynet.vpn.RynetService

class RynetApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Diag.catchCrashes(this)
        runCatching { Lang.adopt(this) }
        runCatching { AppIcon.retire(this) }
        runCatching { leaveDotsAfterCrash(this) }
        runCatching { Plugins.init(this) }
        registerActivityLifecycleCallbacks(object : ActivityLifecycleCallbacks {
            private var shown = 0

            override fun onActivityStarted(a: Activity) {
                if (shown++ == 0) IdleWatch.opened()
            }

            override fun onActivityStopped(a: Activity) {
                if (--shown > 0) return
                RynetService.applyTunnel(a)
                IdleWatch.closed(a)
            }

            override fun onActivityCreated(a: Activity, state: Bundle?) = Unit
            override fun onActivityResumed(a: Activity) = Unit
            override fun onActivityPaused(a: Activity) = Unit
            override fun onActivitySaveInstanceState(a: Activity, out: Bundle) = Unit
            override fun onActivityDestroyed(a: Activity) = Unit
        })
    }
}
