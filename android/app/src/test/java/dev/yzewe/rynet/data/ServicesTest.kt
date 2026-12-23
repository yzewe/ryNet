package dev.yzewe.rynet.data

import dev.yzewe.rynet.data.ServiceCheck.Access
import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class ServicesTest {
    private val own = Service("a1b2c3d4", "Notes", "https://notes.example.com/", 3, "not available")

    @Test
    fun addresses() {
        assertEquals("https://notion.com/", Services.address(" notion.com "))
        assertEquals("http://site.ru:8080/a?b=1", Services.address("http://Site.ru:8080/a?b=1"))
        assertEquals("https://xn--80aesfpebagmfblc0a.xn--p1ai/", Services.address("стопкоронавирус.рф"))
        assertEquals("https://192.168.1.10/", Services.address("192.168.1.10"))
        listOf("", "notion", "a b.com", "ftp://a.com", "https://", "user@a.com").forEach { assertNull(it, Services.address(it)) }
    }

    @Test
    fun namesFromAddress() {
        val names = listOf("notion.com", "www.bbc.co.uk", "web.mts.ru", "co.com", "192.168.1.10", "пример.рф").map { Services.nameOf(Services.address(it)!!) }
        assertEquals(listOf("Notion", "Bbc", "Mts", "Co", "192.168.1.10", "Пример"), names)
    }

    @Test
    fun storedList() {
        assertEquals(Services.DEFAULT, Settings().services)
        assertEquals(Services.DEFAULT, Settings.fromJson(org.json.JSONObject()).services)
        val list = listOf(Service("netflix"), own, Service("claude"))
        assertEquals(list, Settings.fromJson(Settings(services = list).toJson()).services)
        assertEquals(emptyList<Service>(), Settings.fromJson(Settings(services = emptyList()).toJson()).services)
        assertEquals(listOf(Service("claude")), Services.fromJson(JSONArray("""[{"key":"claude"},{"key":"claude"},{"key":"bad","url":"nope"}]""")))
    }

    @Test
    fun coreQuery() {
        assertEquals("", Service("claude").query().getString("url"))
        assertEquals("https://www.netflix.com/", Service("netflix").query().getString("url"))
        assertEquals("not available", own.query().getString("deny"))
    }

    @Test
    fun silentSiteIsClosedOnlyWhenServerWorks() {
        val site = Service("telegram")
        val list = listOf(Service("claude"), site)
        fun shown(claude: Access) = ServiceCheck.shown(list, mapOf(list[0].probe to claude, site.probe to Access.Silent))[site.probe]
        assertEquals(Access.Blocked, shown(Access.Open))
        assertEquals(Access.Blocked, shown(Access.Blocked))
        assertEquals(Access.Unknown, shown(Access.Unknown))
    }
}
