package dev.yzewe.rynet.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class RuleCoverTest {
    private val smart = ModeRules.fromXray(ModeRules.FALLBACK).map(::CoverSource)

    @Test fun smartListIsParsedFromTheCoreJson() {
        val e = smart.map { it.entry }
        assertTrue(ModeEntry(ModeEntry.Kind.GeoSite, "category-ru", RuleAction.Direct) in e)
        assertTrue(ModeEntry(ModeEntry.Kind.GeoIp, "ru", RuleAction.Direct) in e)
        assertTrue(ModeEntry(ModeEntry.Kind.GeoIp, "private", RuleAction.Direct) in e)
        assertTrue(ModeEntry(ModeEntry.Kind.Suffix, "xn--p1ai", RuleAction.Direct) in e)
        assertTrue(ModeEntry(ModeEntry.Kind.Protocol, "bittorrent", RuleAction.Direct) in e)
        assertEquals(9, ModeRules.privateNets().size)
    }

    @Test fun sourcesFollowTheRestAndSkipDisabledRoutes() {
        val on = Route("a", action = RuleAction.Block, what = What.of(listOf(Piece(Part.Net, "1.2.3.0/24"), Piece(Part.Category, "x"), Piece(Part.Net, "geoip:telegram"))), except = What.of(Part.Site, "keep.com"))
        val off = Route("b", enabled = false, what = What.of(Part.Site, "y.com"))
        val own = RuleCover.of(listOf(on, off))
        assertEquals(setOf(ModeEntry.Kind.Cidr to "1.2.3.0/24", ModeEntry.Kind.GeoSite to "x", ModeEntry.Kind.GeoIp to "telegram"), own.map { it.entry.kind to it.entry.value }.toSet())
        assertTrue(own.all { it.route == on && it.entry.action == RuleAction.Block && it.not == listOf(ModeEntry(ModeEntry.Kind.Suffix, "keep.com", RuleAction.Block)) })
        assertEquals(smart.map { it.entry }, RuleCover.of(RoutingMode.Smart, null).map { it.entry })
        assertEquals(emptyList<CoverSource>(), RuleCover.of(RoutingMode.Global, null))
        assertEquals(RuleAction.Direct, RuleCover.rest(RoutingMode.Direct, null))
    }

    @Test fun ownTextCountsAsPartOfTheRoute() {
        val r = Route("t", action = RuleAction.Direct, text = "DOMAIN-SUFFIX,a.test\nGEOSITE,x,REJECT\nPROCESS-NAME,org.app,PROXY")
        assertEquals(listOf(RuleAction.Direct, RuleAction.Block, RuleAction.Proxy), RuleCover.of(listOf(r)).map { it.entry.action })
    }

    @Test fun subscriptionRulesCountInTheSubscriptionMode() {
        val rules = SubscriptionRules.parse("""{"DirectSites":["domain:video.example","geosite:x"],"DirectIp":["geoip:ru"]}""")!!
        val view = SubscriptionView("S", ModeRules.subscription(rules), rules.rest)
        assertEquals(view.entries, RuleCover.of(RoutingMode.Subscription, view).map { it.entry })
        assertEquals(3, view.entries.size)
        assertEquals(RuleAction.Proxy, RuleCover.rest(RoutingMode.Subscription, view))
    }
}
