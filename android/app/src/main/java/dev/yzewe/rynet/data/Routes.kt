package dev.yzewe.rynet.data

import android.util.Base64
import androidx.annotation.StringRes
import dev.yzewe.rynet.R
import java.io.ByteArrayOutputStream
import java.net.IDN
import java.util.zip.Deflater
import java.util.zip.Inflater
import org.json.JSONArray
import org.json.JSONObject

enum class RuleAction(override val key: String, @StringRes val title: Int, val mihomo: String) : Keyed {
    Proxy("proxy", R.string.routes_to_vpn, "PROXY"),
    Direct("direct", R.string.routes_to_direct, "DIRECT"),
    Block("block", R.string.routes_to_block, "REJECT"),
    Server("server", R.string.routes_to_server, "")
    ;

    companion object : ByKey<RuleAction>({ entries })
}

enum class Part(override val key: String, val read: (String) -> String?) : Keyed {
    Category("geosite", Routes::category),
    App("apps", { it.trim().takeIf(Routes::validPackage) }),
    Site("domains", Routes::domain),
    Word("words", Routes::word),
    Net("ips", Routes::net),
    Port("ports", Routes::port)
    ;

    companion object : ByKey<Part>({ entries })
}

data class Piece(val part: Part, val value: String) {
    val condition: String
        get() = when (part) {
            Part.Category -> "GEOSITE,$value"

            Part.App -> "PROCESS-NAME,$value"

            Part.Site -> "DOMAIN-SUFFIX,$value"

            Part.Word -> "DOMAIN-KEYWORD,$value"

            Part.Net -> when {
                value.startsWith(Routes.GEOIP) -> "GEOIP,${value.removePrefix(Routes.GEOIP)}"
                ':' in value -> "IP-CIDR6,$value"
                else -> "IP-CIDR,$value"
            }

            Part.Port -> "DST-PORT,${value.substringAfter(':')}".let { if (':' in value) "AND,((NETWORK,${value.substringBefore(':')}),($it))" else it }
        }

    fun line(to: String): String = "$condition,$to" + if (part == Part.Net && !value.startsWith(Routes.GEOIP)) ",no-resolve" else ""
}

@ConsistentCopyVisibility
data class What private constructor(val pieces: List<Piece>) {
    val size: Int get() = pieces.size

    fun of(part: Part): List<String> = pieces.filter { it.part == part }.map { it.value }

    operator fun plus(more: List<Piece>): What = of(pieces + more)

    operator fun minus(less: List<Piece>): What = less.toSet().let { gone -> What(pieces.filter { it !in gone }) }

    operator fun contains(all: List<Piece>): Boolean = all.isNotEmpty() && pieces.containsAll(all)

    fun into(o: JSONObject): JSONObject = Part.entries.fold(o) { out, p -> out.put(p.key, JSONArray(of(p))) }

    companion object {
        private const val MAX = 20_000
        val NONE = What(emptyList())

        fun of(pieces: List<Piece>): What = What(pieces.distinct().sortedBy { it.part })

        fun of(part: Part, vararg values: String): What = of(values.map { Piece(part, it) })

        fun read(o: JSONObject?): What = if (o == null) NONE else of(Part.entries.flatMap { p -> o.optJSONArray(p.key).strings().take(MAX).mapNotNull { v -> p.read(v)?.let { Piece(p, it) } } })
    }
}

data class Route(
    val id: String,
    val name: String = "",
    val shape: Int = 0,
    val icon: Int = 0,
    val action: RuleAction = RuleAction.Proxy,
    val servers: List<Selection> = emptyList(),
    val enabled: Boolean = true,
    val what: What = What.NONE,
    val except: What = What.NONE,
    val text: String = "",
    val scope: List<Selection> = emptyList()
) {
    val rows: List<String> get() = Routes.rows(text)
    val empty: Boolean get() = what.size == 0 && rows.isEmpty()

    val aims: Boolean get() = what.size > 0 || rows.any { !Routes.aimed(it) }

    val broad: Boolean get() = what.pieces.any { it.part == Part.Category && it !in SERVICES || it.part == Part.Net && it.value.startsWith(Routes.GEOIP) && it !in SERVICES }

    fun worksFor(sel: Selection): Boolean = scope.isEmpty() || scope.any { it.sub == sel.sub && (it.profile.isEmpty() || it.profile == sel.profile) }

    internal fun lines(server: String?): List<String> {
        val to = if (action == RuleAction.Server) server ?: RuleAction.Proxy.mihomo else action.mihomo
        val own = what.pieces.map { it.line(to) } + rows.map { Routes.aim(it, to) }
        if (own.isEmpty() || except.size == 0 && rows.all { Routes.aimed(Routes.aim(it, to)) }) return own
        val not = except.pieces.joinToString(",") { "(${it.condition})" }
        return listOf("ROUTE,$to" + if (not.isEmpty()) "" else ",($not)") + own + "ROUTE"
    }
}

private val SERVICES = ReadyService.entries.flatMap { it.pieces }.toSet()

object Routes {
    const val GEOSITE = "geosite:"
    const val GEOIP = "geoip:"
    private const val LINK = "rynet://set/"
    private const val MAX_BYTES = 512 * 1024
    const val MAX_NAME = 40
    private val CATEGORY = Regex("^[a-z0-9!@._-]+$")
    private val DOMAIN = Regex("^([a-z0-9]([a-z0-9-]*[a-z0-9])?\\.)*[a-z0-9]([a-z0-9-]*[a-z0-9])?$|^[a-z0-9-]+$")
    private val PACKAGE = Regex("^[A-Za-z][A-Za-z0-9_]*(\\.[A-Za-z0-9_]+)+$")
    private val WORD = Regex("^[a-z0-9.-]{2,}$")
    private val PORT = Regex("""^(?:(tcp|udp)\s*[:/ ]\s*)?(\d{1,5})(?:\s*[-–—]\s*(\d{1,5}))?(?:\s*[:/ ]\s*(tcp|udp))?$""")
    private val TARGETS = setOf("DIRECT", "REJECT", "REJECT-DROP", "PROXY", "GLOBAL")
    private val PLAIN = setOf("DOMAIN", "DOMAIN-SUFFIX", "DOMAIN-KEYWORD", "GEOSITE", "GEOIP", "IP-CIDR", "IP-CIDR6", "PROCESS-NAME", "DST-PORT", "NETWORK", "RULE-SET")

    fun newId(): String = java.util.UUID.randomUUID().toString().take(8)

    fun rows(text: String): List<String> = text.lines().map { it.trim() }.filter { it.isNotEmpty() && !it.startsWith("#") }

    private fun fields(row: String): List<String>? = row.removePrefix("-").split(',').map { it.trim() }.takeIf { it[0].uppercase() in PLAIN }

    private fun String.target(): Boolean = isNotEmpty() && !equals("no-resolve", true)

    internal fun aimed(row: String): Boolean {
        fields(row)?.let { return it.getOrNull(2)?.target() == true }
        val last = row.substringAfterLast(',', "").trim()
        return if (row.removePrefix("-").trim().startsWith("DOMAIN-REGEX", true)) last.uppercase() in TARGETS else ')' !in last && last.target()
    }

    internal fun aim(row: String, to: String): String {
        val f = fields(row)
        return if (f == null || f.size < 2 || aimed(row)) row else (f.take(2) + to + f.drop(2).filter { it.isNotEmpty() }).joinToString(",")
    }

    fun mihomo(routes: List<Route>, appsOnly: Boolean = false): String {
        val tags = servers(routes)
        return routes.filter { it.enabled }
            .map { r -> if (appsOnly && r.action == RuleAction.Proxy) r.copy(what = r.what - r.what.pieces.filter { it.part == Part.App }) else r }
            .flatMap { it.lines(tags[it.servers]) }.joinToString("\n")
    }

    fun servers(routes: List<Route>): Map<List<Selection>, String> = routes.filter { it.enabled && it.action == RuleAction.Server && it.servers.isNotEmpty() }
        .map { it.servers }.distinct().withIndex().associate { (i, s) -> s to "rynet-app$i" }

    fun toJson(routes: List<Route>): JSONArray = JSONArray(
        routes.map { r ->
            body(r).put("id", r.id).put("enabled", r.enabled).apply {
                r.servers.firstOrNull()?.into(this)
                if (r.servers.size > 1) put("backups", Selection.toJson(r.servers.drop(1)))
                if (r.scope.isNotEmpty()) put("scope", Selection.toJson(r.scope))
            }
        }
    )

    fun fromJson(a: JSONArray?): List<Route> = a.objects().map { o ->
        val servers = listOfNotNull(Selection.any(o)) + o.optJSONArray("backups").objects().mapNotNull(Selection::any)
        val route = read(o)
        route.copy(
            id = o.optString("id").ifEmpty { newId() },
            enabled = o.optBoolean("enabled", true),
            action = if (servers.isEmpty() && route.action == RuleAction.Server) RuleAction.Proxy else route.action,
            servers = if (route.action == RuleAction.Server) servers.distinct() else emptyList(),
            scope = o.optJSONArray("scope").objects().mapNotNull(Selection::any)
        )
    }

    fun old(o: JSONObject): List<Route> {
        val rules = o.optJSONArray("rules").objects().toMutableList()
        fun has(pkg: String) = rules.any { it.optString("kind") == "app" && it.optString("value") == pkg }
        for (x in o.optJSONArray("appServers").objects()) {
            val pkg = x.optString("pkg")
            if (pkg.isNotEmpty() && !has(pkg)) Selection.of(x)?.let { rules += it.into(JSONObject().put("kind", "app").put("value", pkg).put("action", RuleAction.Server.key)) }
        }
        if (o.optBoolean("vpnAppsOnly")) for (pkg in o.optJSONArray("vpnApps").names()) if (!has(pkg)) rules += JSONObject().put("kind", "app").put("value", pkg)
        val out = mutableListOf<Route>()
        for (r in rules) {
            val value = r.optString("value")
            val piece = when (r.optString("kind")) {
                "domain" -> category(value)?.takeIf { value.trim().startsWith(GEOSITE, true) }?.let { Piece(Part.Category, it) } ?: domain(value)?.let { Piece(Part.Site, it) }
                "ip" -> net(value)?.let { Piece(Part.Net, it) }
                "app" -> value.trim().takeIf(::validPackage)?.let { Piece(Part.App, it) }
                else -> null
            } ?: continue
            val to = fromJson(JSONArray().put(JSONObject(r.toString()).put("id", "old${out.size}"))).first()
            val last = out.lastOrNull()?.takeIf { it.action == to.action && it.servers == to.servers }
            if (last != null) out[out.lastIndex] = last.copy(what = last.what + listOf(piece)) else out += to.copy(what = What.of(listOf(piece)))
        }
        return out.map { it.copy(icon = icon(it.what)) }
    }

    fun text(id: String, text: String): Route = Route(id, icon = 17, text = text)

    fun icon(what: What): Int = when (what.pieces.firstOrNull()?.part) {
        Part.App -> 4
        Part.Site, Part.Word -> 1
        Part.Net -> 18
        Part.Port -> 3
        else -> 0
    }

    fun put(routes: List<Route>, r: Route): List<Route> = when {
        routes.any { it.id == r.id } -> routes.map { if (it.id == r.id) r else it }
        r.broad -> routes + r
        else -> listOf(r) + routes
    }

    fun guess(input: String): Piece? {
        val v = input.trim()
        return when {
            v.startsWith(GEOSITE, true) -> category(v)?.let { Piece(Part.Category, it) }
            v.startsWith(GEOIP, true) -> net(v)?.let { Piece(Part.Net, it) }
            else -> net(v)?.let { Piece(Part.Net, it) } ?: port(v)?.let { Piece(Part.Port, it) } ?: domain(v)?.takeIf { '.' in it }?.let { Piece(Part.Site, it) }
        }
    }

    fun link(r: Route): String {
        val raw = body(r).put("v", 1).toString().toByteArray()
        val out = ByteArrayOutputStream()
        val d = Deflater(Deflater.BEST_COMPRESSION, true)
        d.setInput(raw)
        d.finish()
        val buf = ByteArray(8192)
        while (!d.finished()) out.write(buf, 0, d.deflate(buf))
        d.end()
        return LINK + Base64.encodeToString(out.toByteArray(), Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
    }

    fun isLink(text: String): Boolean = text.trim().startsWith(LINK, ignoreCase = true)

    private const val PART = "${LINK}p/"
    private val PART_RE = Regex("""^rynet://set/p/([0-9a-z]{1,8})/(\d{1,3})/(\d{1,3})/([A-Za-z0-9_-]+)$""", RegexOption.IGNORE_CASE)

    fun parts(link: String, size: Int = 400): List<String> {
        val body = link.trim().removePrefix(LINK)
        val chunks = body.chunked(size)
        val tag = (body.hashCode().toLong() and 0xffffffffL).toString(36)
        return chunks.mapIndexed { i, c -> "$PART$tag/${i + 1}/${chunks.size}/$c" }
    }

    fun isPart(text: String): Boolean = PART_RE.matches(text.trim())

    class Assembler {
        private var tag: String? = null
        private val got = sortedMapOf<Int, String>()
        var total = 0
            private set
        val count: Int get() = got.size

        fun add(text: String): String? {
            val m = PART_RE.matchEntire(text.trim()) ?: return null
            val (t, i, n, chunk) = m.destructured
            val index = i.toInt()
            val all = n.toInt()
            if (all !in 1..999 || index !in 1..all) return null
            if (t != tag || all != total) {
                tag = t
                total = all
                got.clear()
            }
            got[index] = chunk
            return if (got.size == total) LINK + got.values.joinToString("") else null
        }
    }

    fun parse(text: String): Route? = runCatching {
        val t = text.trim()
        if (!isLink(t)) return null
        val packed = Base64.decode(t.substring(LINK.length).substringBefore('#').substringBefore('?'), Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
        val inf = Inflater(true)
        inf.setInput(packed)
        val out = ByteArrayOutputStream()
        val buf = ByteArray(8192)
        while (!inf.finished()) {
            val n = inf.inflate(buf)
            if (n == 0 && (inf.needsInput() || inf.needsDictionary())) break
            out.write(buf, 0, n)
            if (out.size() > MAX_BYTES) return null
        }
        inf.end()
        read(JSONObject(out.toString(Charsets.UTF_8.name()))).let { it.copy(action = if (it.action == RuleAction.Server) RuleAction.Proxy else it.action) }
    }.getOrNull()

    private fun body(r: Route): JSONObject = r.what.into(JSONObject().put("name", r.name).put("shape", r.shape).put("icon", r.icon).put("action", r.action.key)).apply {
        if (r.except.size > 0) put("except", r.except.into(JSONObject()))
        if (r.text.isNotBlank()) put("text", r.text)
    }

    private fun read(o: JSONObject) = Route(
        id = newId(),
        name = o.optString("name").trim().take(MAX_NAME),
        shape = o.optInt("shape").coerceAtLeast(0),
        icon = o.optInt("icon").coerceAtLeast(0),
        action = RuleAction.of(o.optString("action")) ?: RuleAction.Proxy,
        what = What.read(o),
        except = What.read(o.optJSONObject("except")),
        text = o.optString("text")
    )

    fun category(input: String): String? = input.trim().lowercase().removePrefix(GEOSITE).takeIf { CATEGORY.matches(it) }

    fun word(input: String): String? = input.trim().lowercase().takeIf { WORD.matches(it) }

    fun net(input: String): String? {
        val v = input.trim().lowercase()
        return if (v.startsWith(GEOIP)) category(v.removePrefix(GEOIP))?.let { GEOIP + it } else cidr(input)?.first
    }

    fun port(input: String): String? {
        val (before, from, to, after) = PORT.matchEntire(input.trim().lowercase())?.destructured ?: return null
        val a = from.toInt()
        val b = to.ifEmpty { from }.toInt()
        if (a !in 1..65535 || b !in a..65535 || before.isNotEmpty() && after.isNotEmpty()) return null
        return (before + after).let { if (it.isEmpty()) "" else "$it:" } + if (a == b) "$a" else "$a-$b"
    }

    fun domain(input: String): String? {
        val d = input.trim().lowercase()
            .substringAfter("://").substringBefore('/').substringBefore(':')
            .removePrefix("*.").removePrefix("+.").removePrefix(".")
        return (if (d.all { it.code < 128 }) d else runCatching { IDN.toASCII(d) }.getOrNull())?.takeIf { DOMAIN.matches(it) }
    }

    fun cidr(input: String): Pair<String, Boolean>? {
        val v = input.trim()
        val (addr, mask) = v.split('/', limit = 2).let { it[0] to it.getOrNull(1) }
        val v6 = addr.contains(':')
        val ok = if (v6) {
            addr.matches(Regex("^[0-9a-fA-F:.]+$")) && addr.count { it == ':' } >= 2
        } else {
            addr.split('.').let { p -> p.size == 4 && p.all { it.toIntOrNull() in 0..255 } }
        }
        if (!ok) return null
        val max = if (v6) 128 else 32
        val m = mask?.toIntOrNull() ?: if (mask == null) max else return null
        if (m !in 0..max) return null
        return "$addr/$m" to v6
    }

    fun validPackage(p: String) = PACKAGE.matches(p.trim())

    fun split(text: String): List<String> = text.split(Regex("[\\s,;]+")).filter { it.isNotEmpty() }
}
