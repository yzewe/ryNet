package dev.yzewe.rynet.data

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = android.app.Application::class)
class GeoTest {
    private val ctx = ApplicationProvider.getApplicationContext<Context>()

    @Test
    fun referencesFromConfigsAndRules() {
        val text = """{"domain":["geosite:google","geosite:google","geosite:d0a1b2c3d-own"],"ip":["geoip:!cn","geoip:private"]}""" +
            "\n- GEOSITE,YouTube,PROXY\ngeoip,DE,DIRECT\nGEOSITE,s0a1b2c3d-mine,PROXY\nAND,((GEOSITE,steam),(NETWORK,udp)),DIRECT"
        assertEquals(
            listOf("geosite" to "google", "geoip" to "cn", "geosite" to "youtube", "geoip" to "de", "geosite" to "steam", "geosite" to "category-ru", "geoip" to "ru"),
            Geo.referenced(sequenceOf(text)).toList()
        )
    }

    @Test
    fun listIsAskedForAgainOnlyAfterHalfADay() {
        val list = File(Geo.dir(ctx), "geosite-google.list")
        val etag = File(Geo.dir(ctx), "geosite-google.etag")
        assertFalse(Geo.fresh(ctx, "geosite-google"))
        list.writeText("domain:google.com\n")
        assertFalse(Geo.fresh(ctx, "geosite-google"))
        etag.writeText("\"a\"")
        assertTrue(Geo.fresh(ctx, "geosite-google"))
        etag.setLastModified(System.currentTimeMillis() - Geo.FRESH_MS - 1000)
        assertFalse(Geo.fresh(ctx, "geosite-google"))
        etag.setLastModified(System.currentTimeMillis() + 3_600_000)
        assertFalse(Geo.fresh(ctx, "geosite-google"))
        etag.setLastModified(System.currentTimeMillis())
        list.writeText("")
        assertFalse(Geo.fresh(ctx, "geosite-google"))
    }
}
