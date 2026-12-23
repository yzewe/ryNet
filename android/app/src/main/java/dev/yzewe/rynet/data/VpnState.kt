package dev.yzewe.rynet.data

import android.content.Context
import dev.yzewe.rynet.widget.ToggleWidget
import org.json.JSONObject

enum class Status {
    Off, Connecting, On, Error;

    val active get() = this == Connecting || this == On
}

data class VpnState(
    val status: Status = Status.Off,
    val profile: String? = null,
    val since: Long = 0,
    val error: String? = null,
    val blocked: Boolean = false,
    val failing: Boolean = false,
    val waiting: Boolean = false,
    val ping: Int = 0
) {
    companion object {
        const val ACTION = "dev.yzewe.rynet.STATE"
        private const val DROPPED = "dropped"

        fun load(ctx: Context): VpnState = Store.json(ctx, Store.STATE)?.let { o ->
            runCatching {
                VpnState(
                    Status.valueOf(o.getString("status")),
                    o.optString("profile").ifEmpty { null },
                    o.optLong("since"),
                    o.optString("error").ifEmpty { null },
                    o.optBoolean("blocked"),
                    o.optBoolean("failing"),
                    o.optBoolean("waiting"),
                    o.optInt("ping")
                )
            }.getOrNull()
        } ?: VpnState()

        fun publish(ctx: Context, s: VpnState) {
            val o = JSONObject().put("status", s.status.name).put("profile", s.profile ?: "")
                .put("since", s.since).put("error", s.error ?: "").put("blocked", s.blocked).put("failing", s.failing).put("waiting", s.waiting).put("ping", s.ping)
            Store.write(ctx, Store.STATE, o.toString())
            ctx.announce(ACTION)
            ToggleWidget.refresh(ctx)
        }

        fun dropStale(ctx: Context) {
            if (load(ctx).run { !status.active && !blocked }) return
            Store.write(ctx, DROPPED, System.currentTimeMillis().toString())
            publish(ctx, VpnState(Status.Off))
        }

        fun droppedAt(ctx: Context): Long = Store.read(ctx, DROPPED)?.toLongOrNull() ?: 0
    }
}
