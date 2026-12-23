package dev.yzewe.rynet.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChangeIgnoreConsumed
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlin.math.abs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

internal class Reorder(private val list: LazyListState, private val scope: CoroutineScope) {
    var held by mutableStateOf<String?>(null)
        private set
    private var dragged by mutableStateOf<String?>(null)
    private var top by mutableFloatStateOf(0f)
    private val rest = Animatable(0f)
    internal var keys: List<String> = emptyList()
    internal var onMove: (Int, Int) -> Unit = { _, _ -> }
    internal var onDrop: () -> Unit = {}

    private fun row(key: String) = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == key }

    private fun shift(key: String): Float = when (key) {
        dragged -> row(key)?.let { top - it.offset } ?: 0f
        held -> rest.value
        else -> 0f
    }

    private fun start(key: String) {
        top = row(key)?.offset?.toFloat() ?: return
        dragged = key
        held = key
    }

    private fun drag(by: Float) {
        if (dragged == null) return
        top += by
        settle()
    }

    private fun drop() {
        val key = dragged ?: return
        val from = shift(key)
        dragged = null
        onDrop()
        scope.launch {
            rest.snapTo(from)
            rest.animateTo(0f, Springs.spatial())
            if (dragged == null && held == key) held = null
        }
    }

    private fun settle() {
        val key = dragged ?: return
        val from = keys.indexOf(key)
        val middle = top + (row(key)?.size ?: return) / 2f
        val rows = list.layoutInfo.visibleItemsInfo.mapNotNull { r -> keys.indexOf(r.key).takeIf { it >= 0 && it != from }?.let { it to r.offset + r.size / 2f } }
        val to = rows.filter { (i, center) -> i > from && center < middle }.maxOfOrNull { it.first }
            ?: rows.filter { (i, center) -> i < from && center > middle }.minOfOrNull { it.first }
            ?: return
        val first = list.firstVisibleItemIndex
        val offset = list.firstVisibleItemScrollOffset
        val edge = list.layoutInfo.visibleItemsInfo.firstOrNull()?.key
        onMove(from, to)
        if (edge == key || edge == keys.getOrNull(to)) list.requestScrollToItem(first, offset)
    }

    fun row(key: String, animated: Modifier): Modifier = if (held == key) Modifier.zIndex(1f).graphicsLayer { translationY = shift(key) } else animated

    fun handle(key: String): Modifier = Modifier.pointerInput(key) {
        detectDragGestures(onDragStart = { start(key) }, onDragEnd = ::drop, onDragCancel = ::drop) { change, by ->
            change.consume()
            drag(by.y)
        }
    }

    fun hold(key: String, onHold: (Offset) -> Unit, onPull: () -> Unit): Modifier = Modifier.pointerInput(key) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            val held = awaitLongPressOrCancellation(down.id) ?: return@awaitEachGesture
            held.consume()
            onHold(held.position)
            var way = 0f
            var pulled = false
            while (true) {
                val change = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == down.id } ?: break
                val by = change.positionChangeIgnoreConsumed().y
                change.consume()
                if (!change.pressed) break
                way += by
                if (pulled) {
                    drag(by)
                } else if (abs(way) > viewConfiguration.touchSlop) {
                    pulled = true
                    onPull()
                    start(key)
                    drag(way)
                }
            }
            if (pulled) drop()
        }
    }

    internal suspend fun follow(margin: Float) {
        val key = dragged ?: return
        while (dragged == key) {
            withFrameNanos { }
            val size = row(key)?.size ?: 0
            val info = list.layoutInfo
            val step = when {
                top + size > info.viewportEndOffset - margin && list.canScrollForward -> 14f
                top < info.viewportStartOffset + margin && list.canScrollBackward -> -14f
                else -> 0f
            }
            if (step != 0f) list.scrollBy(step)
            settle()
        }
    }
}

@Composable
internal fun rememberReorder(list: LazyListState, keys: List<String>, onMove: (Int, Int) -> Unit, onDrop: () -> Unit): Reorder {
    val scope = rememberCoroutineScope()
    val view = LocalView.current
    val move by rememberUpdatedState(onMove)
    val drop by rememberUpdatedState(onDrop)
    val margin = with(LocalDensity.current) { 48.dp.toPx() }
    val order = remember(list) { Reorder(list, scope) }
    order.keys = keys
    order.onMove = { from, to ->
        order.keys = order.keys.moved(from, to)
        move(from, to)
        view.haptic(Haptic.Segment)
    }
    order.onDrop = { drop() }
    LaunchedEffect(order.held) { order.follow(margin) }
    return order
}

internal fun <T> List<T>.moved(from: Int, to: Int): List<T> = toMutableList().apply { add(to, removeAt(from)) }
