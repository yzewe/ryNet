package dev.yzewe.rynet.vpn

import android.app.ActivityManager
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import androidx.test.core.app.ApplicationProvider
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Status
import dev.yzewe.rynet.data.VpnState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class CoreProcessTest {
    private val app = ApplicationProvider.getApplicationContext<Context>()
    private val service = ComponentName(app, RynetService::class.java)

    @Test
    fun quickControlsLiveInTheVpnProcess() {
        val pm = app.packageManager
        val core = pm.getServiceInfo(service, 0).processName
        assertEquals(core, pm.getServiceInfo(ComponentName(app, dev.yzewe.rvpn.vpn.QuickTile::class.java), 0).processName)
        for (action in listOf(AppWidgetManager.ACTION_APPWIDGET_UPDATE, Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED, Control.TOGGLE)) {
            val found = pm.queryBroadcastReceivers(Intent(action).setPackage(app.packageName), 0)
            assertEquals(action, listOf(core), found.map { it.activityInfo.processName }.distinct())
        }
    }

    @Test
    fun theProcessAloneDoesNotKeepAnOldStateOnlyTheServiceDoes() {
        val manager = shadowOf(app.getSystemService(ActivityManager::class.java))
        manager.setProcesses(listOf(ActivityManager.RunningAppProcessInfo("${app.packageName}:core", 1, null)))
        Settings.save(app, Settings(proxyMode = true))
        val on = VpnState(Status.On, "Германия")
        VpnState.publish(app, on)
        fun running(pid: Int) = manager.setServices(listOf(ActivityManager.RunningServiceInfo().apply { service = this@CoreProcessTest.service }.also { it.pid = pid }))
        running(1)
        assertTrue(RynetService.settle(app))
        assertEquals(on, VpnState.load(app))
        running(0)
        assertFalse(RynetService.settle(app))
        assertEquals(VpnState(Status.Off), VpnState.load(app))
    }
}
