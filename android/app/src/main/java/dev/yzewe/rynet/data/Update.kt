package dev.yzewe.rynet.data

import android.content.Context
import android.content.Intent
import android.net.Uri
import dev.yzewe.rynet.R
import java.io.File
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import org.json.JSONArray
import org.json.JSONObject

object Update {
    private const val BASE = "${Endpoints.DOWNLOADS}/android/"
    private const val CHECK_MS = 20_000L
    private const val DOWNLOAD_MS = 600_000L
    private const val MAX_APK = 200L * 1024 * 1024
    private const val API = "${Endpoints.API}/v1/downloads"
    private const val HOST = Endpoints.DOWNLOADS
    private const val RELEASES = "${Endpoints.API}/v1/releases"
    private const val MAX_API = 256 * 1024
    private const val MAX_NEWS = 4000

    class Release(val version: String, val build: Long, val url: String, val sha256: String? = null, val bytes: Long = 0) {
        var news: News? = null
    }

    class News(val text: String, val link: String?)

    fun track(leanback: Boolean, sdk: Int, abis: Array<String>): String = when {
        leanback -> "tv"
        sdk < 26 || "arm64-v8a" !in abis -> "legacy"
        else -> ""
    }

    private val FILE = Regex("""ryNet-(\d{1,4}(?:\.\d{1,4}){1,3})-(\d{1,9})(?:-(legacy|tv))?\.apk""")
    private val HASH = Regex("""/releases/([0-9a-fA-F]{64})/""")

    fun parseLocation(location: String, base: String): Release? {
        val url = runCatching { URI(base).resolve(location.trim()) }.getOrNull() ?: return null
        val path = url.path ?: return null
        val m = FILE.matchEntire(path.substringAfterLast('/')) ?: return null
        val build = m.groupValues[2].toLongOrNull() ?: return null
        return Release(m.groupValues[1], build, url.toString(), HASH.find(path)?.groupValues?.get(1)?.lowercase())
    }

    private val SHA = Regex("[0-9a-fA-F]{64}")

    fun parseDownloads(body: String, track: String): Release? {
        val arr = runCatching { JSONArray(body) }.getOrNull() ?: return null
        val alias = "/android/${if (track.isEmpty()) "" else "$track/"}latest.apk"
        for (i in 0 until arr.length()) {
            val o = arr.optJSONObject(i) ?: continue
            if (o.opt("alias") == alias) return entry(o, track)
        }
        return null
    }

    private fun entry(o: JSONObject, track: String): Release? {
        val file = o.opt("file") as? String ?: return null
        val sha = (o.opt("sha256") as? String)?.takeIf { SHA.matches(it) }?.lowercase() ?: return null
        val bytes = (o.opt("bytes") as? Number)?.toLong() ?: return null
        if (bytes <= 0 || bytes > MAX_APK) return null
        val m = FILE.matchEntire(file) ?: return null
        if (m.groupValues[3] != track) return null
        val build = m.groupValues[2].toLongOrNull() ?: return null
        val url = o.opt("url") as? String
        if (url != null && !url.startsWith("$HOST/")) return null
        val path = o.opt("path") as? String
        val link = if (path.isNullOrEmpty()) {
            url ?: return null
        } else {
            if (!path.startsWith("/releases/") || !path.lowercase().contains("/$sha/") || path.substringAfterLast('/') != file) return null
            HOST + path
        }
        val u = runCatching { URI(link) }.getOrNull() ?: return null
        if (u.scheme != "https" || u.host != Endpoints.DOWNLOADS_HOST || u.port != -1 || u.rawUserInfo != null || u.rawQuery != null || u.rawFragment != null) return null
        return Release(m.groupValues[1], build, u.toString(), sha, bytes)
    }

    fun parseNews(body: String, release: Release): News? {
        val android = jsonOrNull(body)?.optJSONObject("android") ?: return null
        val version = android.opt("version") as? String ?: return null
        val code = android.opt("versionCode") as? Number ?: return null
        if (code.toDouble() != release.build.toDouble() || version.trim().removePrefix("v") != release.version) return null
        val text = cleanNews(android.opt("changelog") as? String ?: return null).takeIf { it.isNotEmpty() } ?: return null
        val link = (android.opt("url") as? String)?.takeIf { post(it) }
        return News(text, link)
    }

    private fun cleanNews(raw: String): String {
        val s = raw.replace("\r\n", "\n").replace('\r', '\n').filter { it == '\n' || !it.isISOControl() }.trim()
        return if (s.length > MAX_NEWS) s.take(MAX_NEWS).trimEnd() + "…" else s
    }

    private fun post(link: String): Boolean {
        val u = runCatching { URI(link) }.getOrNull() ?: return false
        return u.scheme == "https" && u.host == "t.me" && u.port == -1 && u.rawUserInfo == null && !u.rawPath.isNullOrEmpty()
    }

    fun compare(a: String, b: String): Int {
        fun parts(v: String) = v.trim().removePrefix("v").takeWhile { it.isDigit() || it == '.' }.split('.').mapNotNull { it.toIntOrNull() }
        val x = parts(a)
        val y = parts(b)
        for (i in 0 until maxOf(x.size, y.size)) {
            val c = x.getOrElse(i) { 0 }.compareTo(y.getOrElse(i) { 0 })
            if (c != 0) return c
        }
        return 0
    }

    fun isNewer(remote: String, remoteBuild: Long, installed: String, installedBuild: Long): Boolean {
        val c = compare(remote, installed)
        return c > 0 || (c == 0 && installedBuild > 0 && remoteBuild > installedBuild)
    }

    private fun Release.ifNewer(ctx: Context): Release? = takeIf { isNewer(version, build, ctx.appVersion().orEmpty(), ctx.appBuild() ?: 0L) }?.withNews(ctx)

    private fun trackOf(ctx: Context): String = track(ctx.packageManager.hasSystemFeature("android.software.leanback"), android.os.Build.VERSION.SDK_INT, android.os.Build.SUPPORTED_ABIS)

    private fun open(ctx: Context, url: String, redirects: Boolean = true): HttpURLConnection {
        val conn = openHttp(URL(url), 15_000, 20_000)
        conn.instanceFollowRedirects = redirects
        conn.setRequestProperty("User-Agent", "ryNet/${ctx.appVersion().orEmpty()} (Android ${android.os.Build.VERSION.RELEASE})")
        return conn
    }

    private fun failed(ctx: Context, code: Int) = java.io.IOException(ctx.getString(R.string.settings_update_http, code))

    private fun fetch(ctx: Context, api: String): String? {
        val conn = open(ctx, api)
        return try {
            withDeadline(conn, CHECK_MS) { d ->
                if (conn.responseCode != 200) return@withDeadline null
                d.wrap(conn.inputStream).readLimited(MAX_API)?.decodeToString()
            }
        } catch (_: Exception) {
            null
        } finally {
            conn.disconnect()
        }
    }

    private fun Release.withNews(ctx: Context): Release {
        news = runCatching { fetch(ctx, RELEASES)?.let { parseNews(it, this) } }.getOrNull()
        return this
    }

    fun check(ctx: Context): Release? {
        val track = trackOf(ctx)
        val api = fetch(ctx, API)?.let { parseDownloads(it, track) }
        if (api != null) return api.ifNewer(ctx)
        val url = "$BASE${if (track.isEmpty()) "" else "$track/"}latest.apk"
        val conn = open(ctx, url, redirects = false)
        conn.requestMethod = "HEAD"
        try {
            val location = withDeadline(conn, CHECK_MS) {
                if (conn.responseCode !in 301..308) throw failed(ctx, conn.responseCode)
                conn.getHeaderField("Location")
            }
            val release = location?.let { parseLocation(it, url) }
                ?: error(ctx.getString(R.string.settings_update_no_version))
            return release.ifNewer(ctx)
        } finally {
            conn.disconnect()
        }
    }

    fun download(ctx: Context, release: Release, onProgress: (Float) -> Unit): File {
        val dir = File(ctx.cacheDir, "update").apply { mkdirs() }
        dir.listFiles()?.forEach { it.delete() }
        val file = File(dir, "rynet-${release.version}-${release.build}.apk")
        val sha = java.security.MessageDigest.getInstance("SHA-256")
        val conn = open(ctx, release.url)
        try {
            withDeadline(conn, DOWNLOAD_MS) { d ->
                if (conn.responseCode != 200) throw failed(ctx, conn.responseCode)
                val total = conn.contentLengthLong.takeIf { it > 0 } ?: release.bytes.takeIf { it > 0 } ?: -1L
                require(total <= MAX_APK) { ctx.getString(R.string.settings_backup_file_too_large) }
                require(release.bytes <= 0 || conn.contentLengthLong <= 0 || conn.contentLengthLong == release.bytes) { ctx.getString(R.string.settings_update_size_mismatch) }
                var done = 0L
                d.wrap(conn.inputStream).use { input ->
                    file.outputStream().use { out ->
                        val buf = ByteArray(64 * 1024)
                        while (true) {
                            val n = input.read(buf)
                            if (n < 0) break
                            out.write(buf, 0, n)
                            sha.update(buf, 0, n)
                            done += n
                            require(done <= MAX_APK) { ctx.getString(R.string.settings_backup_file_too_large) }
                            onProgress(if (total > 0) done.toFloat() / total else -1f)
                        }
                    }
                }
            }
        } catch (e: Exception) {
            file.delete()
            throw e
        } finally {
            conn.disconnect()
        }
        val broken = when {
            release.bytes > 0 && file.length() != release.bytes -> R.string.settings_update_downloaded_size
            !isApk(file) -> R.string.settings_update_not_apk
            release.sha256 != null && sha.digest().hex() != release.sha256 -> R.string.settings_update_checksum
            else -> return file
        }
        file.delete()
        error(ctx.getString(broken))
    }

    fun isApk(file: File): Boolean = file.length() > 1024 && file.inputStream().use { it.read() == 'P'.code && it.read() == 'K'.code }

    fun canInstall(ctx: Context): Boolean = ctx.packageManager.canRequestPackageInstalls()

    fun permissionIntent(ctx: Context): Intent = Intent(android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${ctx.packageName}")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    fun install(ctx: Context, file: File) {
        val uri = ctx.fileUri(file)
        ctx.startActivity(
            Intent(Intent.ACTION_VIEW)
                .setDataAndType(uri, "application/vnd.android.package-archive")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        )
    }
}
