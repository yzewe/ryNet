package dev.yzewe.rynet.data

import android.content.Context
import android.content.Intent
import android.net.Network
import android.net.Uri
import androidx.core.content.FileProvider
import androidx.core.content.pm.PackageInfoCompat
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.concurrent.ThreadFactory

internal fun Context.appVersion(): String? = runCatching { packageManager.getPackageInfo(packageName, 0).versionName }.getOrNull()

internal fun Context.appBuild(): Long? = runCatching { PackageInfoCompat.getLongVersionCode(packageManager.getPackageInfo(packageName, 0)) }.getOrNull()

internal fun Context.fileUri(file: File): Uri = FileProvider.getUriForFile(this, "$packageName.files", file)

internal fun Context.announce(action: String) = sendBroadcast(Intent(action).setPackage(packageName))

internal fun Throwable.text(): String = message ?: toString()

internal fun File.text(): String = readBytes().decodeToString()

internal fun ByteArray.hex(): String = joinToString("") { "%02x".format(it) }

internal fun digest(text: String, bytes: Int, algorithm: String = "SHA-256"): String = MessageDigest.getInstance(algorithm).digest(text.toByteArray()).copyOf(bytes).hex()

internal fun isHttp(url: String): Boolean = url.startsWith("https://", ignoreCase = true) || url.startsWith("http://", ignoreCase = true)

internal fun openHttp(url: URL, connectMs: Int, readMs: Int = connectMs, network: Network? = null): HttpURLConnection =
    ((network?.openConnection(url) ?: url.openConnection()) as HttpURLConnection).apply {
        connectTimeout = connectMs
        readTimeout = readMs
    }

internal fun daemon(name: String) = ThreadFactory { r -> Thread(r, name).apply { isDaemon = true } }

internal fun File.replaceText(text: String) {
    val tmp = File("$path.tmp")
    try {
        tmp.writeText(text)
        tmp.renameTo(this)
    } catch (e: IOException) {
        tmp.delete()
        throw e
    }
}

internal fun InputStream.readLimited(max: Int): ByteArray? = use { input ->
    val out = ByteArrayOutputStream()
    val buf = ByteArray(64 * 1024)
    while (out.size() <= max) {
        val n = input.read(buf)
        if (n < 0) return out.toByteArray()
        out.write(buf, 0, n)
    }
    null
}

internal inline fun Regex.each(text: String, block: (java.util.regex.Matcher) -> Unit) {
    val m = toPattern().matcher(text)
    while (m.find()) block(m)
}
