package dev.yzewe.rynet.vpn

import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import dev.yzewe.rynet.data.Diag
import dev.yzewe.rynet.data.Subs

class KeepService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent == null) main.postDelayed(restore, RESTORE_MS)
        return START_STICKY
    }

    override fun onDestroy() {
        main.removeCallbacks(restore)
        super.onDestroy()
    }

    private val main = Handler(Looper.getMainLooper())
    private val restore = Runnable {
        if (RynetService.settle(this)) return@Runnable
        val sel = Subs.selection(this)
        val back = sel != null && RynetService.consent(this) == null && runCatching { RynetService.connect(this, sel, alone = true) }.isSuccess
        Diag.event(this, "vpn", "state" to "restored", "ok" to back)
        if (!back) stopSelf()
    }

    companion object {
        const val RESTORE_MS = 500L

        fun on(ctx: Context) {
            runCatching { ctx.startService(Intent(ctx, KeepService::class.java)) }
        }

        fun off(ctx: Context) {
            runCatching { ctx.stopService(Intent(ctx, KeepService::class.java)) }
        }
    }
}
