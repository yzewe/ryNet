@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.AppIcon
import dev.yzewe.rynet.data.SectionDivider
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.ThemeMode
import kotlin.math.abs

private val RADII = listOf(0, 4, 8, 12, 16, 20, 24, 28)

@Composable
fun AppearanceScreen(settings: Settings, onChange: (Settings) -> Unit, onBack: () -> Unit) {
    var iconSheet by remember { mutableStateOf(false) }
    val res = LocalResources.current
    PageScaffold(stringResource(R.string.settings_app_appearance), onBack = onBack) {
        item {
            Column {
                ChoiceBlock(stringResource(R.string.settings_theme), ThemeMode.entries, settings.theme, { res.getString(it.title) }) { onChange(settings.copy(theme = it)) }
                Group(
                    items = listOfNotNull(
                        Item(
                            Glyph.Wallpaper,
                            stringResource(R.string.settings_dynamic_colors),
                            stringResource(R.string.settings_dynamic_colors_summary),
                            settings.wallpaperColors
                        ) { onChange(settings.copy(wallpaperColors = !settings.wallpaperColors)) }.takeIf { HasWallpaperColors }
                    ),
                    after = {
                        if (HasWallpaperColors) {
                            Fold(!settings.wallpaperColors) { GroupCard { SeedSwatches(settings, onChange) } }
                        } else {
                            GroupCard { SeedSwatches(settings, onChange) }
                        }
                        SegmentDivider()
                        IconRow(iconSheet) { iconSheet = true }
                    }
                )
            }
        }
        item {
            Column {
                StepBlock(
                    stringResource(R.string.settings_card_corners),
                    RADII,
                    RADII.minBy { abs(it - settings.sectionRadius) },
                    { "$it dp" },
                    tick = { "$it" },
                    live = true
                ) { onChange(settings.copy(sectionRadius = it)) }
                BgPicker(settings.homeBg) { onChange(settings.copy(homeBg = it)) }
                ChoiceBlock(
                    stringResource(R.string.settings_group_spacing),
                    SectionDivider.entries,
                    settings.sectionDivider,
                    { res.getString(it.title) }
                ) { onChange(settings.copy(sectionDivider = it)) }
            }
        }
    }
    if (iconSheet) IconSheet(onDismiss = { iconSheet = false })
}

@Composable
private fun BgPicker(selected: dev.yzewe.rynet.data.HomeBg, onPick: (dev.yzewe.rynet.data.HomeBg) -> Unit) {
    val c = MaterialTheme.colorScheme
    val view = androidx.compose.ui.platform.LocalView.current
    BlockTitle(stringResource(R.string.settings_home_bg))
    androidx.compose.foundation.layout.Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(10.dp)) {
        dev.yzewe.rynet.data.HomeBg.entries.forEach { bg ->
            val on = bg == selected
            val ring by androidx.compose.animation.animateColorAsState(if (on) c.primary else c.outlineVariant.copy(alpha = 0.6f), label = "bgRing")
            val width = 3.dp
            Column(
                Modifier.weight(1f).clip(androidx.compose.foundation.shape.RoundedCornerShape(24.dp)).clickable {
                    view.haptic(Haptic.Segment)
                    onPick(bg)
                },
                horizontalAlignment = androidx.compose.ui.Alignment.CenterHorizontally
            ) {
                val shape = androidx.compose.foundation.shape.RoundedCornerShape(22.dp)
                Box(
                    Modifier
                        .fillMaxWidth()
                        .aspectRatio(0.72f)
                        .border(width, ring, shape)
                        .padding(5.dp)
                        .clip(androidx.compose.foundation.shape.RoundedCornerShape(17.dp))
                ) { HomeBgSample(bg, Modifier.fillMaxSize()) }
                Text(stringResource(bg.title), style = MaterialTheme.typography.labelLarge, color = if (on) c.primary else c.onSurfaceVariant, modifier = Modifier.padding(top = 8.dp))
            }
        }
    }
}

@Composable
private fun IconRow(sheetOpen: Boolean, onClick: () -> Unit) {
    val ctx = LocalContext.current
    val view = LocalView.current
    val src = remember { MutableInteractionSource() }
    val icon = remember(sheetOpen) { AppIcon.current(ctx) }
    SettingsRow(
        shape = RoundedCornerShape(Segments.Inner),
        onClick = {
            view.haptic(Haptic.Tap)
            onClick()
        },
        leading = { RowIcon(Glyph.Apps, src) },
        title = stringResource(R.string.settings_icon),
        summary = stringResource(icon.title),
        interactionSource = src
    ) {
        AnimatedContent(
            targetState = icon,
            transitionSpec = { (fadeIn(Springs.effects()) + scaleIn(Springs.bouncy(), 0.6f)) togetherWith (fadeOut(Springs.effects()) + scaleOut(targetScale = 0.6f)) },
            label = "appIcon"
        ) { AppIconImage(it, 36.dp) }
    }
}
