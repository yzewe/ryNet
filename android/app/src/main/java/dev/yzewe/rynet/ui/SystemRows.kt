package dev.yzewe.rynet.ui

import android.annotation.SuppressLint
import android.app.StatusBarManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.annotation.RequiresApi
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.LifecycleResumeEffect
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.AppIcon
import dev.yzewe.rynet.vpn.QuickTile

@Composable
internal fun SystemSection() {
    val ctx = LocalContext.current
    var unrestricted by remember { mutableStateOf(ctx.batteryUnrestricted()) }
    var tileAdded by remember { mutableStateOf(QuickTile.added(ctx)) }
    LifecycleResumeEffect(Unit) {
        unrestricted = ctx.batteryUnrestricted()
        tileAdded = QuickTile.added(ctx)
        onPauseOrDispose {}
    }
    val battery = remember(unrestricted) { ctx.firstOpenable(ctx.batteryIntents(unrestricted)) }
    val alwaysOn = remember { ctx.firstOpenable(listOf(Intent(Settings.ACTION_VPN_SETTINGS))) }
    val rows = listOfNotNull(
        battery?.let { Item(Glyph.Battery, stringResource(R.string.settings_system_battery), stringResource(R.string.settings_system_battery_summary), unrestricted) { ctx.open(it) } },
        alwaysOn?.let { Item(Glyph.Lock, stringResource(R.string.settings_system_always_on), stringResource(R.string.settings_system_always_on_summary)) { ctx.open(it) } },
        if (Build.VERSION.SDK_INT >= 33 && !tileAdded && !isTv(ctx)) {
            Item(Glyph.Grid, stringResource(R.string.settings_system_tile), stringResource(R.string.settings_system_tile_summary), action = true) {
                ctx.requestTile { tileAdded = true }
            }
        } else {
            null
        }
    )
    if (rows.isEmpty()) return
    Header(stringResource(R.string.settings_system))
    Group(rows)
}

private fun Context.batteryUnrestricted(): Boolean = getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(packageName)

@SuppressLint("BatteryLife")
private fun Context.batteryIntents(unrestricted: Boolean): List<Intent> = listOfNotNull(
    Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:$packageName")).takeIf { !unrestricted && !resources.getBoolean(R.bool.play) },
    Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
)

private fun Context.firstOpenable(intents: List<Intent>): Intent? = intents.firstOrNull { it.resolveActivity(packageManager) != null }

private fun Context.open(intent: Intent) {
    runCatching { startActivity(intent) }
}

@RequiresApi(33)
private fun Context.requestTile(onAdded: () -> Unit) {
    runCatching {
        getSystemService(StatusBarManager::class.java).requestAddTileService(
            ComponentName(this, dev.yzewe.rvpn.vpn.QuickTile::class.java),
            getString(R.string.app_name),
            Icon.createWithResource(this, AppIcon.notif(this)),
            mainExecutor
        ) { if (it == StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ADDED || it == StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ALREADY_ADDED) onAdded() }
    }
}
