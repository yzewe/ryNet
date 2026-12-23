package dev.yzewe.rynet.vpn

import android.app.AppOpsManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.os.Process
import androidx.test.core.app.ApplicationProvider
import dev.yzewe.rynet.data.Local
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Status
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.VpnState
import java.net.InetAddress
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class ServiceStateTest {
    private val app = ApplicationProvider.getApplicationContext<Context>()

    private fun service() = Robolectric.buildService(RynetService::class.java).create().get()

    private fun RynetService.run(action: String) = onStartCommand(Intent(app, RynetService::class.java).setAction(action), 0, 1)

    @Test
    fun workingVpnStaysStickyAfterOtherCommands() {
        val s = service()
        assertEquals(Service.START_NOT_STICKY, s.run(RynetService.ACTION_PING_CANCEL))
        s.tun = ParcelFileDescriptor.createPipe()[0]
        assertEquals(Service.START_STICKY, s.run(RynetService.ACTION_PING_CANCEL))
        s.closeTun()
        assertEquals(Service.START_NOT_STICKY, s.run(RynetService.ACTION_PING_CANCEL))
        s.wifiPaused = Selection(Local.ID, "Германия")
        assertEquals(Service.START_STICKY, s.run(RynetService.ACTION_PING_CANCEL))
    }

    @Test
    fun theVpnReturnsOnlyWhenTheSystemRestartsTheKeeper() {
        Settings.save(app, Settings(proxyMode = true))
        Subs.select(app, Selection(Local.ID, "Германия"))
        VpnState.publish(app, VpnState(Status.On, "Германия"))
        val keeper = Robolectric.buildService(KeepService::class.java).create().get()
        while (shadowOf(app as android.app.Application).nextStartedService != null) Unit
        assertEquals(Service.START_STICKY, keeper.onStartCommand(Intent(app, KeepService::class.java), 0, 1))
        assertNull(shadowOf(app).nextStartedService)
        keeper.onStartCommand(null, 0, 2)
        keeper.onDestroy()
        shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(2))
        assertNull(shadowOf(app).nextStartedService)
        keeper.onStartCommand(null, 0, 3)
        shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(2))
        val next = shadowOf(app).nextStartedService
        assertEquals(RynetService.ACTION_CONNECT, next.action)
        assertEquals(RynetService::class.java.name, next.component?.className)
    }

    @Test
    fun revokeRunsOnMainThread() {
        val s = service()
        VpnState.publish(app, VpnState(Status.On, "Германия"))
        Thread { s.onRevoke() }.apply { start() }.join()
        assertEquals(Status.On, VpnState.load(app).status)
        shadowOf(Looper.getMainLooper()).idle()
        assertEquals(Status.Off, VpnState.load(app).status)
    }

    @Test
    fun permissionIsReadWithoutTakingTheVpn() {
        val ops = shadowOf(app.getSystemService(AppOpsManager::class.java))
        for ((mode, allowed) in listOf(AppOpsManager.MODE_IGNORED to false, AppOpsManager.MODE_ALLOWED to true)) {
            ops.setMode("android:activate_vpn", Process.myUid(), app.packageName, mode)
            assertEquals(allowed, RynetService.allowed(app))
        }
    }

    @Test
    fun staleStateIsClearedWhenTheProcessIsGone() {
        for (stale in listOf(VpnState(Status.On, "a"), VpnState(Status.Connecting, "a", waiting = true), VpnState(Status.Error, "a", blocked = true))) {
            VpnState.publish(app, stale)
            RynetService.settle(app)
            assertEquals(VpnState(Status.Off), VpnState.load(app))
        }
        val error = VpnState(Status.Error, "a", error = "x")
        VpnState.publish(app, error)
        RynetService.settle(app)
        assertEquals(error, VpnState.load(app))
    }

    private fun boot(action: String, was: Status, autostart: Boolean, beforeReceiver: () -> Unit = {}): Intent? {
        Subs.select(app, Selection(Local.ID, "Германия"))
        Settings.save(app, Settings(autostart = autostart, proxyMode = true))
        VpnState.publish(app, VpnState(was, "Германия"))
        beforeReceiver()
        BootReceiver().onReceive(app, Intent(action))
        return shadowOf(app as android.app.Application).nextStartedService
    }

    @Test
    fun updateBringsBackOnlyAWorkingVpn() {
        val started = boot(Intent.ACTION_MY_PACKAGE_REPLACED, Status.On, autostart = false)
        assertEquals(RynetService.ACTION_CONNECT, started?.action)
        assertTrue(started!!.getBooleanExtra("alone", false))
        shadowOf(app.packageManager).getInternalMutablePackageInfo(app.packageName).lastUpdateTime = System.currentTimeMillis() + 1
        assertNull(boot(Intent.ACTION_MY_PACKAGE_REPLACED, Status.Off, autostart = true))
    }

    @Test
    fun updateBringsBackTheVpnWhenTheStateWasDroppedFirst() {
        shadowOf(app.packageManager).getInternalMutablePackageInfo(app.packageName).lastUpdateTime = System.currentTimeMillis()
        val started = boot(Intent.ACTION_MY_PACKAGE_REPLACED, Status.On, autostart = false) { VpnState.dropStale(app) }
        assertEquals(RynetService.ACTION_CONNECT, started?.action)
    }

    @Test
    fun rebootFollowsTheSettingAndForgetsTheOldState() {
        assertNull(boot(Intent.ACTION_BOOT_COMPLETED, Status.On, autostart = false))
        assertEquals(Status.Off, VpnState.load(app).status)
        assertEquals(RynetService.ACTION_CONNECT, boot(Intent.ACTION_BOOT_COMPLETED, Status.On, autostart = true)?.action)
    }

    @Test
    fun onlyAFullyReplacedAddressFamilyCutsConnections() {
        fun ips(vararg a: String) = a.map(InetAddress::getByName)
        assertFalse(moved(emptyList(), ips("10.0.0.2")))
        assertFalse(moved(ips("10.0.0.2"), ips("10.0.0.2", "2001:db8::1")))
        assertFalse(moved(ips("10.0.0.2", "2001:db8::1", "2001:db8::2"), ips("10.0.0.2", "2001:db8::1", "2001:db8::3")))
        assertTrue(moved(ips("10.0.0.2", "2001:db8::1"), ips("10.0.0.7", "2001:db8::1")))
        assertTrue(moved(ips("10.0.0.2", "2001:db8::1"), ips("10.0.0.2", "2001:db8:1::1")))
    }

    @Test
    fun passingFailuresAreRetriedInBothLanguages() {
        for (why in listOf("Таймаут: сервер не ответил вовремя", "Нет сети", "Timeout: the server did not answer in time", "Connection reset: looks like blocking", "No network", "Could not find the server address (DNS)")) {
            assertTrue(why, RynetService.retryable(why))
        }
        assertFalse(RynetService.retryable("Wrong password: the Hysteria server rejected it"))
        assertEquals(listOf(5_000L, 10_000L, 20_000L, 300_000L, 300_000L), listOf(0, 1, 2, 6, 40).map(RynetService::retryDelay))
    }
}
