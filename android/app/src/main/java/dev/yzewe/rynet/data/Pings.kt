package dev.yzewe.rynet.data

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

data class Pings(
    val sub: String? = null,
    val results: Map<String, Int> = emptyMap(),
    val running: Boolean = false,
    val errors: Map<String, String> = emptyMap(),
    val done: Int = 0,
    val total: Int = 0,
    val target: String? = null,
    val targets: List<String>? = null
) {
    private fun targeted(name: String): Boolean = if (targets != null) {
        name in targets
    } else if (target == null) {
        Profile.MEMBER_SEP !in name
    } else {
        target == name || target.endsWith(Profile.MEMBER_SEP) && name.startsWith(target)
    }

    fun waiting(name: String): Boolean = running && name !in results && targeted(name)

    fun restart(only: String?, names: List<String>? = null): Pings {
        val again = Pings(sub, target = only, targets = names)
        return Pings(sub, results.filterKeys { !again.targeted(it) }, running = true, errors = errors.filterKeys { !again.targeted(it) }, target = only, targets = names)
    }

    companion object {
        const val TIMEOUT = -1
        const val FAILED = -2

        fun classify(v: Any?): Pair<Int, String?> = when {
            v is Number -> v.toInt().coerceAtLeast(TIMEOUT) to null
            v is String && ((v.startsWith("Таймаут") || v.startsWith("Timeout")) || v.isBlank()) -> TIMEOUT to v.ifBlank { null }
            v is String -> FAILED to v
            else -> TIMEOUT to null
        }

        const val ACTION = "dev.yzewe.rynet.PINGS"
        private const val FILE = "pings.json"
        const val STALE_MS = 120_000L

        private val saved = Store.Cached(FILE) { text -> jsonOrNull(text)?.let { o -> parse(o)?.let { it to o.optLong("at") } } }

        fun load(ctx: Context): Pings = saved.load(ctx)?.let { (p, at) -> p.copy(running = p.running && fresh(at)) } ?: Pings()

        fun forSub(ctx: Context, sub: String): Pings = load(ctx).takeIf { it.sub == sub } ?: archived(ctx, sub) ?: Pings(sub)

        fun archived(ctx: Context, sub: String): Pings? = Store.json(ctx, archive(sub))?.let(::parse)?.takeIf { it.sub == sub }?.copy(running = false, done = 0, total = 0, target = null, targets = null)

        fun forget(ctx: Context, sub: String) = Store.delete(ctx, archive(sub))

        private fun archive(sub: String): String = "pings-" + digest(sub, 4) + ".json"

        private fun parse(o: JSONObject): Pings? = runCatching {
            Pings(
                o.optString("sub").ifEmpty { null },
                o.optJSONObject("results").entries { getInt(it) },
                o.optBoolean("running"),
                o.optJSONObject("errors").entries { getString(it) },
                o.optInt("done"),
                o.optInt("total"),
                o.optString("target").ifEmpty { null },
                o.optJSONArray("targets")?.strings()
            )
        }.getOrNull()

        internal fun fresh(at: Long, now: Long = System.currentTimeMillis()): Boolean = at in (now - STALE_MS)..(now + STALE_MS)

        private fun Pings.with(found: Map<String, Int>) = copy(results = results + found, errors = errors - found.filterValues { it >= 0 }.keys)

        private fun json(p: Pings): JSONObject = JSONObject().put("sub", p.sub ?: "").put("results", JSONObject(p.results)).put("errors", JSONObject(p.errors))
            .put("running", p.running).put("done", p.done).put("total", p.total).put("target", p.target ?: "")

        fun merge(ctx: Context, sub: String, found: Map<String, Int>) {
            if (found.isEmpty()) return
            val now = load(ctx)
            if (now.sub == sub) {
                if (!now.running) publish(ctx, now.with(found))
                return
            }
            Store.write(ctx, archive(sub), json((archived(ctx, sub) ?: Pings(sub)).with(found)).toString())
            ctx.announce(ACTION)
        }

        fun publish(ctx: Context, p: Pings) {
            val text = json(p).apply { p.targets?.let { put("targets", JSONArray(it)) } }.put("at", System.currentTimeMillis()).toString()
            Store.write(ctx, FILE, text)
            if (!p.running && p.sub != null && p.results.isNotEmpty()) Store.write(ctx, archive(p.sub), text)
            ctx.announce(ACTION)
        }
    }
}
