package dev.yzewe.rynet.data

import android.content.Context
import android.content.res.Resources
import dev.yzewe.rynet.R
import java.time.LocalDate
import org.json.JSONObject

data class ExpiryAlert(val sub: String, val title: String, val left: Long, val text: String) {
    companion object {
        private const val WINDOW = 3 * 24 * 3600_000L
        private const val FILE = "expiry_alerts.json"

        fun pick(ctx: Context, subs: List<Sub>, now: Long = System.currentTimeMillis()): ExpiryAlert? {
            val hidden = hidden(ctx)
            val today = LocalDate.now().toString()
            return subs.mapNotNull { s ->
                val expire = s.info.expire.takeIf { it > 0 } ?: return@mapNotNull null
                val left = expire * 1000 - now
                if (left >= WINDOW || hidden.optString(s.id) == today) return@mapNotNull null
                ExpiryAlert(s.id, s.title, left, text(ctx.resources, s.title, left))
            }.minByOrNull { it.left }
        }

        fun dismiss(ctx: Context, sub: String) {
            Store.write(ctx, FILE, hidden(ctx).put(sub, LocalDate.now().toString()).toString())
        }

        private fun hidden(ctx: Context): JSONObject = Store.json(ctx, FILE) ?: JSONObject()

        private fun text(res: Resources, title: String, left: Long): String = if (left <= 0) {
            res.getString(R.string.servers_expiry_expired, title)
        } else {
            res.getString(R.string.servers_expiry_expires_in, title, span(res, left))
        }

        internal fun span(res: Resources, ms: Long): String {
            val hours = ms / 3600_000L
            val days = (hours / 24).toInt()
            val h = (hours % 24).toInt()
            return when {
                days > 0 && h > 0 -> res.getQuantityString(R.plurals.servers_days, days, days) + " " + res.getQuantityString(R.plurals.servers_hours, h, h)
                days > 0 -> res.getQuantityString(R.plurals.servers_days, days, days)
                h > 0 -> res.getQuantityString(R.plurals.servers_hours, h, h)
                else -> res.getString(R.string.servers_less_than_hour)
            }
        }
    }
}
