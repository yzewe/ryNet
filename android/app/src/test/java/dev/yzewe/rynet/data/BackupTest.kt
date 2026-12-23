package dev.yzewe.rynet.data

import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class BackupTest {
    private val ctx = ApplicationProvider.getApplicationContext<android.content.Context>()
    private val info = SubInfo("https://sub.example/a", "Моя", 0, 0, 0, 0, 1, null)

    @Test
    fun onlyChosenPartsTravel() {
        Settings.save(ctx, Settings(routing = RoutingMode.Smart, fakeDns = true, mtu = 1400, theme = ThemeMode.Dark))
        Subs.import(ctx, Sub("s1", info), "[]")
        Subs.select(ctx, Selection("s1", "p"))
        val file = Backup.export(ctx, setOf(Backup.Part.Routing, Backup.Part.Subs, Backup.Part.Network), "test")
        assertTrue(String(file.copyOfRange(0, 5)) == "RYNET")

        Settings.save(ctx, Settings())
        Subs.remove(ctx, "s1")
        val snap = Backup.read(file)
        assertEquals(setOf(Backup.Part.Routing, Backup.Part.Subs, Backup.Part.Network), snap.parts.keys)
        fun local(tag: String) = ctx.createConfigurationContext(android.content.res.Configuration(ctx.resources.configuration).apply { setLocale(java.util.Locale.forLanguageTag(tag)) })
        assertEquals("1 подписка", snap.summary(local("ru"), Backup.Part.Subs))
        assertEquals("1 subscription", snap.summary(local("en"), Backup.Part.Subs))
        val (_, new) = Backup.apply(ctx, snap, setOf(Backup.Part.Routing, Backup.Part.Subs))
        assertEquals(RoutingMode.Smart, new.routing)
        assertTrue(new.fakeDns)
        assertEquals(0, new.mtu)
        assertEquals(ThemeMode.System, new.theme)
        assertEquals(listOf("s1"), Subs.list(ctx).map { it.id })
        assertEquals("[]", Subs.body(ctx, "s1"))
        assertEquals(Selection("s1", "p"), Subs.selection(ctx))
    }

    @Test
    fun sameUrlReplacesLocalSubscription() {
        Subs.import(ctx, Sub("local", info), "[1]")
        Subs.import(ctx, Sub("fromFile", info.copy(title = "Из файла")), "[2]")
        assertEquals(listOf("fromFile"), Subs.list(ctx).map { it.id })
    }

    @Test
    fun everySettingTravelsExceptLocalOnes() {
        val local = setOf("dismissedNotices", "remoteControl", "uiDebug")
        val stored = Settings().toJson().keys().asSequence().toSet()
        assertEquals(local, stored - Backup.Part.entries.flatMap { it.settingsKeys }.toSet())
    }

    @Test
    fun hugeFileIsNotCalledCorrupted() {
        val zip = java.io.ByteArrayOutputStream()
        java.util.zip.GZIPOutputStream(zip).use { z -> repeat(33) { z.write(ByteArray(1 shl 20)) } }
        val e = assertThrows(Backup.Invalid::class.java) { Backup.read("RYNET\u0001".toByteArray() + zip.toByteArray()) }
        assertEquals(dev.yzewe.rynet.R.string.settings_backup_too_large, e.reason)
    }

    @Test
    fun rejectsForeignFiles() {
        assertThrows(IllegalArgumentException::class.java) { Backup.read("{\"a\":1}".toByteArray()) }
        assertThrows(IllegalArgumentException::class.java) { Backup.read("RYNET\u0001garbage".toByteArray()) }
    }

    @Test fun geoSourcesSurviveAndBadOnesAreDropped() {
        val own = listOf(GeoSource("s0a1b2c3d", "runetfreedom", "https://example.org/geosite.dat"), GeoSource("s00000001", "my.dat"))
        val o = Settings(geoSources = own).toJson()
        assertEquals(own, Settings.fromJson(o).geoSources)
        o.getJSONArray("geoSources").put(org.json.JSONObject().put("id", "../x").put("name", "x")).put(GeoSource("s00000002", "x", "file:///etc/hosts").toJson()).put(own[0].toJson())
        assertEquals(own, Settings.fromJson(o).geoSources)
    }
}
