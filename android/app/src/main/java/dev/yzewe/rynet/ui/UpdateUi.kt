package dev.yzewe.rynet.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Update
import dev.yzewe.rynet.data.appVersion
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun UpdateSection() {
    val ctx = LocalContext.current
    if (ctx.resources.getBoolean(R.bool.play)) return
    val scope = rememberCoroutineScope()
    val version = remember { ctx.appVersion().orEmpty() }
    var release by remember { mutableStateOf<Update.Release?>(null) }
    var busy by remember { mutableStateOf(false) }
    var note by remember { mutableStateOf<String?>(null) }

    fun fail(e: Throwable) {
        note = ctx.getString(R.string.settings_update_failed, e.message ?: e.javaClass.simpleName)
    }

    val found = release
    Header(stringResource(R.string.settings_update))
    Group(
        listOf(
            Item(
                Glyph.Download,
                if (found == null) stringResource(R.string.settings_update_check) else stringResource(R.string.settings_update_install, found.version),
                if (found == null) stringResource(R.string.settings_version, version) else stringResource(R.string.settings_update_available, version),
                action = true,
                busy = busy
            ) {
                note = null
                if (busy) {
                } else if (found == null) {
                    busy = true
                    scope.launch {
                        runCatching { withContext(Dispatchers.IO) { Update.check(ctx) } }
                            .onSuccess { r ->
                                release = r
                                if (r == null) note = ctx.getString(R.string.settings_update_latest)
                            }
                            .onFailure(::fail)
                        busy = false
                    }
                } else if (!Update.canInstall(ctx)) {
                    note = ctx.getString(R.string.settings_update_allow)
                    runCatching { ctx.startActivity(Update.permissionIntent(ctx)) }
                } else {
                    busy = true
                    note = ctx.getString(R.string.settings_update_downloading)
                    scope.launch {
                        runCatching {
                            val file = withContext(Dispatchers.IO) {
                                var last = -1
                                Update.download(ctx, found) { f ->
                                    val pct = (f * 100).toInt()
                                    if (f >= 0 && pct != last) {
                                        last = pct
                                        note = ctx.getString(R.string.settings_update_progress, pct)
                                    }
                                }
                            }
                            note = null
                            Update.install(ctx, file)
                        }.onFailure(::fail)
                        busy = false
                    }
                }
            }
        )
    )
    found?.news?.let { news ->
        Text(stringResource(R.string.settings_update_news), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(start = 12.dp, top = 12.dp))
        Column(Modifier.padding(start = 12.dp, top = 4.dp).heightIn(max = 220.dp).verticalScroll(rememberScrollState())) {
            Text(news.text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        news.link?.let { link ->
            TextButton({ ctx.openLink(link) }) { Text(stringResource(R.string.settings_update_open_post)) }
        }
    }
    NoteText(note)
}
