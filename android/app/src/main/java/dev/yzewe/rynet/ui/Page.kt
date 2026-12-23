@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R

@Composable
fun PageScaffold(
    title: String,
    onBack: () -> Unit,
    floatingActionButton: @Composable () -> Unit = {},
    bottom: Dp = 64.dp,
    actions: @Composable RowScope.() -> Unit = {},
    list: LazyListState = rememberLazyListState(),
    overlay: @Composable BoxScope.() -> Unit = {},
    dots: Boolean = false,
    content: LazyListScope.() -> Unit
) {
    val contentFocus = remember { FocusRequester() }
    val bg = pageColor()
    val root = LocalPaneRoot.current
    var titleHeight by remember { mutableIntStateOf(0) }
    val collapsed by remember {
        derivedStateOf {
            when {
                list.firstVisibleItemIndex > 0 -> 1f
                titleHeight <= 0 -> 0f
                else -> (list.firstVisibleItemScrollOffset / titleHeight.toFloat()).coerceIn(0f, 1f)
            }
        }
    }
    if (!root) TitleSnap(list) { titleHeight }
    if (!root && LocalPane.current) RemoteStart(contentFocus)
    val field = if (dots) rememberDotFieldState() else null
    Box(Modifier.fillMaxSize().then(if (field != null) Modifier.background(bg).dotTouches(field) else Modifier)) {
        if (field != null) DotField(field, Modifier.fillMaxSize(), freeSpace(list))
        Scaffold(
            containerColor = if (field != null) Color.Transparent else bg,
            topBar = {
                PageTopBar(
                    title,
                    false,
                    onBack,
                    actions,
                    backModifier = Modifier.focusProperties { down = contentFocus },
                    titleAlpha = { if (root) 1f else ((collapsed - 0.35f) / 0.4f).coerceIn(0f, 1f) }
                )
            },
            floatingActionButton = floatingActionButton
        ) { pad ->
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
                LazyColumn(
                    state = list,
                    modifier = Modifier.widthIn(max = 640.dp).fillMaxSize().imePadding().focusRequester(contentFocus).focusGroup(),
                    contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = pad.calculateTopPadding(), bottom = pad.calculateBottomPadding() + bottom)
                ) {
                    if (!root) item(key = "page-title") {
                        Text(
                            title,
                            color = MaterialTheme.colorScheme.onSurface,
                            style = PageType.title,
                            modifier = Modifier
                                .onSizeChanged { titleHeight = it.height }
                                .padding(top = 34.dp, bottom = 11.dp)
                                .graphicsLayer { alpha = 1f - ((collapsed - 0.35f) / 0.4f).coerceIn(0f, 1f) }
                        )
                    }
                    content()
                }
            }
        }
        overlay()
    }
}

@Composable
private fun freeSpace(list: LazyListState): () -> Float {
    val room by remember(list) {
        derivedStateOf {
            val info = list.layoutInfo
            val last = info.visibleItemsInfo.lastOrNull()?.takeIf { it.index == info.totalItemsCount - 1 }
            val free = if (last == null) 0f else 1f - (last.offset + last.size - info.viewportStartOffset) / info.viewportSize.height.toFloat()
            if (free < 0.14f) 0f else (free * 1.3f).coerceAtMost(0.3f)
        }
    }
    val level by animateFloatAsState(room, MaterialTheme.motionScheme.slowSpatialSpec(), label = "dots")
    return { level }
}

@Composable
private fun TitleSnap(list: LazyListState, height: () -> Int) {
    LaunchedEffect(list) {
        snapshotFlow { Triple(list.isScrollInProgress, list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset) }
            .collect { (scrolling, index, offset) ->
                val h = height()
                if (scrolling || index != 0 || h <= 0 || offset <= 0 || offset >= h || !list.canScrollForward) return@collect
                val target = if (offset >= h / 2f) h else 0
                runCatching { list.animateScrollBy((target - offset).toFloat(), tween(TITLE_SNAP_MS, easing = FastOutSlowInEasing)) }
            }
    }
}

private const val TITLE_SNAP_MS = 140

@Composable
fun PageTopBar(
    title: String,
    showTitle: Boolean,
    onBack: () -> Unit,
    actions: @Composable RowScope.() -> Unit = {},
    titleModifier: Modifier = Modifier,
    backModifier: Modifier = Modifier,
    titleAlpha: (() -> Float)? = null
) {
    val c = MaterialTheme.colorScheme
    val shown by animateFloatAsState(if (showTitle) 1f else 0f, label = "barTitle")
    Row(
        Modifier
            .fillMaxWidth()
            .background(pageColor())
            .then(if (LocalPaneRoot.current) Modifier.wrapContentWidth().widthIn(max = 640.dp).fillMaxWidth() else Modifier)
            .statusBarsPadding()
            .padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 8.dp)
            .heightIn(min = 48.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        val root = LocalPaneRoot.current
        if (!root) CircleBack(onBack, backModifier)
        Text(
            title,
            color = c.onSurface,
            style = PageType.bar,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(start = if (root) 0.dp else 14.dp).weight(1f).then(titleModifier).graphicsLayer { alpha = titleAlpha?.invoke() ?: shown }
        )
        Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) { actions() }
    }
}

@Composable
fun CircleBack(onBack: () -> Unit, modifier: Modifier = Modifier) {
    val c = MaterialTheme.colorScheme
    val view = LocalView.current
    val src = remember { MutableInteractionSource() }
    Box(
        modifier
            .size(48.dp)
            .raised(CircleShape)
            .remoteFocus(src, CircleShape)
            .clip(CircleShape)
            .background(MaterialTheme.colorScheme.card)
            .clickable(interactionSource = src, indication = ripple()) {
                view.haptic(Haptic.Tap)
                onBack()
            },
        contentAlignment = Alignment.Center
    ) {
        Icon(Glyph.Back, contentDescription = stringResource(R.string.settings_back), tint = c.onSurface, modifier = Modifier.size(24.dp))
    }
}
