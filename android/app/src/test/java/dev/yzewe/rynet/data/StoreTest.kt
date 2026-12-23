package dev.yzewe.rynet.data

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = android.app.Application::class)
class StoreTest {
    private val ctx = ApplicationProvider.getApplicationContext<Context>()

    @Test
    fun sameTextIsParsedOnce() {
        var parsed = 0
        val c = Store.Cached("x.json") { t -> t.toIntOrNull()?.let { listOf(it) }.also { parsed++ } }
        assertNull(c.load(ctx))
        Store.write(ctx, "x.json", "1")
        val first = c.load(ctx)
        assertSame(first, c.load(ctx))
        assertEquals(1, parsed)
        Store.write(ctx, "x.json", "2")
        assertEquals(listOf(2), c.load(ctx))
        Store.write(ctx, "x.json", "broken")
        assertNull(c.load(ctx))
        Store.delete(ctx, "x.json")
        assertNull(c.load(ctx))
    }

    @Test
    fun pingLeftRunningGoesStaleWithoutAFileChange() {
        val at = System.currentTimeMillis() - Pings.STALE_MS + 400
        Store.write(ctx, "pings.json", """{"sub":"a","results":{"de":40},"running":true,"at":$at}""")
        assertTrue(Pings.load(ctx).running)
        Thread.sleep(500)
        assertFalse(Pings.load(ctx).running)
        assertEquals(mapOf("de" to 40), Pings.load(ctx).results)
    }
}
