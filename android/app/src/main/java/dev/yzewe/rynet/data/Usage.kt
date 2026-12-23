package dev.yzewe.rynet.data

import android.content.Context

object Usage {
    private const val PREFS = "server-usage"
    private const val SEP = "\u0000"
    private const val TAB = "\u0000tab"

    private fun prefs(ctx: Context) = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun bump(ctx: Context, sel: Selection) {
        val p = prefs(ctx)
        val key = sel.sub + SEP + sel.profile
        p.edit().putInt(key, p.getInt(key, 0) + 1).apply()
    }

    fun top(ctx: Context, sub: String, min: Int = 2): List<String> = prefs(ctx).all
        .mapNotNull { (k, v) -> if (k.startsWith(sub + SEP) && v is Int && v >= min) k.substringAfter(SEP) to v else null }
        .sortedByDescending { it.second }
        .map { it.first }

    const val ALL_TAB = "\u0000all"

    fun tab(ctx: Context): String? = prefs(ctx).getString(TAB, null)

    fun keepTab(ctx: Context, id: String) {
        prefs(ctx).edit().putString(TAB, id).apply()
    }

    fun forget(ctx: Context, sub: String) {
        val p = prefs(ctx)
        p.edit().apply { p.all.keys.filter { it.startsWith(sub + SEP) }.forEach(::remove); if (p.getString(TAB, null) == sub) remove(TAB) }.apply()
    }
}
