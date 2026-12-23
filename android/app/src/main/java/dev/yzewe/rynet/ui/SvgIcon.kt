package dev.yzewe.rynet.ui

import android.util.Xml
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.dp
import java.io.StringReader
import org.xmlpull.v1.XmlPullParser

object SvgIcon {
    private val cache = HashMap<String, ImageVector?>()

    fun of(svg: String): ImageVector? = synchronized(cache) { cache.getOrPut(svg) { runCatching { parse(svg) }.getOrNull() } }

    private fun num(s: String?): Float = s?.trim()?.removeSuffix("px")?.toFloatOrNull() ?: 0f

    private fun oval(a: (String) -> String?, rx: Float, ry: Float): String? {
        val cx = num(a("cx"))
        val cy = num(a("cy"))
        return if (rx > 0f && ry > 0f) "M${cx - rx},${cy}a$rx,$ry 0 1,0 ${2 * rx},0a$rx,$ry 0 1,0 ${-2 * rx},0z" else null
    }

    private fun shape(name: String, a: (String) -> String?): String? = when (name) {
        "path" -> a("d")
        "circle" -> num(a("r")).let { oval(a, it, it) }
        "ellipse" -> oval(a, num(a("rx")), num(a("ry")))
        "rect" -> {
            val x = num(a("x"))
            val y = num(a("y"))
            val w = num(a("width"))
            val h = num(a("height"))
            val r = minOf(num(a("rx") ?: a("ry")), w / 2, h / 2)
            when {
                w <= 0f || h <= 0f -> null
                r > 0f -> "M${x + r},${y}h${w - 2 * r}a$r,$r 0 0 1 $r,${r}v${h - 2 * r}a$r,$r 0 0 1 ${-r},${r}h${-(w - 2 * r)}a$r,$r 0 0 1 ${-r},${-r}v${-(h - 2 * r)}a$r,$r 0 0 1 $r,${-r}z"
                else -> "M$x,${y}h${w}v${h}h${-w}z"
            }
        }
        else -> null
    }

    private fun parse(svg: String): ImageVector? {
        val p = Xml.newPullParser()
        p.setFeature(XmlPullParser.FEATURE_PROCESS_NAMESPACES, false)
        p.setInput(StringReader(svg))
        var builder: ImageVector.Builder? = null
        var paths = 0
        while (p.next() != XmlPullParser.END_DOCUMENT) {
            if (p.eventType != XmlPullParser.START_TAG) continue
            val a: (String) -> String? = { n -> p.getAttributeValue(null, n) }
            if (p.name == "svg") {
                val box = a("viewBox")?.split(Regex("[\\s,]+"))?.mapNotNull { it.toFloatOrNull() }
                val w = box?.getOrNull(2) ?: num(a("width")).takeIf { it > 0f } ?: 24f
                val h = box?.getOrNull(3) ?: num(a("height")).takeIf { it > 0f } ?: 24f
                builder = ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = w, viewportHeight = h, autoMirror = false)
                continue
            }
            val b = builder ?: continue
            if (a("fill") == "none" && a("stroke") == null) continue
            val d = shape(p.name, a) ?: continue
            val nodes = runCatching { PathParser().parsePathString(d).toNodes() }.getOrNull() ?: continue
            val stroke = a("fill") == "none"
            b.addPath(
                pathData = nodes,
                pathFillType = if (a("fill-rule") == "evenodd" || a("clip-rule") == "evenodd") PathFillType.EvenOdd else PathFillType.NonZero,
                fill = if (stroke) null else SolidColor(Color.Black),
                stroke = if (stroke) SolidColor(Color.Black) else null,
                strokeLineWidth = num(a("stroke-width")).takeIf { it > 0f } ?: 1f
            )
            paths++
            if (paths > 64) break
        }
        return builder?.takeIf { paths > 0 }?.build()
    }
}
