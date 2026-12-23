package dev.yzewe.rynet.data

import android.content.Context
import android.os.Build
import org.json.JSONObject

object UiDebug {
    @Volatile
    var enabled = false

    private const val ROTATE_AT = 2L shl 20

    fun log(ctx: Context, ev: String, vararg kv: Pair<String, Any?>) {
        if (!enabled) return
        write(ctx, Diag.line(ev, kv))
    }

    fun device(): Array<Pair<String, Any?>> = arrayOf(
        "device" to "${Build.MANUFACTURER} ${Build.MODEL}",
        "brand" to Build.BRAND,
        "android" to "${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})",
        "rom" to Build.DISPLAY
    )

    @Synchronized
    private fun write(ctx: Context, o: JSONObject) = Diag.append(ctx, "ui", ROTATE_AT, o)
}
