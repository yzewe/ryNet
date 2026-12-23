package dev.yzewe.rynet.ui

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.drawscope.withTransform
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.sin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

internal fun wave(time: Float, delay: Float, length: Float, depth: Float): Float {
    if (time <= 0f || time >= 1f) return 1f
    val t = ((time - delay) / length).coerceIn(0f, 1f)
    return 1f + depth * sin(2f * PI.toFloat() * t) * (1f - t)
}

private val lines = HashMap<androidx.compose.ui.graphics.vector.ImageVector, List<Path>>()

private fun lineOf(icon: androidx.compose.ui.graphics.vector.ImageVector): List<Path> = lines.getOrPut(icon) { icon.subpaths() }

private val joins = HashMap<String, Path>()

private fun joined(key: String, parts: () -> List<Path>): Path = joins.getOrPut(key) { Path().apply { parts().forEach { addPath(it) } } }

private fun whole(icon: androidx.compose.ui.graphics.vector.ImageVector): Path = joined(icon.hashCode().toString()) { lineOf(icon) }

private fun DrawScope.innerStroke(shape: Path, tint: Color, fill: Float, w: Float = 2f) {
    clipPath(shape) { drawPath(shape, tint, style = Stroke(2f * w + fill * 22f, join = StrokeJoin.Round)) }
}

internal val PowerLive = Live(
    toggle = { on, p ->
        if (on) {
            p.a.animateTo(-1.8f, tween(90, easing = Decel))
            p.a.animateTo(3f, tween(70, easing = Accel))
            launch { p.a.animateTo(0f, spring(dampingRatio = 0.42f, stiffness = 600f)) }
            launch {
                p.b.animateTo(-0.16f, tween(60, easing = Decel))
                p.b.animateTo(0f, spring(dampingRatio = 0.38f, stiffness = 380f))
            }
            launch {
                p.d.animateTo(-60f, tween(70, easing = Decel))
                p.d.animateTo(0f, spring(dampingRatio = 0.45f, stiffness = 380f))
            }
            launch {
                delay(40)
                p.e.kick(420f, damping = 0.4f, stiffness = 320f)
            }
            delay(40)
            p.c.play(380)
        } else {
            launch { p.b.dip(-0.08f, ms = 90, damping = 0.55f, stiffness = 600f) }
            launch { p.d.dip(50f, ms = 100, damping = 0.55f, stiffness = 500f) }
            p.a.dip(-2.4f, ms = 90, damping = 0.55f, stiffness = 600f)
        }
    },
    tap = { p ->
        launch { p.d.dip(-40f, ms = 80, damping = 0.45f, stiffness = 420f) }
        p.a.dip(1.6f, ms = 80, damping = 0.4f, stiffness = 500f)
    },
    draw = { p, tint ->
        echo(tint, Offset(12f, 12f), p.c.value, 9f, 12f)
        val gap = (70f + p.d.value).coerceAtLeast(2f)
        val k = 1f + p.b.value - 0.08f * p.press.value
        rotate(p.e.value, Offset(12f, 12f)) {
            scale(k, k, Offset(12f, 12f)) {
                drawArc(tint, -90f + gap / 2f, 360f - gap, false, Offset(3f, 3f), Size(18f, 18f), style = Stroke(2f))
            }
        }
        val y = p.a.value + 2.2f * p.press.value
        drawRect(tint, Offset(11f, 2f + y), Size(2f, 10f))
    }
)

internal val AwakeLive = Live(
    toggle = { on, p ->
        if (on) {
            launch { p.fill.animateTo(1f, tween(460, easing = Decel)) }
            launch {
                delay(360)
                p.e.play(380)
            }
            p.d.dip(-0.08f, ms = 90, damping = 0.35f, stiffness = 480f)
        } else {
            launch { p.fill.animateTo(0f, tween(260, easing = Accel)) }
            p.d.dip(0.06f, ms = 100, damping = 0.45f, stiffness = 420f)
        }
    },
    tap = { p ->
        launch { p.e.play(360) }
        p.d.dip(-0.07f, ms = 80, damping = 0.35f, stiffness = 520f)
    },
    draw = { p, tint ->
        val fill = GlyphFill.of(Glyph.Awake)
        val line = whole(Glyph.Awake)
        val f = p.fill.value.coerceIn(0f, 1f)
        val top = 22f - 20f * f
        scale(1f - 0.4f * p.d.value, 1f + p.d.value - 0.08f * p.press.value, Offset(12f, 22f)) {
            clipRect(0f, -2f, 24f, top) { drawPath(line, tint) }
            if (fill != null && f > 0f) clipRect(0f, top, 24f, 26f) { drawPath(fill, tint) }
        }
        spark(tint, Offset(9f, 1.6f), -0.94f, -0.34f, p.e.value, length = 1.6f)
        spark(tint, Offset(15f, 1.6f), 0.94f, -0.34f, p.e.value, length = 1.6f)
    }
)

internal val BellLive = Live(
    toggle = { on, p ->
        if (on) {
            launch { p.fill.animateTo(1f, FillSpring) }
            launch { p.b.animateTo(-5f, tween(120)) }
            p.a.animateTo(-9f, tween(90, easing = Decel))
            launch {
                delay(120)
                p.c.play(560)
            }
            launch { p.a.kick(470f, damping = 0.24f, stiffness = 300f) }
            delay(60)
            p.b.kick(520f, damping = 0.22f, stiffness = 260f)
        } else {
            launch { p.fill.animateTo(0f, FillSpring) }
            launch { p.d.dip(-0.1f, ms = 80, damping = 0.4f, stiffness = 500f) }
            launch { p.a.kick(-190f, damping = 0.42f, stiffness = 700f) }
            delay(40)
            p.b.kick(-210f, damping = 0.42f, stiffness = 600f)
        }
    },
    tap = { p ->
        launch { p.c.play(520) }
        launch { p.a.kick(220f, damping = 0.24f, stiffness = 300f) }
        delay(60)
        p.b.kick(250f, damping = 0.24f, stiffness = 280f)
    },
    draw = { p, tint ->
        val parts = GlyphFill.parts(Glyph.Bell)
        val c = p.c.value
        for (k in 0..1) {
            val t = c * 1.4f - 0.4f * k
            if (t > 0f && t < 1f) {
                val r = 9f + 2.2f * easeOut(t)
                val tl = Offset(12f - r, 10f - r)
                val sz = Size(2 * r, 2 * r)
                val style = Stroke(1.7f, cap = StrokeCap.Round)
                drawArc(tint, 204f, 36f, false, tl, sz, alpha = 1f - t, style = style)
                drawArc(tint, -60f, 36f, false, tl, sz, alpha = 1f - t, style = style)
            }
        }
        if (parts.size < 2) return@Live
        val pivot = Offset(12f, 2f)
        val lean = -14f * p.press.value
        scale(1f - 0.5f * p.d.value, 1f + p.d.value, Offset(12f, 20f)) {
            rotate(p.b.value * 1.15f + lean * 1.4f, pivot) { drawPath(parts[1], tint) }
            rotate(p.a.value + lean, pivot) { ink(parts[0], tint, p.fill.value, w = 2f, r = 6f) }
        }
    }
)

internal val HeartLive = Live(
    toggle = { on, p ->
        if (on) {
            p.a.animateTo(-0.12f, tween(90, easing = Decel))
            launch { p.fill.animateTo(1f, spring(dampingRatio = 1f, stiffness = 380f)) }
            launch {
                delay(60)
                p.c.play(560)
            }
            p.a.animateTo(0f, spring(dampingRatio = 0.3f, stiffness = 420f), initialVelocity = 4.2f)
        } else {
            launch { p.fill.animateTo(0f, FillSpring) }
            launch { p.d.dip(1f, ms = 130, damping = 0.5f, stiffness = 360f) }
            p.a.dip(-0.18f, ms = 130, damping = 0.45f, stiffness = 360f)
        }
    },
    tap = { p ->
        launch { p.c.play(480) }
        p.a.animateTo(0f, spring(dampingRatio = 0.35f, stiffness = 460f), initialVelocity = 3f)
    },
    draw = { p, tint ->
        val heart = GlyphFill.of(Glyph.Heart) ?: return@Live
        val t = p.c.value
        if (t > 0f && t < 1f) {
            val r = 1f + 0.32f * easeOut(t)
            scale(r, r, Offset(12f, 12f)) { drawPath(heart, tint, alpha = 0.5f * (1f - t) * (1f - t), style = Stroke(1.4f / r)) }
        }
        val k = 1f + p.a.value - 0.16f * p.press.value
        translate(0f, p.d.value) {
            scale(k, k, Offset(12f, 12f)) {
                val f = p.fill.value.coerceIn(0f, 1f)
                if (f >= 0.999f) {
                    drawPath(heart, tint)
                } else {
                    ink(heart, tint, 0f, w = 2f, r = 6f)
                    if (f > 0.001f) scale(f, f, Offset(12f, 12.5f)) { drawPath(heart, tint) }
                }
            }
        }
    }
)

internal val BoltLive = Live(
    toggle = { on, p ->
        if (on) {
            p.d.snapTo(0f)
            launch {
                p.e.animateTo(-0.12f, tween(80, easing = Decel))
                p.e.animateTo(0.08f, tween(160))
                p.e.animateTo(-0.14f, tween(50))
                p.e.animateTo(0f, spring(dampingRatio = 0.35f, stiffness = 600f))
            }
            delay(80)
            p.a.animateTo(-1.6f, tween(80, easing = Decel))
            p.a.animateTo(0f, tween(80, easing = Accel))
            launch { p.fill.animateTo(1f, tween(260, easing = Decel)) }
            launch { p.c.play(400) }
            p.b.kick(36f, damping = 0.14f, stiffness = 1500f)
        } else {
            p.d.snapTo(1f)
            launch { p.fill.animateTo(0f, tween(320, easing = Accel)) }
            launch { p.e.dip(-0.1f, ms = 110, damping = 0.45f, stiffness = 500f) }
            p.a.dip(0.9f, ms = 110, damping = 0.5f, stiffness = 500f)
        }
    },
    tap = { p ->
        launch { p.c.play(400) }
        launch { p.e.dip(-0.12f, ms = 70, damping = 0.35f, stiffness = 600f) }
        p.b.kick(32f, damping = 0.14f, stiffness = 1500f)
    },
    draw = { p, tint ->
        val bolt = GlyphFill.of(Glyph.Bolt) ?: return@Live
        flash(tint, Offset(12f, 12f), p.c.value * 1.6f, 11f, 0.45f)
        translate(p.b.value, p.a.value) {
            scale(1f - 0.4f * p.e.value, 1f + p.e.value - 0.15f * p.press.value, Offset(12f, 22f)) {
                val f = p.fill.value.coerceIn(0f, 1f)
                if (f >= 0.999f) {
                    drawPath(bolt, tint)
                } else {
                    layer {
                        drawPath(bolt, tint, style = Stroke(4f, join = StrokeJoin.Round))
                        if (f > 0f) {
                            if (p.d.value < 0.5f) drawRect(tint, Offset(0f, 0f), Size(24f, 1f + 22f * f)) else drawRect(tint, Offset(0f, 23f - 22f * f), Size(24f, 24f))
                        }
                        keepInside(bolt)
                    }
                }
            }
        }
        spark(tint, Offset(5.4f, 16.6f), -0.9f, 0.45f, p.c.value)
        spark(tint, Offset(18.6f, 7.4f), 0.9f, -0.45f, p.c.value)
    }
)

internal val LinkLive = Live(
    glyph = 1f,
    toggle = { on, p ->
        if (on) {
            p.fill.animateTo(-1.4f, tween(120, easing = Decel))
            launch {
                delay(150)
                launch { p.a.kick(-160f, damping = 0.35f, stiffness = 420f) }
                p.c.play(360)
            }
            p.fill.animateTo(1f, spring(dampingRatio = 0.42f, stiffness = 360f))
        } else {
            launch { p.a.kick(-90f, damping = 0.35f, stiffness = 380f) }
            p.fill.animateTo(0f, spring(dampingRatio = 0.55f, stiffness = 320f))
        }
    },
    tap = { p ->
        p.fill.animateTo(-0.6f, tween(130, easing = Decel))
        launch {
            delay(120)
            launch { p.a.kick(-140f, damping = 0.35f, stiffness = 420f) }
            p.c.play(360)
        }
        p.fill.animateTo(1f, spring(dampingRatio = 0.42f, stiffness = 380f))
    },
    draw = { p, tint ->
        val parts = lineOf(Glyph.Link)
        if (parts.size < 3) return@Live
        val f = p.fill.value
        burst(tint, Offset(12f, 12f), p.c.value, 5.2f, 6.8f, floatArrayOf(-80f, -10f, 100f, 170f), length = 1.4f)
        val apart = (1f - f).coerceAtLeast(-1f) * 1.1f - 1f * p.press.value
        val fade = if (f < 0f) (0.35f + 0.65f * (1f + f / 1.4f)).coerceIn(0f, 1f) else 1f
        val ux = 0.7071f * apart
        translate(ux, -ux) { rotate(-p.a.value * 0.1f, Offset(15f, 9f)) { drawPath(parts[0], tint, alpha = fade) } }
        translate(-ux, ux) { rotate(-p.a.value * 0.1f, Offset(9f, 15f)) { drawPath(parts[1], tint, alpha = fade) } }
        val bar = f.coerceIn(0f, 1.15f)
        if (bar > 0.08f) {
            withTransform({
                rotate(45f, Offset(12f, 12f))
                scale(bar, 1f, Offset(12f, 12f))
                rotate(-45f, Offset(12f, 12f))
            }) { drawPath(parts[2], tint) }
        }
    }
)

internal val CutLive = Live(
    toggle = { on, p ->
        if (on) {
            snip(p)
        } else {
            launch { p.e.dip(-1.2f, ms = 90, damping = 0.55f, stiffness = 600f) }
            p.a.dip(12f, ms = 100, damping = 0.55f, stiffness = 600f)
        }
    },
    tap = { p -> snip(p) },
    draw = { p, tint ->
        val strip = p.d.value
        if (strip > 0f) drawLine(tint, Offset(17.6f, 12f), Offset(23.6f, 12f), strokeWidth = 1.6f, alpha = strip)
        val t = p.c.value
        if (t > 0f && t < 1f) {
            val x = 21f + 1.4f * easeOut(t)
            val y = 12f + 11f * t * t
            rotate(260f * t, Offset(x, y)) {
                drawLine(tint, Offset(x - 2f, y), Offset(x + 2f, y), strokeWidth = 1.6f, alpha = (1f - t * t).coerceIn(0f, 1f))
            }
        }
        val open = p.a.value + 22f * p.press.value
        val pivot = Offset(12f, 12f)
        val ring = Stroke(2f)
        translate(p.e.value, 0f) {
            layer {
                rotate(open / 2f, pivot) {
                    drawCircle(tint, 3f, Offset(6f, 6f), style = ring)
                    drawLine(tint, Offset(8.1f, 8.1f), Offset(20.6f, 20.6f), strokeWidth = 2f)
                }
                rotate(-open / 2f, pivot) {
                    drawCircle(tint, 3f, Offset(6f, 18f), style = ring)
                    drawLine(tint, Offset(8.1f, 15.9f), Offset(10.7f, 13.3f), strokeWidth = 2f)
                    drawLine(tint, Offset(13.5f, 10.5f), Offset(20.6f, 3.4f), strokeWidth = 2f)
                }
                drawCircle(Black, 0.55f, pivot, blendMode = BlendMode.DstOut)
            }
        }
    }
)

private suspend fun snip(p: Parts) = coroutineScope {
    launch { p.d.animateTo(1f, tween(110)) }
    launch { p.e.animateTo(2.2f, spring(dampingRatio = 0.7f, stiffness = 500f)) }
    p.a.animateTo(34f, tween(130, easing = Decel))
    p.a.animateTo(-46f, tween(70, easing = Accel))
    p.d.snapTo(0f)
    launch { p.c.play(520) }
    launch {
        delay(60)
        p.e.animateTo(0f, MainSpatial)
    }
    p.a.animateTo(0f, spring(dampingRatio = 0.38f, stiffness = 520f))
}

private object LockShape {
    val body by lazy { roundRect(3f, 10f, 21f, 22f, 1f) }
}

internal val LockLive = Live(
    rest = { f -> floatArrayOf(0f, 1f - f, 0f, 0f) },
    toggle = { on, p ->
        if (on) {
            launch { p.b.animateTo(0f, tween(180, easing = Accel)) }
            p.a.animateTo(0.9f, tween(90, easing = Decel))
            p.a.animateTo(-0.8f, tween(90, easing = Accel))
            launch { p.c.dip(-0.14f, ms = 50, damping = 0.32f, stiffness = 520f) }
            launch { p.d.play(360) }
            launch { p.fill.animateTo(1f, FillSpring) }
            p.a.animateTo(0f, spring(dampingRatio = 0.4f, stiffness = 600f))
        } else {
            launch { p.fill.animateTo(0f, FillSpring) }
            launch { p.b.animateTo(1f, tween(160, easing = Decel)) }
            launch { p.c.dip(0.06f, ms = 100, damping = 0.4f, stiffness = 420f) }
            p.a.animateTo(1.2f, tween(110, easing = Decel))
            p.a.animateTo(0f, spring(dampingRatio = 0.38f, stiffness = 420f))
        }
    },
    tap = { p ->
        p.a.animateTo(1f, tween(90, easing = Decel))
        p.a.animateTo(0f, spring(dampingRatio = 0.38f, stiffness = 480f))
    },
    draw = { p, tint ->
        val lift = p.a.value - 0.9f * p.press.value
        val leg = 10f - 3f * p.b.value.coerceIn(0f, 1f)
        translate(0f, -lift) {
            clipRect(0f, -4f, 24f, 10.5f + lift) {
                drawPath(
                    Path().apply {
                        moveTo(6f, leg)
                        lineTo(6f, 9f)
                        arcTo(Rect(6f, 3f, 18f, 15f), 180f, 180f, false)
                        lineTo(18f, 10.5f)
                    },
                    tint,
                    style = Stroke(2f)
                )
            }
        }
        spark(tint, Offset(4.6f, 5.4f), -0.8f, -0.6f, p.d.value, length = 1.8f, travel = 1.2f)
        spark(tint, Offset(19.4f, 5.4f), 0.8f, -0.6f, p.d.value, length = 1.8f, travel = 1.2f)
        scale(1f - 0.4f * p.c.value, 1f + p.c.value - 0.08f * p.press.value, Offset(12f, 22f)) {
            val f = p.fill.value.coerceIn(0f, 1f)
            layer {
                drawPath(LockShape.body, tint, style = Stroke(2f * (2f + f * 6f), join = StrokeJoin.Round))
                keepInside(LockShape.body)
                drawRect(tint, Offset(11f, 14f), Size(2f, 4f))
                if (f > 0f) drawRect(Black, Offset(12f - f, 16f - 2f * f), Size(2f * f, 4f * f), blendMode = BlendMode.DstOut)
            }
        }
    }
)

internal val WallpaperLive = Live(
    toggle = { on, p ->
        if (on) {
            launch { p.b.dip(0.06f, ms = 110, damping = 0.42f, stiffness = 300f) }
            p.c.animateTo(4.6f, tween(120, easing = Accel))
            launch {
                delay(170)
                launch { p.d.play(380) }
                p.e.dip(0.3f, ms = 90, damping = 0.4f, stiffness = 400f)
            }
            p.c.animateTo(0f, MainSpatial)
        } else {
            launch { p.b.dip(0.04f, ms = 120, damping = 0.5f, stiffness = 380f) }
            p.c.animateTo(3f, tween(170, easing = Accel))
            p.c.animateTo(0f, spring(dampingRatio = 0.55f, stiffness = 260f))
        }
    },
    tap = { p ->
        launch { p.d.play(360) }
        p.e.dip(0.3f, ms = 90, damping = 0.4f, stiffness = 400f)
    },
    draw = { p, tint ->
        val parts = lineOf(Glyph.Wallpaper)
        if (parts.size < 4) return@Live
        val sun = Offset(8f, 9f)
        val k = 1f - 0.06f * p.press.value - p.b.value
        scale(k, k, Offset(12f, 12f)) {
            drawPath(joined("wallpaper") { parts.subList(0, 3) }, tint)
            particles(tint, sun, p.d.value, floatArrayOf(-160f, -115f, -70f, -25f, 15f), 5f, radius = 0.9f)
            clipRect(3f, 4f, 21f, 20f) {
                translate(0f, p.c.value) {
                    val s = 1f + p.e.value
                    scale(s, s, sun) { drawPath(parts[3], tint) }
                }
            }
        }
    }
)

private val PulseX = floatArrayOf(1f, 6.2f, 9f, 15f, 17.8f, 23f)
private val PulseY = floatArrayOf(12f, 12f, 5f, 19f, 12f, 12f)

internal val PulseLive = Live(
    toggle = { on, p ->
        if (on) {
            launch { p.c.play(420) }
            launch { p.a.play(560) }
            p.b.animateTo(-0.35f, tween(80, easing = Decel))
            p.b.animateTo(0f, spring(dampingRatio = 0.35f, stiffness = 380f))
        } else {
            p.b.animateTo(-0.8f, tween(110, easing = Decel))
            p.b.animateTo(0f, spring(dampingRatio = 0.5f, stiffness = 500f))
        }
    },
    tap = { p ->
        launch { p.c.play(420) }
        p.a.play(560)
    },
    draw = { p, tint ->
        val k = 1f - 0.12f * p.press.value
        scale(k, k, Offset(12f, 12f)) {
            val base = 1f + p.b.value
            val w = p.a.value
            val n = PulseX.size
            val ys = FloatArray(n) {
                val bump = if (w > 0f && w < 1f) 0.9f * hump(((w - it * 0.12f) / 0.5f).coerceIn(0f, 1f)) else 0f
                12f + (PulseY[it] - 12f) * (base + bump)
            }
            val line = Path().apply {
                moveTo(PulseX[0], ys[0])
                for (i in 1 until n) lineTo(PulseX[i], ys[i])
            }
            drawPath(line, tint, style = Stroke(2f, join = StrokeJoin.Miter))
            val t = p.c.value
            if (t > 0f && t < 1f) {
                val lens = FloatArray(n - 1) { hypot(PulseX[it + 1] - PulseX[it], ys[it + 1] - ys[it]) }
                var left = lens.sum() * easeOut(t)
                var i = 0
                while (i < n - 2 && left > lens[i]) left -= lens[i++]
                val f = (left / lens[i]).coerceIn(0f, 1f)
                val dot = Offset(PulseX[i] + (PulseX[i + 1] - PulseX[i]) * f, ys[i] + (ys[i + 1] - ys[i]) * f)
                drawCircle(tint, 2.2f * (0.6f + 0.4f * hump(t)), dot, alpha = (1.6f - 1.6f * t).coerceIn(0f, 1f))
            }
        }
    }
)

internal val UploadLive = Live(
    toggle = { on, p ->
        if (on) {
            launchArrow(p)
        } else {
            launch { p.e.dip(-0.15f, ms = 130, damping = 0.4f, stiffness = 420f) }
            p.a.dip(2.2f, ms = 130, damping = 0.45f, stiffness = 420f)
        }
    },
    tap = { p -> launchArrow(p) },
    draw = { p, tint ->
        val parts = lineOf(Glyph.Upload)
        if (parts.size < 2) return@Live
        translate(0f, p.b.value + 0.6f * p.press.value) { drawPath(parts[0], tint) }
        clipRect(0f, 0f, 24f, 17.6f) {
            val y = p.a.value + 2f * p.press.value
            val t = p.c.value
            if (t > 0f && t < 1f) {
                val len = 4f * hump(t)
                for (x in floatArrayOf(7f, 17f)) drawLine(tint, Offset(x, 11f + y), Offset(x, 11f + y + len), strokeWidth = 1.4f, cap = StrokeCap.Round, alpha = 1f - t)
            }
            translate(0f, y) {
                scale(1f - 0.5f * p.e.value, 1f + p.e.value, Offset(12f, 16f)) { drawPath(parts[1], tint) }
            }
        }
    }
)

private suspend fun launchArrow(p: Parts) = coroutineScope {
    launch { p.a.animateTo(1.2f, tween(90, easing = Decel)) }
    p.e.animateTo(-0.14f, tween(90, easing = Decel))
    launch { p.e.animateTo(0.1f, tween(100)) }
    launch { p.b.kick(30f, damping = 0.38f, stiffness = 520f) }
    launch { p.c.play(300) }
    p.a.animateTo(-17f, tween(170, easing = Accel))
    p.e.snapTo(0f)
    p.a.snapTo(12f)
    p.a.animateTo(0f, spring(dampingRatio = 0.45f, stiffness = 300f))
}

internal val SendLive = Live(
    toggle = { on, p ->
        if (on) {
            loopTheLoop(p) { p.fill.animateTo(1f, FillSpring) }
        } else {
            launch { p.fill.animateTo(0f, FillSpring) }
            launch { p.e.dip(22f, ms = 90, damping = 0.5f, stiffness = 600f) }
            p.b.dip(-2.2f, ms = 90, damping = 0.5f, stiffness = 600f)
        }
    },
    tap = { p -> loopTheLoop(p) {} },
    draw = { p, tint ->
        val plane = GlyphFill.of(Glyph.Send) ?: return@Live
        val t = p.a.value.coerceIn(0f, 1f)
        val press = p.press.value
        if (t > 0f && t < 0.85f) {
            for (k in 1..5) {
                val tk = t - k * 0.07f
                if (tk <= 0f) break
                drawCircle(tint, 1f, loopPoint(tk), alpha = 0.75f * (1f - k / 6f))
            }
        }
        val pos = if (t > 0f && t < 1f) loopPoint(t) else Offset(12f, 12f)
        val k = 1f - 0.58f * hump(t)
        val heading = if (t > 0f && t < 1f) -360f * t else 0f
        translate(pos.x - 12f + p.b.value - 2.5f * press, pos.y - 12f + 2.5f * press) {
            rotate(heading + p.e.value, Offset(12f, 12f)) {
                scale(k * (1f - 0.12f * press), k, Offset(12f, 12f)) { ink(plane, tint, p.fill.value, w = 2f, r = 4f) }
            }
        }
    }
)

private fun loopPoint(t: Float): Offset {
    val th = rad(90f - 360f * t)
    return Offset(12f + 4.4f * cos(th), 7.6f + 4.4f * sin(th) + (12f - 7.6f - 4.4f))
}

private suspend fun loopTheLoop(p: Parts, fill: suspend () -> Unit) = coroutineScope {
    p.b.animateTo(-2.2f, tween(90, easing = Decel))
    launch { p.b.animateTo(0f, spring(dampingRatio = 0.6f, stiffness = 500f)) }
    launch {
        delay(260)
        fill()
    }
    p.a.snapTo(0f)
    p.a.animateTo(1f, tween(540, easing = FastOutSlowInEasing))
    p.a.snapTo(0f)
    launch { p.e.kick(-260f, damping = 0.35f, stiffness = 420f) }
    p.b.kick(26f, damping = 0.4f, stiffness = 500f)
}

private object RefreshShape {
    val head by lazy { path("M18.29,5.7C18.92,5.07 20,5.52 20,6.41V10c0,0.55 -0.45,1 -1,1H15.41c-0.89,0 -1.33,-1.08 -0.7,-1.71z") }
}

internal val RefreshLive = Live(
    toggle = { on, p ->
        if (on) {
            p.a.animateTo(-30f, tween(100, easing = Decel))
            launch {
                p.b.animateTo(160f, tween(240, easing = Decel))
                p.b.animateTo(0f, spring(dampingRatio = 0.55f, stiffness = 220f))
            }
            p.a.animateTo(360f, spring(dampingRatio = 0.62f, stiffness = 150f))
            p.a.snapTo(0f)
        } else {
            launch { p.b.dip(60f, ms = 150, damping = 0.5f, stiffness = 300f) }
            p.a.dip(-60f, ms = 150, damping = 0.45f, stiffness = 260f)
        }
    },
    tap = { p ->
        launch { p.b.dip(120f, ms = 200, damping = 0.55f, stiffness = 220f) }
        p.a.snapTo(0f)
        p.a.animateTo(360f, spring(dampingRatio = 0.62f, stiffness = 150f))
        p.a.snapTo(0f)
    },
    draw = { p, tint ->
        val b = (p.b.value + 60f * p.press.value).coerceIn(0f, 240f)
        val angle = p.a.value - 30f * p.press.value
        val lag = (p.a.velocity * 0.035f).coerceIn(-60f, 60f)
        for ((k, alpha) in listOf(2f to 0.14f, 1f to 0.28f)) {
            if (abs(lag) > 4f) rotate(angle - lag * k, Offset(12f, 12f)) { drawPath(RefreshShape.head, tint, alpha = alpha) }
        }
        rotate(angle, Offset(12f, 12f)) {
            drawArc(tint, 25f + b, 290f - b, false, Offset(4f, 4f), Size(16f, 16f), style = Stroke(2f, cap = StrokeCap.Butt))
            drawPath(RefreshShape.head, tint)
        }
    }
)

internal val PinLive = Live(
    toggle = { on, p ->
        if (on) {
            launch { p.b.animateTo(-16f, tween(110, easing = Decel)) }
            p.a.animateTo(-2f, tween(110, easing = Decel))
            p.a.animateTo(0.9f, tween(100, easing = Accel))
            launch { p.b.animateTo(0f, spring(dampingRatio = 0.4f, stiffness = 420f)) }
            launch { p.c.dip(-0.2f, ms = 50, damping = 0.32f, stiffness = 520f) }
            launch { p.d.play(340) }
            launch { p.fill.animateTo(1f, tween(170, easing = Decel)) }
            p.a.animateTo(0f, FastSpatial)
        } else {
            launch { p.fill.animateTo(0f, FillSpring) }
            launch { p.c.dip(0.08f, ms = 120, damping = 0.4f, stiffness = 420f) }
            launch { p.b.dip(14f, ms = 150, damping = 0.35f, stiffness = 300f) }
            p.a.dip(-2.2f, ms = 150, damping = 0.42f, stiffness = 380f)
        }
    },
    tap = { p ->
        launch { p.d.play(320) }
        p.a.dip(0.9f, ms = 90, damping = 0.4f, stiffness = 480f)
    },
    draw = { p, tint ->
        val pin = GlyphFill.of(Glyph.Pin) ?: return@Live
        val tip = Offset(4f, 20f)
        val sink = p.a.value + 1.4f * p.press.value
        spark(tint, Offset(2.8f, 18f), -0.6f, -0.8f, p.d.value, length = 1.6f, travel = 1.2f)
        spark(tint, Offset(6f, 21.2f), 0.8f, 0.6f, p.d.value, length = 1.6f, travel = 1.2f)
        translate(-0.7f * sink, 0.7f * sink) {
            rotate(p.b.value, tip) {
                scale(1f - 0.3f * p.c.value, 1f - 0.3f * p.c.value, Offset(15f, 9f)) { ink(pin, tint, p.fill.value, w = 2f, r = 4f) }
            }
        }
    }
)

internal val SpeedLive = Live(
    toggle = { on, p ->
        if (on) {
            p.a.animateTo(-140f, tween(130, easing = Decel))
            launch { p.fill.animateTo(1f, tween(380, easing = Decel)) }
            launch {
                delay(260)
                p.b.dip(0.1f, ms = 80, damping = 0.4f, stiffness = 500f)
            }
            p.a.animateTo(0f, spring(dampingRatio = 0.34f, stiffness = 300f))
        } else {
            launch { p.fill.animateTo(0f, tween(260, easing = Accel)) }
            p.a.animateTo(-70f, tween(160, easing = Accel))
            p.a.animateTo(0f, spring(dampingRatio = 0.45f, stiffness = 320f))
        }
    },
    tap = { p ->
        p.a.animateTo(-120f, tween(140, easing = Decel))
        p.a.animateTo(0f, spring(dampingRatio = 0.34f, stiffness = 300f))
    },
    draw = { p, tint ->
        val parts = lineOf(Glyph.Speed)
        if (parts.size < 3) return@Live
        val f = p.fill.value.coerceIn(0f, 1f)
        val k = 1f + p.b.value
        val c = Offset(12f, 12f)
        scale(k, k, c) {
            layer {
                if (f > 0f) {
                    drawCircle(tint, 10f * f, c)
                }
                drawPath(joined("speed") { parts.filterIndexed { i, _ -> i != 2 } }, tint)
                rotate(p.a.value - 30f * p.press.value, c) { drawPath(parts[2], tint, blendMode = if (f > 0f) BlendMode.Xor else BlendMode.SrcOver) }
            }
        }
    }
)

private object GridShape {
    val cells = listOf(Rect(4f, 5f, 11f, 11f), Rect(13f, 5f, 20f, 11f), Rect(4f, 13f, 11f, 19f), Rect(13f, 13f, 20f, 19f))
}

internal val GridLive = Live(
    rest = { f -> floatArrayOf(f, f, f, f) },
    toggle = { on, p ->
        if (on) launch { p.e.dip(0.08f, ms = 90, damping = 0.35f, stiffness = 420f) }
        delay(if (on) 70L else 0L)
        for ((i, ch) in listOf(p.a, p.b, p.d, p.c).withIndex()) {
            launch {
                delay(i * 60L)
                ch.animateTo(if (on) 1f else 0f, spring(dampingRatio = 1f, stiffness = 380f))
            }
        }
    },
    tap = { p ->
        p.fill.play(600)
        p.fill.snapTo(0f)
    },
    draw = { p, tint ->
        val fills = floatArrayOf(p.a.value, p.b.value, p.c.value, p.d.value)
        val order = intArrayOf(0, 1, 3, 2)
        val k = 1f - 0.08f * p.press.value - p.e.value
        val gap = fills.min().coerceIn(0f, 1f)
        val body: DrawScope.() -> Unit = {
            drawPath(whole(Glyph.Grid), tint)
            for (i in 0..3) {
                val r = GridShape.cells[i].inflate(0.4f * fills[i].coerceIn(0f, 1f))
                val s = fills[i].coerceIn(0f, 1.2f) * wave(p.fill.value, order[i] * 0.12f, 0.5f, -0.4f)
                if (s > 0.01f) scale(s, s, r.center) { drawRect(tint, r.topLeft, r.size) }
                else if (p.fill.value > 0f && p.fill.value < 1f) {
                    val g = 1f - wave(p.fill.value, order[i] * 0.12f, 0.5f, -0.6f)
                    if (g > 0f) scale(g, g, r.center) { drawRect(tint, r.topLeft, r.size, alpha = 0.5f) }
                }
            }
        }
        scale(k, k, Offset(12f, 12f)) {
            if (gap > 0f) {
                layer {
                    body()
                    drawRect(Black, Offset(12f - gap, 0f), Size(2f * gap, 24f), blendMode = BlendMode.DstOut)
                    drawRect(Black, Offset(0f, 12f - gap), Size(24f, 2f * gap), blendMode = BlendMode.DstOut)
                }
            } else {
                body()
            }
        }
    }
)

internal val SwapLive = Live(
    toggle = { on, p ->
        if (on) swapPlaces(p) else launch { p.c.dip(1.8f, ms = 80, damping = 0.5f, stiffness = 600f) }
    },
    tap = { p -> swapPlaces(p) },
    draw = { p, tint ->
        val parts = lineOf(Glyph.Swap)
        if (parts.size < 2) return@Live
        val back = 2f * p.press.value + p.c.value
        val c = Offset(12f, 12f)
        rotate(180f * p.a.value, c) { translate(-back, 0f) { drawPath(parts[0], tint) } }
        rotate(180f * p.b.value, c) { translate(back, 0f) { drawPath(parts[1], tint) } }
    }
)

private suspend fun swapPlaces(p: Parts) = coroutineScope {
    p.c.animateTo(2f, tween(90, easing = Decel))
    launch { p.c.animateTo(0f, spring(dampingRatio = 0.6f, stiffness = 500f)) }
    val top = launch { p.a.animateTo(1f, spring(dampingRatio = 0.55f, stiffness = 260f)) }
    delay(60)
    p.b.animateTo(1f, spring(dampingRatio = 0.55f, stiffness = 260f))
    top.join()
    p.a.snapTo(0f)
    p.b.snapTo(0f)
}

private val PaletteDots = listOf(Offset(7.5f, 10.5f), Offset(12f, 7.5f), Offset(16.5f, 10.5f))

internal val PaletteLive = Live(
    toggle = { _, _ -> },
    tap = { p ->
        launch { p.e.kick(-260f, damping = 0.4f, stiffness = 380f) }
        for ((i, ch) in listOf(p.a, p.b, p.c).withIndex()) {
            launch {
                delay(i * 70L)
                ch.play(380)
            }
        }
    },
    draw = { p, tint ->
        val glow = floatArrayOf(p.a.value, p.b.value, p.c.value)
        rotate(-24f * p.press.value + p.e.value, Offset(12f, 13f)) {
            drawPath(whole(Glyph.Palette), tint)
            for (i in 0..2) {
                val g = hump(glow[i])
                if (g > 0f) drawCircle(tint, 1.5f + 1.4f * g, PaletteDots[i], alpha = g)
            }
        }
    }
)

internal val GlobeLive = Live(
    toggle = { _, _ -> },
    tap = { p ->
        p.a.snapTo(0f)
        p.a.animateTo(1f, spring(dampingRatio = 0.7f, stiffness = 90f))
        p.a.snapTo(0f)
    },
    draw = { p, tint ->
        val k = 1f - 0.12f * p.press.value
        val c = Offset(12f, 12f)
        scale(k, k, c) {
            val t = p.a.value
            if (t <= 0f || t >= 1f) {
                drawPath(whole(Glyph.Globe), tint)
            } else {
                drawCircle(tint, 9f, c, style = Stroke(2f))
                val th = PI.toFloat() * t
                for (j in 0..1) {
                    val w = 9f * abs(cos(th + j * PI.toFloat() / 2f))
                    if (w > 0.4f) drawOval(tint, Offset(12f - w, 3f), Size(2f * w, 18f), style = Stroke(1.8f))
                }
                drawLine(tint, Offset(3f, 12f), Offset(21f, 12f), strokeWidth = 1.8f)
            }
        }
    }
)

private val FlagOutline = listOf(
    Offset(5f, 4f),
    Offset(12.4f, 4f),
    Offset(13.6f, 6f),
    Offset(20f, 6f),
    Offset(20f, 17f),
    Offset(13.6f, 17f),
    Offset(12.4f, 15f),
    Offset(5f, 15f)
)

private fun cloth(amp: Float, phase: Float, lift: Float): Path {
    fun at(o: Offset): Offset {
        val k = (o.x - 5f) / 15f
        return Offset(o.x, o.y + lift * (1f - 0.3f * k) + amp * k * sin(phase - (o.x - 5f) * 0.55f))
    }
    val pts = FlagOutline
    return Path().apply {
        val s = at(pts[0])
        moveTo(s.x, s.y)
        for (i in 1..pts.size) {
            val a = pts[i - 1]
            val b = pts[i % pts.size]
            val n = if (abs(b.x - a.x) > 1f) 6 else 1
            for (j in 1..n) at(a + (b - a) * (j / n.toFloat())).let { lineTo(it.x, it.y) }
        }
        close()
    }
}

private val FlagStill by lazy { cloth(0f, 0f, 0f) }

internal val FlagLive = Live(
    toggle = { on, p ->
        p.b.snapTo(0f)
        launch { p.fill.animateTo(if (on) 1f else 0f, FillSpring) }
        launch { p.b.animateTo(if (on) 4f * PI.toFloat() else 2f * PI.toFloat(), tween(if (on) 760 else 480, easing = LinearEasing)) }
        launch {
            p.a.snapTo(0f)
            p.a.animateTo(if (on) 1.5f else 0.8f, tween(120, easing = Decel))
            p.a.animateTo(0f, tween(if (on) 640 else 360, easing = FastOutSlowInEasing))
        }
        if (on) {
            p.c.animateTo(2.4f, tween(100, easing = Decel))
            p.c.animateTo(0f, spring(dampingRatio = 0.45f, stiffness = 380f))
        } else {
            p.c.dip(1.4f, ms = 140, damping = 0.55f, stiffness = 320f)
        }
    },
    tap = { p ->
        p.b.snapTo(0f)
        launch { p.b.animateTo(2f * PI.toFloat(), tween(520, easing = LinearEasing)) }
        p.a.animateTo(1f, tween(110, easing = Decel))
        p.a.animateTo(0f, tween(420, easing = FastOutSlowInEasing))
    },
    draw = { p, tint ->
        drawRect(tint, Offset(3f, 3f), Size(2f, 18f))
        val still = p.a.value == 0f && p.c.value == 0f && p.press.value == 0f
        val shape = if (still) FlagStill else cloth(p.a.value, p.b.value, p.c.value + 1.2f * p.press.value)
        innerStroke(shape, tint, p.fill.value.coerceIn(0f, 1f))
    }
)

internal val WifiLive = Live(
    toggle = { on, p ->
        val parts = listOf(p.a, p.b, p.c, p.d)
        if (on) {
            coroutineScope { for (ch in parts) launch { ch.animateTo(0.75f, tween(70, easing = Accel)) } }
            for ((i, ch) in parts.withIndex()) {
                launch {
                    delay(i * 70L)
                    ch.animateTo(0f, spring(dampingRatio = 0.5f, stiffness = 480f))
                }
            }
        } else {
            for ((i, ch) in parts.reversed().withIndex()) {
                launch {
                    delay(i * 60L)
                    ch.dip(0.6f, ms = 110, damping = 0.6f, stiffness = 420f)
                }
            }
        }
    },
    tap = { p ->
        for ((i, ch) in listOf(p.a, p.b, p.c, p.d).withIndex()) {
            launch {
                delay(i * 55L)
                ch.dip(0.35f, ms = 90, damping = 0.45f, stiffness = 480f)
            }
        }
    },
    draw = { p, tint ->
        val parts = lineOf(Glyph.Wifi)
        if (parts.size < 4) return@Live
        val pivot = Offset(12f, 21f)
        val k = 1f - 0.1f * p.press.value
        scale(k, k, pivot) {
            val hidden = floatArrayOf(p.d.value, p.c.value, p.b.value, p.a.value)
            for (i in 0..3) {
                val s = 1f - 0.4f * hidden[i]
                scale(s, s, pivot) { drawPath(parts[i], tint, alpha = (1f - hidden[i]).coerceIn(0f, 1f)) }
            }
        }
    }
)

private val TimerCenter = Offset(12f, 13f)
private val TimerDisc by lazy { Path().apply { addOval(Rect(TimerCenter, 9f)) } }
private val TimerHand by lazy { rect(11f, 8f, 13f, 14f) }
private val TimerBolt by lazy { path("M13 12V7.5L8 14H11V18.5L16 12H13Z") }

private fun DrawScope.stopwatch(tint: Color, button: Float) {
    drawCircle(tint, 8f, TimerCenter, style = Stroke(2f))
    drawRect(tint, Offset(8f, 1f + button), Size(8f, 2f))
    drawLine(tint, Offset(17.9f, 6.4f), Offset(19.4f, 4.9f), strokeWidth = 2f)
}

internal val TimerLive = Live(
    toggle = { on, p ->
        if (on) {
            p.b.animateTo(1.3f, tween(80, easing = Decel))
            launch { p.b.animateTo(0f, spring(dampingRatio = 0.4f, stiffness = 520f)) }
            launch { p.fill.animateTo(1f, tween(360, easing = Decel)) }
            launch {
                delay(120)
                p.c.play(420)
            }
            p.a.animateTo(360f, spring(dampingRatio = 0.55f, stiffness = 170f))
            p.a.snapTo(0f)
        } else {
            launch { p.fill.animateTo(0f, tween(260, easing = Accel)) }
            launch { p.b.dip(0.9f, ms = 80, damping = 0.5f, stiffness = 520f) }
            p.a.animateTo(-90f, tween(140, easing = Accel))
            p.a.animateTo(0f, spring(dampingRatio = 0.45f, stiffness = 320f))
        }
    },
    tap = { p ->
        launch { p.b.dip(1.1f, ms = 80, damping = 0.4f, stiffness = 520f) }
        p.a.animateTo(360f, spring(dampingRatio = 0.55f, stiffness = 170f))
        p.a.snapTo(0f)
    },
    draw = { p, tint ->
        val c = TimerCenter
        echo(tint, c, p.c.value, 9f, 11.4f)
        val k = 1f - 0.08f * p.press.value
        scale(k, k, c) {
            val f = p.fill.value.coerceIn(0f, 1f)
            layer {
                if (f > 0f) {
                    if (f >= 0.999f) {
                        drawPath(TimerDisc, tint)
                    } else {
                        layer {
                            drawCircle(tint, 9.5f * f, c)
                            keepInside(TimerDisc)
                        }
                    }
                }
                rotate(p.a.value + 25f * p.press.value, c) { drawPath(TimerHand, tint, blendMode = BlendMode.Xor) }
            }
            stopwatch(tint, p.b.value + 1.1f * p.press.value)
        }
    }
)

internal val TimerOffLive = Live(
    toggle = { on, p ->
        if (on) {
            launch { p.c.play(420) }
            p.a.dip(0.35f, ms = 90, damping = 0.35f, stiffness = 480f)
        } else {
            p.b.dip(0.9f, ms = 80, damping = 0.5f, stiffness = 520f)
        }
    },
    tap = { p ->
        launch { p.b.dip(1.1f, ms = 80, damping = 0.4f, stiffness = 520f) }
        launch { p.c.play(420) }
        p.a.dip(0.3f, ms = 90, damping = 0.35f, stiffness = 480f)
    },
    draw = { p, tint ->
        val c = TimerCenter
        flash(tint, c, p.c.value, 9f, 0.4f)
        val k = 1f - 0.08f * p.press.value
        scale(k, k, c) {
            stopwatch(tint, p.b.value + 1.1f * p.press.value)
            val s = 1f + p.a.value
            scale(s, s, c) { drawPath(TimerBolt, tint) }
        }
    }
)

private fun DrawScope.pingArcs(tint: Color, center: Offset, r: Float, width: Float = 1.6f, alpha: Float = 1f) {
    val tl = Offset(center.x - r, center.y - r)
    val sz = Size(2f * r, 2f * r)
    drawArc(tint, -45f, 90f, false, tl, sz, alpha = alpha, style = Stroke(width))
    drawArc(tint, 135f, 90f, false, tl, sz, alpha = alpha, style = Stroke(width))
}

internal val PingLive = Live(
    toggle = { _, _ -> },
    tap = { p ->
        launch { p.a.dip(-0.35f, ms = 70, damping = 0.4f, stiffness = 520f) }
        for ((i, ch) in listOf(p.b, p.d).withIndex()) {
            launch {
                delay(50L + i * 70L)
                ch.dip(1.3f, ms = 90, damping = 0.42f, stiffness = 460f)
            }
        }
        delay(150)
        p.c.play(460)
    },
    draw = { p, tint ->
        val parts = lineOf(Glyph.Ping)
        if (parts.size < 6) return@Live
        val c = Offset(12f, 10f)
        val t = p.c.value
        if (t > 0f && t < 1f) pingArcs(tint, c, 10.2f + 2.4f * easeOut(t), width = 1.6f * (1f - 0.5f * t), alpha = 0.7f * (1f - t))
        val pull = 0.9f * p.press.value
        drawPath(parts[5], tint)
        val s = 1f + p.a.value
        scale(s, s, c) { drawPath(parts[4], tint) }
        translate(-p.b.value + pull, 0f) { drawPath(parts[2], tint) }
        translate(p.b.value - pull, 0f) { drawPath(parts[3], tint) }
        translate(-p.d.value + pull, 0f) { drawPath(parts[0], tint) }
        translate(p.d.value - pull, 0f) { drawPath(parts[1], tint) }
    }
)

internal val TowerLive = Live(
    toggle = { on, p ->
        if (on) {
            launch { p.c.play(520) }
            for ((i, ch) in listOf(p.b, p.d).withIndex()) {
                launch {
                    delay(i * 80L)
                    ch.dip(1.2f, ms = 90, damping = 0.42f, stiffness = 460f)
                }
            }
            p.a.dip(-0.3f, ms = 70, damping = 0.4f, stiffness = 520f)
        } else {
            for ((i, ch) in listOf(p.d, p.b).withIndex()) {
                launch {
                    delay(i * 60L)
                    ch.dip(-0.9f, ms = 100, damping = 0.5f, stiffness = 460f)
                }
            }
        }
    },
    tap = { p ->
        launch { p.c.play(460) }
        p.a.dip(-0.3f, ms = 70, damping = 0.4f, stiffness = 520f)
    },
    draw = { p, tint ->
        val parts = lineOf(Glyph.Tower)
        if (parts.size < 7) return@Live
        val c = Offset(12f, 9.5f)
        val t = p.c.value
        if (t > 0f && t < 1f) pingArcs(tint, c, 9f + 3f * easeOut(t), alpha = 0.7f * (1f - t))
        drawPath(joined("tower") { parts.subList(0, 2) }, tint)
        val s = 1f + p.a.value
        scale(s, s, c) { drawPath(parts[2], tint) }
        val pull = 0.8f * p.press.value
        translate(-p.d.value + pull, 0f) { drawPath(parts[3], tint) }
        translate(p.d.value - pull, 0f) { drawPath(parts[4], tint) }
        translate(-p.b.value + pull, 0f) { drawPath(parts[5], tint) }
        translate(p.b.value - pull, 0f) { drawPath(parts[6], tint) }
    }
)

internal val IpCheckLive = Live(
    toggle = { _, _ -> },
    tap = { p ->
        launch {
            delay(150)
            p.c.play(460)
        }
        p.a.animateTo(-3.2f, tween(130, easing = Decel))
        p.a.animateTo(0f, tween(120, easing = Accel))
        launch { p.b.dip(0.16f, ms = 60, damping = 0.35f, stiffness = 520f) }
    },
    draw = { p, tint ->
        val t = p.c.value
        if (t > 0f && t < 1f) {
            val w = 3f + 6f * easeOut(t)
            drawOval(tint, Offset(12f - w, 22f - w * 0.3f), Size(2f * w, w * 0.6f), alpha = 0.6f * (1f - t), style = Stroke(1.4f))
        }
        translate(0f, p.a.value + 1.2f * p.press.value) {
            scale(1f + 0.5f * p.b.value, 1f - p.b.value, Offset(12f, 23f)) { drawPath(whole(Glyph.IpCheck), tint) }
        }
    }
)

internal val RulerLive = Live(
    toggle = { _, _ -> },
    tap = { p ->
        launch { p.c.play(520) }
        p.a.animateTo(0.3f, tween(160, easing = Decel))
        p.a.animateTo(0f, spring(dampingRatio = 0.32f, stiffness = 300f))
    },
    draw = { p, tint ->
        val c = Offset(12f, 12f)
        val k = 1f + p.a.value - 0.06f * p.press.value
        withTransform({
            rotate(-45f, c)
            scale(k, 1f - 0.4f * p.a.value, c)
            rotate(45f, c)
        }) { drawPath(whole(Glyph.Ruler), tint) }
        val t = p.c.value
        if (t > 0f && t < 1f) {
            for (i in 0..2) {
                val g = hump(((t - i * 0.18f) / 0.5f).coerceIn(0f, 1f))
                if (g <= 0f) continue
                val at = Offset(8.2f + i * 3.8f, 15.8f - i * 3.8f)
                drawCircle(tint, 1.4f * g, at, alpha = g)
            }
        }
    }
)

internal val EditLive = Live(
    toggle = { _, _ -> },
    tap = { p ->
        p.a.snapTo(0f)
        p.a.animateTo(1f, tween(520, easing = FastOutSlowInEasing))
        launch { p.b.play(360) }
        p.a.animateTo(0f, spring(dampingRatio = 0.6f, stiffness = 260f))
    },
    draw = { p, tint ->
        val t = p.a.value.coerceIn(0f, 1f)
        val fade = 1f - p.b.value
        if (t > 0.02f) {
            val trail = Path().apply {
                moveTo(3f, 21f)
                var x = 3f
                while (x <= 3f + 9f * t) {
                    lineTo(x, 21f - 0.9f * sin((x - 3f) * 0.9f))
                    x += 0.5f
                }
            }
            drawPath(trail, tint, alpha = 0.9f * fade, style = Stroke(1.6f, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
        val dx = 9f * t
        val dy = -0.9f * sin(dx * 0.9f) - 1.2f * p.press.value
        translate(dx, dy) {
            rotate(-8f * hump(t), Offset(4f, 20f)) { drawPath(whole(Glyph.Edit), tint) }
        }
    }
)
