package dev.yzewe.rynet.data

import android.content.Context
import android.net.Uri
import androidx.annotation.StringRes
import dev.yzewe.rynet.Lang
import dev.yzewe.rynet.R
import dev.yzewe.rynet.core.Native
import java.net.HttpURLConnection
import java.net.URL
import java.util.Base64
import org.json.JSONArray
import org.json.JSONObject

internal inline fun <T> withDeadline(conn: HttpURLConnection, ms: Long, block: (Deadline) -> T): T {
    val d = Deadline(System.nanoTime() + ms * 1_000_000)
    val timer = Deadline.timer.schedule({
        d.cut = true
        runCatching { conn.disconnect() }
    }, ms, java.util.concurrent.TimeUnit.MILLISECONDS)
    try {
        return block(d)
    } catch (e: java.io.IOException) {
        if (d.cut || d.passed()) throw d.late(e)
        throw e
    } finally {
        timer.cancel(false)
    }
}

internal class Deadline(private val until: Long) {
    @Volatile var cut = false

    fun passed() = System.nanoTime() - until > 0

    fun late(cause: Throwable? = null): java.io.IOException = java.net.SocketTimeoutException("The server did not answer in time").apply { initCause(cause) }

    fun wrap(input: java.io.InputStream): java.io.InputStream = object : java.io.FilterInputStream(input) {
        override fun read(): Int {
            if (passed()) throw late()
            return super.read()
        }

        override fun read(b: ByteArray, off: Int, len: Int): Int {
            if (passed()) throw late()
            return super.read(b, off, len)
        }
    }

    companion object {
        val timer: java.util.concurrent.ScheduledExecutorService =
            java.util.concurrent.Executors.newSingleThreadScheduledExecutor { r -> Thread(r, "rynet-http-deadline").apply { isDaemon = true } }
    }
}

data class SubInfo(
    val url: String,
    val title: String?,
    val download: Long,
    val upload: Long,
    val total: Long,
    val expire: Long,
    val updatedAt: Long,
    val updateIntervalHours: Int?,
    val announce: String? = null,
    val supportUrl: String? = null,
    val webPage: String? = null,
    val routing: String? = null
)

enum class Group(@StringRes val title: Int) {
    Auto(R.string.servers_group_auto),
    Main(R.string.servers_group_main),
    Reserve(R.string.servers_group_reserve),
    Games(R.string.servers_group_games),
    Whitelist(R.string.servers_group_whitelist),
    Cascade(R.string.servers_group_cascade)
    ;
}

data class Profile(
    val remarks: String,
    val name: String,
    val flag: String,
    val group: Group,
    val kind: String,
    val supported: Boolean,
    val hosts: List<String>,
    val description: String? = null,
    val placeholder: Boolean = false,
    val server: String? = null,
    val reason: String? = null,
    val link: String? = null,
    val sni: String? = null,
    val fingerprint: String? = null,
    val members: List<Profile> = emptyList()
) {
    val membersKey: String get() = remarks + MEMBER_SEP

    companion object {
        const val MEMBER_SEP = '\u001f'

        fun parentOf(remarks: String): String? = remarks.substringBefore(MEMBER_SEP, "").ifEmpty { null }
    }
}

fun List<Profile>.byRemarks(remarks: String?): Profile? = remarks?.let { r -> firstOrNull { it.remarks == r } ?: asSequence().flatMap { it.members }.firstOrNull { it.remarks == r } }

fun List<Profile>.pinnedBy(pinned: List<String>): List<Profile> = pinned.mapNotNull { r ->
    firstOrNull { it.remarks == r } ?: Profile.parentOf(r)?.let { parent ->
        firstOrNull { it.remarks == parent }?.let { b -> b.members.firstOrNull { it.remarks == r }?.let { m -> m.copy(name = "${b.name} [${m.name}]") } }
    }
}

data class Section(val title: String, val items: List<Profile>, val note: String? = null)

object Subscription {
    private const val HAPP_AGENT = "Happ/4.3.0"
    private const val MAX_BODY = 32 shl 20
    private const val FETCH_MS = 40_000L

    private fun readLimited(ctx: Context, stream: java.io.InputStream, limit: Int): ByteArray = stream.use { input ->
        val out = java.io.ByteArrayOutputStream()
        val buf = ByteArray(64 * 1024)
        while (true) {
            val n = input.read(buf)
            if (n < 0) break
            out.write(buf, 0, n)
            if (out.size() > limit) error(ctx.getString(R.string.servers_sub_too_large))
        }
        out.toByteArray()
    }

    private fun appVersion(ctx: Context): String = runCatching { ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName }.getOrNull() ?: "0"

    fun download(ctx: Context, url: String): Pair<SubInfo, String> = Plugins.idOf(url)?.let { id ->
        val r = Plugins.servers(id)
        SubInfo(url, r.title, 0, 0, 0, r.expire, System.currentTimeMillis(), 24) to r.links
    } ?: try {
        try {
            download(ctx, url, null)
        } catch (e: Exception) {
            val retry = e is java.io.IOException || (e is HttpStatus && (e.code in RETRY_CODES || e.code in 500..599))
            if (!retry || !url.trim().startsWith("https://", ignoreCase = true)) throw e
            val direct = directNetwork(ctx) ?: throw e
            runCatching { download(ctx, url, direct) }.getOrElse { throw e }
        }
    } catch (e: Exception) {
        throw readable(ctx, e)
    }

    class NeedHwid(message: String) : IllegalStateException(message)

    class NotSubscription(val clash: Boolean) : IllegalStateException(if (clash) "Clash subscriptions are not supported" else "Doesn't look like a subscription: no xray configs or links")

    private fun readable(ctx: Context, e: Exception): Exception = when {
        e is NotSubscription -> IllegalStateException(ctx.getString(if (e.clash) R.string.servers_sub_clash else R.string.servers_sub_not_subscription), e)

        e is NeedHwid || e !is java.io.IOException && e !is HttpStatus -> e

        e is HttpStatus -> IllegalStateException(
            when (e.code) {
                401, 403 -> ctx.getString(R.string.servers_sub_refused)
                404, 410 -> ctx.getString(R.string.servers_sub_link_not_found)
                429 -> ctx.getString(R.string.servers_sub_too_many_requests)
                in 500..599 -> ctx.getString(R.string.servers_sub_site_down, e.code)
                else -> e.message
            },
            e
        )

        e is java.net.UnknownHostException -> java.io.IOException(ctx.getString(R.string.servers_sub_host_not_found), e)

        e is java.net.SocketTimeoutException || e.cause is java.net.SocketTimeoutException ->
            java.io.IOException(ctx.getString(R.string.servers_sub_timeout), e)

        e is java.net.ConnectException || e is java.net.NoRouteToHostException ->
            java.io.IOException(ctx.getString(R.string.servers_sub_not_responding), e)

        e is javax.net.ssl.SSLException -> java.io.IOException(ctx.getString(R.string.servers_sub_ssl), e)

        else -> java.io.IOException(ctx.getString(R.string.servers_sub_download_failed), e)
    }

    private val RETRY_CODES = setOf(403, 429, 451)

    private class HttpStatus(val code: Int, message: String) : IllegalStateException(message)

    private fun directNetwork(ctx: Context): android.net.Network? {
        val cm = ctx.getSystemService(android.net.ConnectivityManager::class.java) ?: return null
        val active = cm.activeNetwork ?: return null
        if (cm.getNetworkCapabilities(active)?.hasTransport(android.net.NetworkCapabilities.TRANSPORT_VPN) != true) return null
        @Suppress("DEPRECATION")
        val physical = cm.allNetworks.mapNotNull { n ->
            cm.getNetworkCapabilities(n)?.takeIf {
                it.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_INTERNET) && !it.hasTransport(android.net.NetworkCapabilities.TRANSPORT_VPN)
            }?.let { n to it }
        }
        return (physical.firstOrNull { it.second.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_VALIDATED) } ?: physical.firstOrNull())?.first
    }

    private fun download(ctx: Context, url: String, network: android.net.Network?): Pair<SubInfo, String> {
        val client = Settings.load(ctx).subClient
        return try {
            fetch(ctx, url, if (client == SubClient.Happ) HAPP_AGENT else "ryNet/${appVersion(ctx)} (Android ${android.os.Build.VERSION.RELEASE})", network)
        } catch (e: OnlyStubs) {
            if (client != SubClient.RyNet) throw e.final()
            try {
                fetch(ctx, url, HAPP_AGENT, network)
            } catch (e2: OnlyStubs) {
                throw e2.final()
            }
        }
    }

    private class OnlyStubs(message: String, val hwid: Exception? = null) : Exception(message) {
        fun final(): Exception = hwid ?: IllegalStateException(message)
    }

    private fun hwidCleartext(ctx: Context) = IllegalStateException(ctx.getString(R.string.servers_sub_hwid_cleartext))

    private fun fetch(ctx: Context, url: String, agent: String, network: android.net.Network? = null, origin: String = url, hops: Int = 0): Pair<SubInfo, String> {
        val u = URL(url.trim())
        val conn = (network?.openConnection(u) ?: u.openConnection()) as HttpURLConnection
        conn.connectTimeout = 15_000
        conn.readTimeout = 20_000
        conn.setRequestProperty("User-Agent", agent)
        conn.setRequestProperty("Accept", "application/json, text/plain, */*")
        Hwid.apply(ctx, conn)
        val withheld = Hwid.cleartext(u) && Settings.load(ctx).sendHwid
        fun hwidError(): Exception = if (withheld) hwidCleartext(ctx) else NeedHwid(ctx.getString(R.string.servers_sub_need_hwid))
        try {
            return withDeadline(conn, FETCH_MS) { d ->
                val code = conn.responseCode
                val needHwid = conn.getHeaderField("x-hwid-not-supported") != null
                if (conn.getHeaderField("x-hwid-max-devices-reached") != null || (conn.getHeaderField("x-hwid-limit") != null && !needHwid && code != 200)) {
                    error(ctx.getString(R.string.servers_sub_device_limit))
                }
                val next = conn.getHeaderField("Location")?.takeIf { code in 300..399 && hops < 5 }?.let { runCatching { URL(u, it).toString() }.getOrNull() }
                if (next != null) return@withDeadline fetch(ctx, next, agent, network, origin, hops + 1)
                if (code != 200) throw HttpStatus(code, ctx.getString(R.string.servers_sub_http_status, code))
                val text = readLimited(ctx, d.wrap(conn.inputStream), MAX_BODY).decodeToString()
                val profiles = runCatching { parse(text) }.getOrElse { if (needHwid) throw hwidError() else throw it }
                if (profiles.isEmpty()) {
                    if (needHwid) throw hwidError()
                    error(ctx.getString(R.string.servers_sub_no_servers))
                }
                if (profiles.all { it.placeholder }) {
                    throw OnlyStubs(
                        ctx.getString(R.string.servers_sub_only_stubs, profiles.joinToString(" ") { it.remarks }.take(160)),
                        hwid = if (needHwid) hwidError() else null
                    )
                }
                parseHeaders(origin.trim(), conn, text) to text
            }
        } finally {
            conn.disconnect()
        }
    }

    private class Parsed(val length: Int, val hash: Int, val ru: Boolean, val profiles: List<Profile>)

    @Volatile private var lastParsed: Parsed? = null

    fun parse(text: String): List<Profile> {
        val ru = Lang.ru
        lastParsed?.takeIf { it.length == text.length && it.ru == ru && it.hash == text.hashCode() }?.let { return it.profiles }
        return parseNow(text).also { lastParsed = Parsed(text.length, text.hashCode(), ru, it) }
    }

    private fun parseNow(text: String): List<Profile> {
        Native.syncLanguage()
        val arr = runCatching { JSONArray(Native.describe(text)) }
            .getOrElse { e ->
                throw NotSubscription("clash" in e.message.orEmpty())
            }
        return (0 until arr.length()).map { profile(arr.getJSONObject(it)) }
    }

    private fun profile(o: JSONObject): Profile {
        val remarks = o.optString("remarks")
        val (flag, full) = splitFlag(remarks)
        val name = full.replace(Regex("\\s*\\[(Резерв|Для игр|Каскад)]"), "").trim().ifEmpty { remarks.trim() }
        val group = when {
            remarks.contains("Автовыбор") -> Group.Auto
            remarks.contains("Для игр") -> Group.Games
            remarks.contains("Белые списки") -> Group.Whitelist
            remarks.contains("Каскад") -> Group.Cascade
            remarks.contains("Резерв") -> Group.Reserve
            else -> Group.Main
        }
        val hosts = o.optJSONArray("hosts")?.let { a -> (0 until a.length()).map { a.getString(it) } } ?: emptyList()
        return Profile(
            remarks = remarks,
            name = name,
            flag = flag,
            group = group,
            kind = o.optString("kind"),
            supported = o.optBoolean("supported"),
            hosts = hosts,
            description = o.optString("description").takeIf { !o.isNull("description") && it.isNotBlank() },
            placeholder = o.optBoolean("placeholder"),
            server = o.optString("server").takeIf { !o.isNull("server") && it.isNotBlank() },
            reason = o.optString("reason").takeIf { !o.isNull("reason") && it.isNotBlank() },
            link = o.optString("link").takeIf { !o.isNull("link") && it.isNotBlank() },
            sni = o.optString("sni").takeIf { !o.isNull("sni") && it.isNotBlank() },
            fingerprint = o.optString("fp").takeIf { !o.isNull("fp") && it.isNotBlank() }
        ).let { p -> p.copy(members = members(o, p)) }
    }

    private fun members(o: JSONObject, parent: Profile): List<Profile> {
        val a = o.optJSONArray("members") ?: return emptyList()
        return (0 until a.length()).map { i ->
            val m = a.getJSONObject(i)
            val tag = m.optString("tag")
            val (flag, name) = splitFlag(tag)
            Profile(
                remarks = m.optString("name"),
                name = name.ifEmpty { tag },
                flag = flag.ifEmpty { parent.flag },
                group = parent.group,
                kind = m.optString("kind"),
                supported = m.optBoolean("supported"),
                hosts = parent.hosts,
                server = m.optString("server").takeIf { !m.isNull("server") && it.isNotBlank() },
                reason = m.optString("reason").takeIf { !m.isNull("reason") && it.isNotBlank() },
                link = m.optString("link").takeIf { !m.isNull("link") && it.isNotBlank() },
                sni = m.optString("sni").takeIf { !m.isNull("sni") && it.isNotBlank() },
                fingerprint = m.optString("fp").takeIf { !m.isNull("fp") && it.isNotBlank() }
            )
        }
    }

    fun split(profiles: List<Profile>): List<Profile> = profiles.flatMap { p ->
        if (p.members.isEmpty()) listOf(p) else p.members.map { m -> m.copy(name = "${p.name} [${m.name}]") }
    }

    fun dedupe(profiles: List<Profile>): List<Profile> {
        val uniform = profiles.groupBy { Profile.parentOf(it.remarks) }
            .filterKeys { it != null }
            .filterValues { g -> g.size > 1 && g.map { it.flag }.distinct().size == 1 }
            .keys
        fun score(p: Profile): Int {
            val parent = Profile.parentOf(p.remarks)
            val own = p.remarks.substringAfter(Profile.MEMBER_SEP)
            return (if (p.flag.isNotEmpty()) 8 else 0) +
                (if (parent !in uniform) 4 else 0) +
                (if (!generic(own) && !generic(p.name)) 2 else 0) +
                (if (parent == null) 1 else 0)
        }
        val keep = HashMap<String, Int>()
        profiles.forEachIndexed { i, p ->
            val k = sameKey(p) ?: return@forEachIndexed
            val was = keep[k]
            if (was == null || score(p) > score(profiles[was])) keep[k] = i
        }
        return profiles.filterIndexed { i, p -> sameKey(p)?.let { keep[it] == i } ?: true }
    }

    private val GENERIC = Regex("^\\[?\\s*(proxy|auto|balancer|outbound|out|select|server)([-_ ]*\\d+)?\\s*]?$", RegexOption.IGNORE_CASE)

    private fun generic(name: String): Boolean = name.isBlank() || GENERIC.matches(name.trim())

    internal fun sameKey(p: Profile): String? {
        if (p.placeholder) return null
        if (p.members.isNotEmpty()) return p.members.map { sameKey(it) ?: return null }.sorted().joinToString("\n", "balancer:")
        val link = p.link ?: return null
        if (link.startsWith("vmess://", ignoreCase = true)) {
            val o = decodeB64(link.substring(8).substringBefore('#'))?.let { runCatching { JSONObject(it) }.getOrNull() }
            if (o != null) {
                o.remove("ps")
                return "vmess://" + o.keys().asSequence().sorted().joinToString("&") { "$it=${o.opt(it)}" }
            }
        }
        return link.substringBefore('#')
    }

    fun sections(profiles: List<Profile>, title: (Group) -> String = { it.name }): List<Section> {
        if (profiles.none { it.placeholder }) {
            return profiles.groupBy { it.group }.toSortedMap(compareBy { it.ordinal }).entries
                .mapIndexed { i, (g, items) -> Section(if (i == 0 && items.size == 1 && items[0].name == title(g)) "" else title(g), items) }
        }
        val out = mutableListOf<Section>()
        var head: Profile? = null
        var items = mutableListOf<Profile>()
        fun flush() {
            if (items.isNotEmpty() || head != null) out += Section(head?.let { cleanTitle(it.remarks) }.orEmpty(), items, head?.description)
        }
        for (p in profiles) {
            if (p.placeholder) {
                flush()
                head = p
                items = mutableListOf()
            } else {
                items += p
            }
        }
        flush()
        return out
    }

    private fun cleanTitle(s: String): String {
        val (_, rest) = splitFlag(s.trim())
        return rest.trim().trim('━', '─', '—', '-', '=', '⬇', '️', '↓', ' ').trim()
    }

    fun splitName(s: String): Pair<String, String> = splitFlag(s)

    private fun splitFlag(s: String): Pair<String, String> {
        val t = s.trim()
        val cps = t.codePoints().toArray()
        if (cps.size >= 2 && cps[0] in 0x1F1E6..0x1F1FF && cps[1] in 0x1F1E6..0x1F1FF) {
            val flag = String(cps, 0, 2)
            return flag to String(cps, 2, cps.size - 2).trim()
        }
        return "" to t
    }

    private fun b64(t: String?): String? = t?.let {
        if (it.startsWith("base64:")) {
            decodeB64(it.removePrefix("base64:").trim())
        } else {
            it
        }
    }?.trim()?.ifEmpty { null }

    private fun decodeB64(s: String): String? {
        val t = s.replace('-', '+').replace('_', '/').trimEnd('=')
        return runCatching { String(Base64.getDecoder().decode(t + "=".repeat((4 - t.length % 4) % 4))) }.getOrNull()
    }

    private fun bodyHeaders(text: String): Map<String, String> = text.lineSequence()
        .map { it.trim() }
        .takeWhile { it.isEmpty() || it.startsWith("#") }
        .mapNotNull { l -> l.removePrefix("#").split(':', limit = 2).takeIf { it.size == 2 }?.let { it[0].trim().lowercase() to it[1].trim() } }
        .toMap()

    internal fun happRouting(link: String?): String? {
        val t = link?.trim()?.takeIf { it.isNotEmpty() } ?: return null
        val at = t.indexOf("://routing/", ignoreCase = true)
        val data = if (at < 0) {
            t
        } else {
            val rest = t.substring(at + 11)
            if (rest.substringBefore('/').substringBefore('?').lowercase() !in setOf("add", "onadd")) return null
            rest.substringAfter("?data=", "").ifEmpty { rest.substringAfter('/', "") }.let { Uri.decode(it) }
        }
        return decodeB64(data.trim())?.let { runCatching { JSONObject(it).toString() }.getOrNull() }
    }

    private val ROUTING_LINE = Regex("^[a-z0-9+.-]*://routing/", RegexOption.IGNORE_CASE)

    internal fun migrated(url: String, newUrl: String?, newDomain: String?): String {
        newUrl?.trim()?.takeIf { it.startsWith("https://") || (it.startsWith("http://") && !url.trim().startsWith("https://", ignoreCase = true)) }?.let { return it }
        val d = newDomain?.trim()?.removePrefix("https://")?.removePrefix("http://")?.trimEnd('/')
            ?.takeIf { Regex("^[A-Za-z0-9.-]+(:[0-9]{1,5})?$").matches(it) } ?: return url
        return runCatching {
            val u = java.net.URI(url)
            val host = d.substringBefore(':')
            val port = d.substringAfter(':', "").toIntOrNull() ?: -1
            java.net.URI(u.scheme, u.rawUserInfo, host, port, u.rawPath, u.rawQuery, u.rawFragment).toString()
        }.getOrDefault(url)
    }

    private fun parseHeaders(url: String, conn: HttpURLConnection, text: String): SubInfo {
        val plain = if (text.contains("://") || text.trimStart().startsWith("#")) {
            text
        } else {
            decodeB64(text.filterNot { it.isWhitespace() }) ?: text
        }
        val inBody = bodyHeaders(plain)
        fun h(name: String): String? = conn.getHeaderField(name) ?: inBody[name]
        val routingLink = h("routing") ?: plain.lineSequence().map { it.trim() }.firstOrNull { ROUTING_LINE.containsMatchIn(it) }
        val ui = h("subscription-userinfo").orEmpty().split(';')
            .mapNotNull { kv -> kv.split('=', limit = 2).takeIf { it.size == 2 }?.let { it[0].trim() to (it[1].trim().toLongOrNull() ?: 0L) } }
            .toMap()
        return SubInfo(
            url = migrated(url, h("new-url"), h("new-domain")),
            title = b64(h("profile-title")),
            download = ui["download"] ?: 0,
            upload = ui["upload"] ?: 0,
            total = ui["total"] ?: 0,
            expire = ui["expire"] ?: 0,
            updatedAt = System.currentTimeMillis(),
            updateIntervalHours = h("profile-update-interval")?.trim()?.toIntOrNull(),
            announce = b64(h("announce")),
            supportUrl = h("support-url")?.trim()?.takeIf { it.startsWith("https://") || it.startsWith("http://") },
            webPage = h("profile-web-page-url")?.trim()?.takeIf { it.startsWith("https://") || it.startsWith("http://") },
            routing = happRouting(routingLink)
        )
    }

    fun toJson(i: SubInfo): JSONObject = JSONObject()
        .put("url", i.url).put("title", i.title).put("download", i.download).put("upload", i.upload)
        .put("total", i.total).put("expire", i.expire).put("updatedAt", i.updatedAt)
        .put("updateIntervalHours", i.updateIntervalHours).put("announce", i.announce).put("supportUrl", i.supportUrl)
        .put("webPage", i.webPage).put("routing", i.routing)

    fun fromJson(o: JSONObject) = SubInfo(
        url = o.getString("url"),
        title = o.optString("title").ifEmpty { null },
        download = o.optLong("download"),
        upload = o.optLong("upload"),
        total = o.optLong("total"),
        expire = o.optLong("expire"),
        updatedAt = o.optLong("updatedAt"),
        updateIntervalHours = if (o.has("updateIntervalHours") && !o.isNull("updateIntervalHours")) o.optInt("updateIntervalHours") else null,
        announce = o.optString("announce").takeIf { !o.isNull("announce") && it.isNotBlank() },
        supportUrl = o.optString("supportUrl").takeIf { !o.isNull("supportUrl") && it.isNotBlank() },
        webPage = o.optString("webPage").takeIf { !o.isNull("webPage") && it.isNotBlank() },
        routing = o.optString("routing").takeIf { !o.isNull("routing") && it.isNotBlank() }
    )
}
