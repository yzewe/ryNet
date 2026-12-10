package dev.yzewe.rynet.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToDown
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.exp
import kotlin.math.sin
import kotlin.math.sqrt

private fun cellHash(i: Int, j: Int): Float {
    var h = i * 374761393 + j * 668265263
    h = (h xor (h ushr 13)) * 1274126177
    return ((h xor (h ushr 16)) and 0xffff) / 65535f
}

private fun overshoot(t: Float): Float {
    if (t <= 0f) return 0f
    if (t >= 1f) return 1f
    val x = t - 1f
    return x * x * (3f * x + 2f) + 1f
}

internal class FieldRipple(val x: Float, val y: Float, val born: Long, val power: Float) {
    var dying = 0L
}

class DotFieldState {
    internal val ripples = ArrayList<FieldRipple>()
    internal var fx = 0f
    internal var fy = 0f
    internal var pressed = false
    internal var pressAt = 0L
    internal var lens = 0f

    fun ripple(x: Float, y: Float, power: Float = 1f, now: Long = android.os.SystemClock.uptimeMillis()) {
        val last = ripples.lastOrNull()
        if (last != null && now - last.born < 90 && (last.x - x) * (last.x - x) + (last.y - y) * (last.y - y) < 2500f) return
        val live = ripples.filter { it.dying == 0L }
        if (live.size >= MAX_RIPPLES) live.first().dying = now
        ripples.add(FieldRipple(x, y, now, power))
    }
}

private const val MAX_RIPPLES = 5
private const val DYING_MS = 420f
private const val RIPPLE_MS = 1800L
private const val HOLD_MS = 280L

private class FieldCache {
    var width = -1f
    var height = -1f
    var cols = 0
    var u = FloatArray(0)
    var edge = FloatArray(0)
}

fun Modifier.dotTouches(state: DotFieldState): Modifier = pointerInput(state) {
    awaitPointerEventScope {
        while (true) {
            val e = awaitPointerEvent(PointerEventPass.Initial)
            val p = e.changes.firstOrNull() ?: continue
            val now = android.os.SystemClock.uptimeMillis()
            if (p.changedToDown()) {
                state.ripple(p.position.x, p.position.y, 1f, now)
                state.pressAt = now
            }
            if (p.pressed) {
                state.fx = p.position.x
                state.fy = p.position.y
                state.pressed = true
            } else if (state.pressed) {
                state.pressed = false
                if (now - state.pressAt > HOLD_MS) state.ripple(p.position.x, p.position.y, 0.5f, now)
            }
        }
    }
}

@Composable
fun rememberDotFieldState() = remember { DotFieldState() }

@Composable
fun DotField(state: DotFieldState, modifier: Modifier = Modifier, height: Float = 0.42f) {
    val c = MaterialTheme.colorScheme
    val reveal = remember { Animatable(0f) }
    val now = remember { mutableLongStateOf(android.os.SystemClock.uptimeMillis()) }
    val cache = remember { FieldCache() }
    LaunchedEffect(Unit) { reveal.animateTo(1f, tween(2300, easing = FastOutSlowInEasing)) }
    LaunchedEffect(Unit) {
        var last = android.os.SystemClock.uptimeMillis()
        while (true) {
            withFrameMillis { }
            val t = android.os.SystemClock.uptimeMillis()
            val dt = (t - last).coerceIn(0L, 100L).toFloat()
            last = t
            val target = if (state.pressed) 1f else 0f
            state.lens += (target - state.lens) * (1f - exp(-dt / if (state.pressed) 70f else 220f))
            state.ripples.removeAll { t - it.born > RIPPLE_MS || it.dying != 0L && t - it.dying > DYING_MS }
            now.longValue = t
        }
    }
    val start = remember { android.os.SystemClock.uptimeMillis() }
    Canvas(modifier) {
        val step = 9.dp.toPx()
        val maxR = step * 0.4f
        val w = size.width
        val h = size.height
        if (cache.width != w || cache.height != h) {
            cache.width = w
            cache.height = h
            cache.cols = (w / step).toInt() + 1
            cache.u = FloatArray(cache.cols) { i -> (i * step + step / 2) / w }
            cache.edge = FloatArray(cache.cols) { i ->
                val u = cache.u[i]
                0.72f + 0.1f * sin(u * 7.3f + 0.6f) + 0.06f * sin(u * 17.1f + 2.1f)
            }
        }
        val cols = cache.cols
        val fieldH = h * height
        val first = ((h - fieldH) / step).toInt().coerceAtLeast(0)
        val rows = (h / step).toInt() + 1
        val t = now.longValue
        val r0 = reveal.value
        val phase = ((t - start) % 5200L) / 5200f * 2f * PI.toFloat()
        val ringSpeed = 0.55f * w / 1000f
        val ringWidth = 28.dp.toPx()
        val ringCut = ringWidth * 3f
        val lensAmt = state.lens
        val tx = state.fx
        val ty = state.fy
        val reach = 84.dp.toPx()
        val ripples = state.ripples.toTypedArray()
        val ages = FloatArray(ripples.size) { (t - ripples[it].born).toFloat() }
        val capR = step * 0.45f
        val left = c.primary
        val right = c.tertiary
        for (j in first until rows) {
            val y = j * step + step / 2
            val v = (h - y) / fieldH
            for (i in 0 until cols) {
                val depth = 1f - v / cache.edge[i]
                if (depth <= 0f) continue
                val x = i * step + step / 2
                val u = cache.u[i]
                val n = cellHash(i, j)
                val appear = overshoot(((r0 * 1.7f) - v * 1.2f - n * 0.25f) / 0.45f)
                if (appear <= 0f) continue
                var boost = 0f
                var px = 0f
                var py = 0f
                for (k in ripples.indices) {
                    val r = ripples[k]
                    val dx = x - r.x
                    val dy = y - r.y
                    val d = sqrt(dx * dx + dy * dy).coerceAtLeast(1f)
                    val off = d - ages[k] * ringSpeed
                    if (off > ringCut || off < -ringCut) continue
                    val q = off / ringWidth
                    val fade = (1f - ages[k] / RIPPLE_MS).coerceAtLeast(0f)
                    val out = if (r.dying == 0L) 1f else (1f - (t - r.dying) / DYING_MS).coerceIn(0f, 1f)
                    val g = exp(-q * q) * fade * fade * r.power * out * out
                    boost += 0.7f * g
                    val near = d / ringWidth
                    val push = g * step * 0.5f * (1f - exp(-near * near))
                    px += dx / d * push
                    py += dy / d * push
                }
                var lens = 1f
                if (lensAmt > 0.01f) {
                    val dx = x - tx
                    val dy = y - ty
                    val d = sqrt(dx * dx + dy * dy)
                    if (d < reach) {
                        val f0 = 1f - d / reach
                        val f = f0 * f0 * (3f - 2f * f0) * lensAmt
                        lens = 1f + 0.35f * f
                        px += dx * 0.22f * f
                        py += dy * 0.22f * f
                        boost += 0.35f * f
                    }
                }
                val wave = 1f + 0.2f * sin(phase + v * 7f - u * 3f) * depth
                val base = (0.3f + 0.7f * depth) * depth
                val r = (maxR * (base + boost * depth).coerceAtMost(1.2f) * lens * appear * wave).coerceAtMost(capR)
                if (r < 0.35f) continue
                val alpha = (0.4f + 0.32f * depth + boost * depth * 0.35f).coerceAtMost(0.9f)
                drawCircle(lerp(left, right, u).copy(alpha = alpha), r, Offset(x + px, y + py))
            }
        }
    }
}
