package dev.yzewe.rynet.data

import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class SubscriptionDedupeTest {
    private fun p(remarks: String, name: String, flag: String, link: String, members: List<Profile> = emptyList()) =
        Profile(remarks, name, flag, Group.Main, "REALITY", true, emptyList(), link = link, members = members)

    @Test
    fun ignoresNamesAndPrefersFlaggedServer() {
        val bare = p("proxy", "proxy", "", "vless://a@h1:443?security=reality#proxy")
        val named = p("🇫🇷 Франция", "Франция", "🇫🇷", "vless://a@h1:443?security=reality#%F0%9F%87%AB%F0%9F%87%B7")
        val other = p("🇩🇪 Германия", "Германия", "🇩🇪", "vless://b@h2:443?security=reality#de")
        assertEquals(listOf("Франция", "Германия"), Subscription.dedupe(listOf(bare, named, other)).map { it.name })
    }

    @Test
    fun hidesBalancerMembersThatShareOneFlag() {
        val auto = (1..3).map { p("Авто\u001fproxy-$it", "Авто [proxy-$it]", "🇰🇵", "vless://u$it@h$it:443#proxy-$it") }
        val solo = listOf("🇫🇮" to "Финляндия", "🇳🇱" to "Нидерланды", "🇱🇻" to "Латвия")
            .mapIndexed { i, (f, n) -> p("$f $n", n, f, "vless://u${i + 1}@h${i + 1}:443#$n") }
        assertEquals(listOf("Финляндия", "Нидерланды", "Латвия"), Subscription.dedupe(auto + solo).map { it.name })
    }

    @Test
    fun vmessIgnoresPsAndKeepsFirstOnTie() {
        fun vmess(ps: String) = "vmess://" + java.util.Base64.getEncoder()
            .encodeToString("""{"v":"2","ps":"$ps","add":"h","port":"443","id":"x"}""".toByteArray())
        val a = p("🇫🇷 A", "A", "🇫🇷", vmess("A"))
        val b = p("🇫🇷 B", "B", "🇫🇷", vmess("B"))
        assertEquals(listOf("A"), Subscription.dedupe(listOf(a, b)).map { it.name })
    }

    @Test
    fun serversWithoutLinkStay() {
        val a = Profile("🇫🇷 A", "A", "🇫🇷", Group.Main, "REALITY", true, emptyList(), server = "h1:443")
        val b = Profile("🇫🇷 B", "B", "🇫🇷", Group.Main, "REALITY", true, emptyList(), server = "h1:443")
        assertEquals(2, Subscription.dedupe(listOf(a, b)).size)
    }

    @Test
    fun differentServersStay() {
        val a = p("🇫🇷 A", "A", "🇫🇷", "vless://a@h1:443#A")
        val b = p("🇫🇷 B", "B", "🇫🇷", "vless://a@h2:443#B")
        assertEquals(2, Subscription.dedupe(listOf(a, b)).size)
    }
}
