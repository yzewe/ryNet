package dev.yzewe.rynet.data

import android.content.Context
import android.net.ConnectivityManager
import android.net.Uri
import android.provider.OpenableColumns
import dev.yzewe.rynet.R
import dev.yzewe.rynet.core.Native
import java.io.File
import java.io.InputStream
import java.net.URL
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

data class GeoSource(val id: String, val name: String, val url: String = "") {
    fun toJson(): JSONObject = JSONObject().put("id", id).put("name", name).put("url", url)

    companion object {
        private val ID = Regex("^s[0-9a-f]{8}$")

        fun of(o: JSONObject): GeoSource? = GeoSource(o.optString("id"), o.optString("name").take(80), o.optString("url")).takeIf { ID.matches(it.id) && (it.url.isEmpty() || isHttp(it.url)) }

        fun fromJson(a: JSONArray?): List<GeoSource> = a.objects().mapNotNull(::of).distinctBy { it.id }
    }
}

object GeoDat {
    class Info(val sites: Boolean, val count: Int, val updated: Long)

    private const val MAX = 256L shl 20

    val busy = MutableStateFlow(emptyMap<String, Int>())
    private val lock = Any()

    private fun call(ctx: Context, op: String, geo: List<GeoSource>, vararg args: Pair<String, Any?>): Any? {
        val arg = JSONObject().put("geo", JSONArray(geo.map { it.id }))
        args.forEach { (k, v) -> arg.put(k, v) }
        return JSONTokener(Native.geo(Geo.dir(ctx).path, op, arg.toString())).nextValue()
    }

    fun source(ctx: Context, url: String): GeoSource = GeoSource.of(call(ctx, "source", emptyList(), "url" to url) as JSONObject) ?: error(url)

    fun source(ctx: Context, file: Uri): GeoSource {
        val name = ctx.contentResolver.query(file, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(0) else null }
        return GeoSource("s" + digest("$file ${System.nanoTime()}", 4), name.orEmpty().ifBlank { "geo.dat" })
    }

    fun infos(ctx: Context, geo: List<GeoSource>): Map<String, Info> {
        if (geo.isEmpty()) return emptyMap()
        val all = call(ctx, "info", geo) as JSONArray
        return geo.mapIndexedNotNull { i, s -> all.optJSONObject(i)?.let { s.id to Info(it.optString("kind") == "geosite", it.optInt("count"), it.optLong("updated")) } }.toMap()
    }

    fun names(ctx: Context, geo: List<GeoSource>, kind: String): List<Pair<String, Int>> {
        val all = call(ctx, "names", geo, "kind" to kind) as JSONArray
        return List(all.length()) { i -> all.getJSONArray(i).let { it.getString(0) to it.getInt(1) } }
    }

    fun rules(ctx: Context, s: Settings): String = s.effectiveRules().let { text ->
        if (s.geoSources.isEmpty()) text else runCatching { call(ctx, "rules", s.geoSources, "text" to text) as String }.getOrDefault(text)
    }

    fun counts(ctx: Context, geo: List<GeoSource>, items: List<Pair<String, String>>): List<Int> {
        val list = JSONArray(items.map { (kind, name) -> JSONObject().put("kind", kind).put("name", name) })
        return runCatching { (call(ctx, "counts", geo, "items" to list) as JSONArray).let { a -> List(a.length(), a::getInt) } }.getOrDefault(items.map { -1 })
    }

    fun cover(ctx: Context, geo: List<GeoSource>, kind: String, values: List<String>, sources: JSONArray): List<Int> = runCatching {
        (call(ctx, "cover", geo, "kind" to kind, "values" to JSONArray(values), "sources" to sources) as JSONArray).let { a -> List(a.length(), a::getInt) }
    }.getOrDefault(emptyList())

    fun localize(ctx: Context, routing: String): String = runCatching { call(ctx, "localize", emptyList(), "text" to routing) as String }.getOrDefault(routing)

    fun remove(ctx: Context, id: String) {
        synchronized(lock) { runCatching { call(ctx, "remove", emptyList(), "tag" to id) } }
    }

    private fun part(ctx: Context, s: GeoSource, ext: String) = File(Geo.dir(ctx), "src-${s.id}.$ext")

    private fun put(ctx: Context, s: GeoSource, file: File) = call(ctx, "put", emptyList(), "tag" to s.id, "file" to file.path)

    fun load(ctx: Context, s: GeoSource, force: Boolean = true) {
        val etag = part(ctx, s, "etag")
        if (force) busy.update { it + (s.id to -1) }
        try {
            synchronized(lock) {
                if (!force && (Geo.fresh(etag) || s !in Settings.load(ctx).geoSources)) return
                fetch(ctx, s.url, etag, part(ctx, s, "tmp"), infos(ctx, listOf(s)).isNotEmpty(), 15, true, { n -> busy.update { it + (s.id to n) } }) { put(ctx, s, it) }
            }
        } finally {
            busy.update { it - s.id }
        }
    }

    fun load(ctx: Context, s: GeoSource, file: Uri) {
        busy.update { it + (s.id to -1) }
        try {
            temp(part(ctx, s, "tmp")) { tmp ->
                ctx.contentResolver.openInputStream(file)!!.use { save(ctx, it, tmp) {} }
                put(ctx, s, tmp)
                part(ctx, s, "etag").writeText("")
            }
        } finally {
            busy.update { it - s.id }
        }
    }

    fun refresh(ctx: Context, geo: List<GeoSource>) {
        val metered = ctx.getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered
        val old = geo.filter { s -> s.url.isNotEmpty() && part(ctx, s, "etag").let { !it.exists() || !metered && !Geo.fresh(it) } }
        if (old.isNotEmpty()) Thread { old.forEach { s -> runCatching { load(ctx, s, force = false) } } }.start()
    }

    fun update(ctx: Context, routing: String) {
        for (w in (call(ctx, "wants", emptyList(), "text" to routing) as JSONArray).objects()) {
            val (kind, tag, url) = listOf("kind", "tag", "url").map(w::getString)
            if (!publicHost(url)) continue
            runCatching {
                fetch(ctx, url, File(Geo.dir(ctx), "$kind-$tag.etag"), File.createTempFile("geo", ".dat", ctx.cacheDir), w.getBoolean("ready"), 5, false, {}) {
                    call(ctx, "extract", emptyList(), "kind" to kind, "tag" to tag, "names" to w["names"], "file" to it.path)
                }
            }
        }
    }

    internal fun publicHost(url: String): Boolean = runCatching {
        val host = URL(url).host.trim('[', ']')
        if (host.isEmpty() || host.equals("localhost", true) || host.endsWith(".localhost", true) || host.endsWith(".local", true)) return false
        java.net.InetAddress.getAllByName(host).none(SubIcon::local)
    }.getOrDefault(false)

    private inline fun temp(tmp: File, block: (File) -> Unit) {
        try {
            block(tmp)
        } finally {
            tmp.delete()
        }
    }

    private fun save(ctx: Context, from: InputStream, to: File, onBytes: (Long) -> Unit) = to.outputStream().use { out ->
        val buf = ByteArray(64 * 1024)
        var total = 0L
        while (true) {
            val n = from.read(buf)
            if (n < 0) break
            total += n
            if (total > MAX) error(ctx.getString(R.string.plugins_too_large))
            out.write(buf, 0, n)
            onBytes(total)
        }
    }

    private fun fetch(ctx: Context, url: String, etag: File, tmp: File, have: Boolean, minutes: Int, redirects: Boolean, onPercent: (Int) -> Unit, use: (File) -> Unit) = temp(tmp) {
        val conn = openHttp(URL(url), 15_000, 60_000)
        conn.instanceFollowRedirects = redirects
        if (have && etag.length() > 0) conn.setRequestProperty("If-None-Match", etag.readText())
        try {
            val new = withDeadline(conn, minutes * 60_000L) { d ->
                when (val code = conn.responseCode) {
                    304 -> false

                    200 -> {
                        val size = conn.contentLengthLong
                        var last = -1
                        d.wrap(conn.inputStream).use { input ->
                            save(ctx, input, tmp) { n ->
                                val percent = if (size > 0) (n * 100 / size).toInt() else -1
                                if (percent != last) onPercent(percent)
                                last = percent
                            }
                        }
                        true
                    }

                    else -> throw java.io.IOException("HTTP $code")
                }
            }
            if (new) use(tmp)
            etag.writeText(if (new) conn.getHeaderField("ETag").orEmpty() else etag.readText())
        } finally {
            conn.disconnect()
        }
    }
}
