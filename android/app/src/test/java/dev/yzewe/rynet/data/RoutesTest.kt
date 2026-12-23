package dev.yzewe.rynet.data

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class RoutesTest {
    private val server = Selection("sub", "Германия")

    private val work = Route(
        "a1", "Работа", shape = 2, icon = 3, action = RuleAction.Direct,
        what = What.of(listOf(Piece(Part.Site, "slack.com"), Piece(Part.Site, "notion.so"), Piece(Part.App, "com.slack"), Piece(Part.Net, "10.0.0.0/8"), Piece(Part.Category, "github")))
    )

    private fun again(s: Settings) = Settings.fromJson(JSONObject(s.toJson().toString()))

    @Test fun inputsAreNormalised() {
        assertEquals("www.youtube.com", Routes.domain("https://www.YouTube.com/watch?v=1"))
        assertEquals("x.com", Routes.domain("*.x.com"))
        assertEquals("xn--e1afmkfd.xn--p1ai", Routes.domain("пример.рф"))
        assertNull(Routes.domain("not a domain"))
        assertEquals("1.2.3.4/32" to false, Routes.cidr("1.2.3.4"))
        assertEquals("2001:db8::/32" to true, Routes.cidr("2001:db8::/32"))
        assertNull(Routes.cidr("300.1.1.1"))
        assertNull(Routes.cidr("10.0.0.0/33"))
        assertEquals("443", Routes.port("443"))
        assertEquals("udp:27000-27100", Routes.port("27000 - 27100 udp"))
        assertEquals("tcp:22", Routes.port("tcp:22"))
        assertNull(Routes.port("70000"))
        assertNull(Routes.port("90-80"))
    }

    @Test fun guessPicksTheKind() {
        fun kind(s: String) = Routes.guess(s)?.let { it.part to it.value }
        assertEquals(Part.Site to "youtube.com", kind("https://youtube.com/watch"))
        assertEquals(Part.Net to "10.0.0.0/8", kind("10.0.0.0/8"))
        assertEquals(Part.Net to "geoip:ru", kind("GeoIP:RU"))
        assertEquals(Part.Category to "youtube", kind("geosite:YouTube"))
        assertEquals(Part.Port to "443", kind("443"))
        assertNull(kind("телеграм"))
    }

    @Test fun plainRouteBecomesPlainRules() {
        assertEquals(
            listOf("GEOSITE,github,DIRECT", "PROCESS-NAME,com.slack,DIRECT", "DOMAIN-SUFFIX,slack.com,DIRECT", "DOMAIN-SUFFIX,notion.so,DIRECT", "IP-CIDR,10.0.0.0/8,DIRECT,no-resolve"),
            Routes.mihomo(listOf(work, work.copy(id = "b", enabled = false))).lines()
        )
        val ports = Route("p", action = RuleAction.Block, what = What.of(Part.Port, "udp:443", "25"))
        assertEquals(listOf("AND,((NETWORK,udp),(DST-PORT,443)),REJECT", "DST-PORT,25,REJECT"), Routes.mihomo(listOf(ports)).lines())
    }

    @Test fun exceptionsWrapTheRouteInABlock() {
        val r = Route("a", action = RuleAction.Direct, what = What.of(Part.Category, "category-ru"), except = What.of(listOf(Piece(Part.Site, "kinopoisk.ru"), Piece(Part.Net, "geoip:ru"))))
        assertEquals(
            listOf("ROUTE,DIRECT,((DOMAIN-SUFFIX,kinopoisk.ru),(GEOIP,ru))", "GEOSITE,category-ru,DIRECT", "ROUTE"),
            Routes.mihomo(listOf(r)).lines()
        )
    }

    @Test fun ownTextWithoutATargetFollowsTheRoute() {
        val r = Route("a", action = RuleAction.Direct, text = "# note\nDOMAIN-SUFFIX,a.test\nIP-CIDR,10.0.0.0/8,no-resolve\nGEOSITE,x,REJECT")
        assertEquals(listOf("DOMAIN-SUFFIX,a.test,DIRECT", "IP-CIDR,10.0.0.0/8,DIRECT,no-resolve", "GEOSITE,x,REJECT"), Routes.mihomo(listOf(r)).lines())
        assertTrue(r.aims)
        assertEquals(false, r.copy(text = "GEOSITE,x,REJECT").aims)
    }

    @Test fun serversGetTagsAndSurviveSaving() {
        val to = listOf(server, Selection("sub", "Финляндия"))
        val s = Settings(routes = listOf(work.copy(action = RuleAction.Server, servers = to, except = What.of(Part.Site, "a.com"), scope = listOf(Selection("sub", "")))))
        assertEquals(mapOf(to to "rynet-app0"), Routes.servers(s.routes))
        assertTrue("DOMAIN-SUFFIX,slack.com,rynet-app0" in s.effectiveRules().lines())
        assertEquals(s.routes, again(s).routes)
    }

    @Test fun oldRulesBecomeRoutesWithStableIds() {
        val o = Settings().toJson().put(
            "rules",
            JSONArray()
                .put(JSONObject().put("kind", "domain").put("value", "youtube.com").put("action", "proxy"))
                .put(JSONObject().put("kind", "domain").put("value", "geosite:ru-blocked").put("action", "proxy"))
                .put(JSONObject().put("kind", "ip").put("value", "192.168.0.0/16").put("action", "direct"))
                .put(JSONObject().put("kind", "app").put("value", "org.telegram.messenger").put("action", "server").put("sub", "sub").put("profile", "Германия"))
        ).put("userRules", "GEOSITE,x,REJECT")
        val s = Settings.fromJson(o)
        assertEquals(listOf("old0", "old1", "old2", "oldtext"), s.routes.map { it.id })
        assertEquals(listOf(0, 18, 4, 17), s.routes.map { it.icon })
        assertEquals(
            listOf("GEOSITE,ru-blocked,PROXY", "DOMAIN-SUFFIX,youtube.com,PROXY", "IP-CIDR,192.168.0.0/16,DIRECT,no-resolve", "PROCESS-NAME,org.telegram.messenger,rynet-app0", "GEOSITE,x,REJECT"),
            s.effectiveRules().lines()
        )
        assertEquals(s.routes, Settings.fromJson(o).routes)
        assertEquals(s.routes, again(s).routes)
    }

    @Test fun oldSetsKeepTheirPlaceAfterSingleRules() {
        val set = JSONObject().put("id", "s").put("name", "Набор").put("action", "direct").put("domains", JSONArray(listOf("vk.com"))).put("enabled", true)
        val o = Settings().toJson().put("rules", JSONArray().put(JSONObject().put("kind", "domain").put("value", "x.com").put("action", "proxy"))).put("sets", JSONArray().put(set))
        assertEquals(listOf("DOMAIN-SUFFIX,x.com,PROXY", "DOMAIN-SUFFIX,vk.com,DIRECT"), Settings.fromJson(o).effectiveRules().lines())
    }

    @Test fun appsNamedInRulesAreKnownToTheService() {
        val s = Settings(routes = listOf(Route("a", action = RuleAction.Direct, what = What.of(Part.App, "com.google.android.gms"), except = What.of(Part.App, "x.y")), Route("b", text = "process-name, z.w ,DIRECT"), Route("c", what = What.of(Part.App, "off.app"), enabled = false)))
        assertEquals(setOf("com.google.android.gms", "x.y", "z.w"), s.ruledApps())
    }

    @Test fun oldModesMigrate() {
        fun mode(vararg v: Pair<String, Any>) = Settings.fromJson(v.fold(JSONObject()) { o, (k, x) -> o.put(k, x) }).let { it.routing to it.effectiveRules() }
        assertEquals(RoutingMode.Direct to "GEOSITE,x,REJECT", mode("routingMode" to "custom", "rest" to "direct", "userRules" to "GEOSITE,x,REJECT"))
        assertEquals(RoutingMode.Direct to "GEOSITE,x,PROXY", mode("routingMode" to "smart", "userRules" to "GEOSITE,x,PROXY\nMATCH,DIRECT"))
        assertEquals(RoutingMode.Global to "", mode("routingMode" to "custom"))
        assertEquals(RoutingMode.Subscription to "", mode())
    }

    @Test fun narrowRoutesGoOnTopAndBroadOnesToTheEnd() {
        val site = Route("site", what = What.of(Part.Site, "a.com"))
        val list = Route("list", what = What.of(Part.Category, "category-ru"))
        assertEquals(listOf("site", "a1"), Routes.put(listOf(work.copy(what = site.what)), site).map { it.id })
        assertEquals(listOf("site", "list"), Routes.put(listOf(site), list).map { it.id })
        assertEquals(listOf("site", "list"), Routes.put(listOf(site, list), site.copy(name = "x")).map { it.id })
    }

    @Test fun appsOnlyModeKeepsRoutingForProxiedApps() {
        val s = Settings(
            routes = listOf(
                Route("a", what = What.of(Part.App, "com.android.chrome", "org.telegram.messenger")),
                Route("b", action = RuleAction.Block, what = What.of(Part.App, "com.ads")),
                Route("c", action = RuleAction.Direct, what = What.of(Part.Site, "ya.ru"))
            ),
            vpnAppsOnly = true
        )
        assertEquals(listOf("PROCESS-NAME,com.ads,REJECT", "DOMAIN-SUFFIX,ya.ru,DIRECT"), s.effectiveRules().lines())
        assertEquals(listOf("com.ads", "com.android.chrome", "org.telegram.messenger"), s.vpnOnlyApps())
        assertTrue("PROCESS-NAME,com.android.chrome,PROXY" in s.copy(vpnAppsOnly = false).effectiveRules().lines())
    }

    @Test fun directAppsLeaveTheVpnUnlessTheRouteHasExceptions() {
        val s = Settings(
            routes = listOf(
                Route("a", action = RuleAction.Direct, what = What.of(Part.App, "com.first")),
                Route("b", what = What.of(Part.Site, "example.com")),
                Route("c", action = RuleAction.Direct, what = What.of(Part.App, "com.later")),
                Route("d", action = RuleAction.Direct, what = What.of(Part.App, "com.partly"), except = What.of(Part.Site, "bank.com")),
                Route("e", what = What.of(Part.App, "com.inside")),
                Route("f", action = RuleAction.Direct, what = What.of(Part.App, "com.inside"))
            )
        )
        assertEquals(setOf("com.first", "com.later"), s.directApps())
    }

    @Test fun routesAndTheRestFollowTheSubscription() {
        val here = Route("here", what = What.of(Part.Site, "a.com"), scope = listOf(Selection("one", "")))
        val exact = Route("exact", what = What.of(Part.Site, "b.com"), scope = listOf(Selection("two", "A")))
        val s = Settings(routing = RoutingMode.Smart, routingFor = mapOf("two" to RoutingMode.Direct), routes = listOf(here, exact))
        assertEquals(RoutingMode.Smart to listOf("here"), s.on(Selection("one", "x")).let { it.routing to it.routes.map { r -> r.id } })
        assertEquals(RoutingMode.Direct to listOf("exact"), s.on(Selection("two", "A")).let { it.routing to it.routes.map { r -> r.id } })
        assertEquals(emptyList<String>(), s.on(Selection("two", "B")).routes.map { it.id })
        assertEquals(s, again(s))
        val left = s.onlySubs(setOf("two"))
        assertEquals(listOf(false, true), left.routes.map { it.enabled })
    }

    @Test fun linkCarriesEverythingButServersScopeAndId() {
        val from = work.copy(action = RuleAction.Server, servers = listOf(server), scope = listOf(server), except = What.of(Part.Word, "test"), text = "GEOSITE,x,REJECT")
        val back = Routes.parse(Routes.link(from))!!
        assertEquals(from.copy(id = back.id, action = RuleAction.Proxy, servers = emptyList(), scope = emptyList()), back)
        assertTrue(back.id != work.id)
    }

    @Test fun bigLinkSplitsIntoQrPartsAndComesBackInAnyOrder() {
        val big = work.copy(what = What.of(Part.Site, *(1..800).map { "site$it.example${it % 7}.com" }.toTypedArray()))
        val link = Routes.link(big)
        val parts = Routes.parts(link)
        assertTrue(parts.size > 5 && parts.all { Routes.isPart(it) && it.length < 460 })
        assertNull(Routes.parse(parts.first()))
        val a = Routes.Assembler()
        val got = (parts.indices.reversed() + 0).firstNotNullOfOrNull { a.add(parts[it]) }
        assertEquals(link, got)
        assertEquals(big.what, Routes.parse(got!!)!!.what)
    }

    @Test fun partsOfAnotherRouteRestartTheAssembly() {
        fun parts(end: String) = Routes.parts(Routes.link(work.copy(what = What.of(Part.Site, *(1..300).map { "a$it.$end" }.toTypedArray()))))
        val one = parts("com")
        val two = parts("org")
        val a = Routes.Assembler()
        a.add(one[0])
        assertNull(two.dropLast(1).firstNotNullOfOrNull { a.add(it) })
        assertEquals(two.size - 1, a.count)
    }

    @Test fun brokenLinksAndJunkEntriesAreDropped() {
        assertNull(Routes.parse("rynet://set/!!!"))
        assertNull(Routes.parse("https://example.com/set"))
        assertNull(Routes.parse(""))
        val o = JSONObject().put("action", "direct").put("domains", JSONArray(listOf("https://YouTube.com/watch", "not a domain"))).put("apps", JSONArray(listOf("bad pkg")))
            .put("ips", JSONArray(listOf("999.1.1.1", "geoip:RU"))).put("geosite", JSONArray(listOf("geosite:GitHub", "x y"))).put("ports", JSONArray(listOf("99999", "80")))
        assertEquals(
            listOf(Piece(Part.Category, "github"), Piece(Part.Site, "youtube.com"), Piece(Part.Net, "geoip:ru"), Piece(Part.Port, "80")),
            Routes.fromJson(JSONArray().put(o)).single().what.pieces
        )
    }

    @Test fun trafficIsGroupedByAppOrSite() {
        val rows = Traffic.parse(
            """[{"app":"org.telegram.messenger","host":"a.t.me","to":"proxy","bytes":100,"count":1,"ago":70,"live":false},
            {"app":"org.telegram.messenger","host":"b.t.me","to":"proxy","bytes":50,"count":2,"ago":3,"live":true},
            {"app":"com.browser","host":"www.ya.ru","to":"direct","bytes":900,"count":1,"ago":500,"live":false},
            {"app":"","host":"x.com","to":"block","bytes":0,"count":1,"ago":1,"live":false}]"""
        )
        val all = Traffic.group(rows, setOf("com.browser"))
        assertEquals(listOf("org.telegram.messenger|", "|x.com", "com.browser|ya.ru"), all.map { "${it.app}|${it.host}" })
        assertEquals(Triple(150L, 3, true), all[0].let { Triple(it.bytes, it.count, it.live) })
        assertEquals(listOf(Piece(Part.App, "org.telegram.messenger"), Piece(Part.Site, "x.com"), Piece(Part.Site, "ya.ru")), all.map { it.piece })
    }
}
