package dev.yzewe.rynet.ui

import android.content.res.Resources
import dev.yzewe.rynet.Lang
import dev.yzewe.rynet.R
import java.text.DateFormat
import java.util.Date

private val RU get() = Lang.locale

fun time(ms: Long): String = DateFormat.getTimeInstance(DateFormat.SHORT, RU).format(Date(ms))

fun ago(res: Resources, ms: Long, now: Long = System.currentTimeMillis()): String {
    val min = (now - ms).coerceAtLeast(0) / 60_000
    return when {
        min < 1 -> res.getString(R.string.format_just_now)
        min < 60 -> res.getString(R.string.format_min_ago, min)
        min < 24 * 60 -> res.getString(R.string.format_hours_ago, min / 60)
        else -> res.getString(R.string.format_days_ago, min / (24 * 60))
    }
}

fun bytes(res: Resources, b: Long): String {
    fun num(v: Double) = if (v >= 10 || v % 1.0 == 0.0) "%.0f".format(RU, v) else "%.1f".format(RU, v)
    return when {
        b >= 1L shl 40 -> res.getString(R.string.format_tb, num(b / (1L shl 40).toDouble()))
        b >= 1L shl 30 -> res.getString(R.string.format_gb, num(b / (1L shl 30).toDouble()))
        b >= 1L shl 20 -> res.getString(R.string.format_mb, num(b / (1L shl 20).toDouble()))
        else -> res.getString(R.string.format_kb, "${b / 1024}")
    }
}

fun uptime(res: Resources, ms: Long): String {
    val s = (ms / 1000).coerceAtLeast(0)
    val d = s / 86400
    val h = s / 3600 % 24
    val m = s / 60 % 60
    val sec = s % 60
    return when {
        d > 0 -> res.getString(R.string.format_uptime_days).format(RU, d, h, m)
        h > 0 -> "%d:%02d:%02d".format(RU, h, m, sec)
        else -> "%d:%02d".format(RU, m, sec)
    }
}
