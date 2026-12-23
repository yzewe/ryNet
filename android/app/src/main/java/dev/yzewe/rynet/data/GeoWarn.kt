package dev.yzewe.rynet.data

import android.content.Context
import java.io.File

object GeoWarn {
    private val FILES = listOf("geosite-category-ru.list", "geoip-ru.list")

    fun needed(mode: RoutingMode, present: Set<String>): Boolean = mode == RoutingMode.Smart && !present.containsAll(FILES)

    fun needed(ctx: Context, mode: RoutingMode): Boolean {
        val dir = Geo.dir(ctx)
        val (have, lost) = FILES.partition { File(dir, it).length() > 0 }
        if (!needed(mode, have.toSet())) return false
        val geo = Settings.load(ctx).geoSources
        return geo.isEmpty() || GeoDat.counts(ctx, geo, lost.map { it.substringBefore('-') to it.substringAfter('-').removeSuffix(".list") }).any { it <= 0 }
    }

    fun download(ctx: Context): Boolean {
        runCatching { Geo.update(ctx) }
        return !needed(ctx, RoutingMode.Smart)
    }
}
