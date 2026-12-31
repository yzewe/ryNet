package dev.yzewe.rynet.data

import android.content.Context
import java.io.File
import java.net.URL

object Geo {
    private const val BASE = Endpoints.GEO_FILES
    private val REF = Regex("\"(geoip|geosite):([a-z0-9!@._-]+)\"")
    private val MIHOMO_REF = Regex("""(?im)(?:^\s*-?\s*|\(\s*)(GEOSITE|GEOIP)\s*,\s*!?([a-z0-9!@._-]+)""")
    private val OWN = Regex("^[ds][0-9a-f]{8}-")
    private val SMART = setOf("geosite" to "category-ru", "geoip" to "ru")

    private const val MAX_REFS = 256

    fun dir(ctx: Context) = File(ctx.filesDir, "geo").apply { mkdirs() }

    fun referenced(texts: Sequence<String>): Set<Pair<String, String>> {
        val out = LinkedHashSet<Pair<String, String>>()
        for (text in texts) {
            REF.each(text) { out += it.group(1)!! to it.group(2)!!.removePrefix("!") }
            MIHOMO_REF.each(text) { out += it.group(1)!!.lowercase() to it.group(2)!!.lowercase() }
        }
        out += SMART
        return out.filterTo(LinkedHashSet()) { it != ("geoip" to "private") && !OWN.containsMatchIn(it.second) }
    }

    fun update(ctx: Context, texts: Sequence<String> = emptySequence()): Boolean {
        val settings = Settings.load(ctx)
        var arrived = false
        for ((kind, name) in referenced(texts + GeoDat.rules(ctx, settings)).take(MAX_REFS)) {
            if (!fresh(ctx, "$kind-$name")) runCatching { arrived = fetch(ctx, "$BASE/$kind/$name.list", "$kind-$name") || arrived }
        }
        for (url in settings.ruleSetUrls()) {
            runCatching { arrived = fetch(ctx, url, ruleSetKey(url)) || arrived }
        }
        GeoDat.refresh(ctx, settings.geoSources)
        return arrived
    }

    internal const val FRESH_MS = 12 * 3_600_000L

    internal fun fresh(etag: File): Boolean = System.currentTimeMillis() - etag.lastModified() in 0 until FRESH_MS

    internal fun fresh(ctx: Context, name: String): Boolean = File(dir(ctx), "$name.list").length() > 0 && fresh(File(dir(ctx), "$name.etag"))

    fun ruleSetKey(url: String): String = "ruleset-" + digest(url, 8)

    private fun fetch(ctx: Context, url: String, name: String): Boolean {
        val file = File(dir(ctx), "$name.list")
        val had = file.length() > 0
        val etagFile = File(dir(ctx), "$name.etag")
        val conn = openHttp(URL(url), 15_000, 30_000)
        if (file.exists() && etagFile.exists()) conn.setRequestProperty("If-None-Match", etagFile.readText())
        try {
            withDeadline(conn, 60_000) { d ->
                when (conn.responseCode) {
                    304 -> etagFile.setLastModified(System.currentTimeMillis())

                    200 -> {
                        val tmp = File(file.path + ".tmp")
                        d.wrap(conn.inputStream).use { input -> tmp.outputStream().use { input.copyTo(it) } }
                        tmp.renameTo(file)
                        conn.getHeaderField("ETag")?.let { etagFile.writeText(it) }
                    }
                }
            }
        } finally {
            conn.disconnect()
        }
        return !had && file.length() > 0
    }
}
