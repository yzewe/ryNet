package dev.yzewe.rynet.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import android.widget.Toast
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Endpoints

private const val SITE = "https://rynet.app"
private const val CHANNEL = "https://t.me/rynetapp"
private const val SOURCE = "https://github.com/yzewe/ryNet"

private fun versionLine(ctx: Context): String {
    val info = runCatching { ctx.packageManager.getPackageInfo(ctx.packageName, 0) }.getOrNull()
    @Suppress("DEPRECATION")
    val code = info?.let { if (Build.VERSION.SDK_INT >= 28) it.longVersionCode else it.versionCode.toLong() } ?: 0L
    return "${info?.versionName.orEmpty()} ($code)"
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun AboutScreen(onBack: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val ctx = LocalContext.current
    val uri = LocalUriHandler.current
    val view = LocalView.current
    val field = rememberDotFieldState()
    val motion = MaterialTheme.motionScheme
    val pop = remember { Animatable(0.4f) }
    val rise = remember { Animatable(0f) }
    LaunchedEffect(Unit) {
        pop.animateTo(1f, motion.slowSpatialSpec())
    }
    LaunchedEffect(Unit) {
        kotlinx.coroutines.delay(120)
        rise.animateTo(1f, motion.slowSpatialSpec())
    }
    val version = remember { versionLine(ctx) }
    val open: (String) -> Unit = { link -> runCatching { uri.openUri(link) } }
    val copy: () -> Unit = {
        val clip = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        clip?.setPrimaryClip(ClipData.newPlainText("ryNet", "ryNet $version · Android ${Build.VERSION.RELEASE}"))
        if (Build.VERSION.SDK_INT < 33) Toast.makeText(ctx, R.string.plugins_copied, Toast.LENGTH_SHORT).show()
        view.haptic(Haptic.Confirm)
    }
    Box(Modifier.fillMaxSize().background(c.page).dotTouches(field)) {
        DotField(field, Modifier.fillMaxSize())
        androidx.compose.foundation.layout.Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 32.dp),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            Row(Modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = 16.dp, vertical = 8.dp)) {
                CircleBack(onBack)
            }
            Text(
                stringResource(R.string.about_title),
                style = PageType.title,
                color = c.onSurface,
                modifier = Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 34.dp, bottom = 11.dp)
            )
            val src = remember { MutableInteractionSource() }
            Box(
                Modifier
                    .padding(top = 24.dp)
                    .graphicsLayer {
                        scaleX = pop.value
                        scaleY = pop.value
                    }
                    .size(136.dp)
                    .pressSquish(src, 0.9f)
                    .clip(CircleShape)
                    .background(c.surfaceContainerHigh)
                    .clickable(src, null) { view.haptic(Haptic.Confirm) },
                contentAlignment = Alignment.Center
            ) {
                Icon(painterResource(R.drawable.ic_shield), null, tint = c.primary, modifier = Modifier.size(76.dp))
            }
            Box(
                Modifier.padding(top = 24.dp).graphicsLayer {
                    alpha = rise.value.coerceIn(0f, 1f)
                    translationY = (1f - rise.value) * 40f
                }
            ) {
                Icon(painterResource(R.drawable.ic_wordmark), stringResource(R.string.app_name), tint = c.onSurface, modifier = Modifier.size(width = 115.1.dp, height = 47.75.dp))
            }
            Row(
                Modifier.padding(top = 16.dp, bottom = 28.dp).graphicsLayer {
                    alpha = rise.value.coerceIn(0f, 1f)
                    translationY = (1f - rise.value) * 60f
                },
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Pill(version, copy)
                Pill("GPL-3.0")
            }
            Box(Modifier.widthIn(max = 640.dp).padding(horizontal = 16.dp)) {
                Group(
                    listOf(
                        Item(Glyph.Globe, MaterialShapes.Cookie9Sided, stringResource(R.string.about_site), "rynet.app") { open(SITE) },
                        Item(Glyph.Megaphone, MaterialShapes.Cookie9Sided, stringResource(R.string.about_channel), "@ryNetApp") { open(CHANNEL) },
                        Item(Glyph.Code, MaterialShapes.Cookie9Sided, stringResource(R.string.about_source), "GitHub") { open(SOURCE) },
                    )
                )
            }
            Box(Modifier.widthIn(max = 640.dp).padding(horizontal = 16.dp)) {
                Group(listOf(Item(Glyph.Shield, MaterialShapes.Cookie9Sided, stringResource(R.string.about_privacy), null) { open(Endpoints.PRIVACY) }))
            }
            Spacer(Modifier.navigationBarsPadding())
        }
    }
}

@Composable
private fun Pill(text: String, onClick: (() -> Unit)? = null) {
    val c = MaterialTheme.colorScheme
    Surface(
        shape = CircleShape,
        color = c.surfaceContainerHigh,
        modifier = if (onClick != null) Modifier.clip(CircleShape).clickable(onClick = onClick) else Modifier
    ) {
        Text(text, style = MaterialTheme.typography.labelLarge, color = c.onSurface, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
    }
}
