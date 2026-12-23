package dev.yzewe.rynet.data

import org.json.JSONArray

data class Flow(val app: String, val host: String, val to: String, val bytes: Long, val count: Int, val ago: Int, val live: Boolean) {
    val fresh: Boolean get() = live || ago < 60

    val piece: Piece?
        get() = when {
            host.isEmpty() -> Piece(Part.App, app)
            else -> Routes.guess(host.removePrefix("www."))
        }
}

object Traffic {
    fun parse(text: String): List<Flow> = runCatching { JSONArray(text) }.getOrNull().objects().map {
        Flow(it.optString("app"), it.optString("host"), it.optString("to"), it.optLong("bytes"), it.optInt("count"), it.optInt("ago"), it.optBoolean("live"))
    }

    fun group(rows: List<Flow>, browsers: Set<String>): List<Flow> = rows
        .map { if (it.app.isNotEmpty() && it.app !in browsers && Routes.validPackage(it.app)) it.copy(host = "") else it.copy(host = it.host.removePrefix("www.")) }
        .groupBy { Triple(it.app, it.host, it.to) }.values
        .map { all -> all[0].copy(bytes = all.sumOf { it.bytes }, count = all.sumOf { it.count }, ago = all.minOf { it.ago }, live = all.any { it.live }) }
        .sortedWith(compareBy<Flow> { !it.fresh }.thenByDescending { it.bytes })
}
