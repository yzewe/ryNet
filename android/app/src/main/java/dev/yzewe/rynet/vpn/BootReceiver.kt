package dev.yzewe.rynet.vpn

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.VpnState

class BootReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent) {
        val updated = intent.action == Intent.ACTION_MY_PACKAGE_REPLACED
        if (!updated && intent.action != Intent.ACTION_BOOT_COMPLETED) return
        RynetService.settle(ctx)
        val wanted = if (updated) VpnState.droppedAt(ctx) >= ctx.packageManager.getPackageInfo(ctx.packageName, 0).lastUpdateTime else Settings.load(ctx).autostart
        if (!wanted || VpnState.load(ctx).status.active || RynetService.consent(ctx) != null) return
        val sel = Subs.selection(ctx) ?: return
        RynetService.connect(ctx, sel, alone = true)
    }
}
