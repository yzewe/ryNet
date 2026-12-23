package dev.yzewe.rynet.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Backup
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.appVersion
import dev.yzewe.rynet.data.readLimited
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val MAX_FILE = 32 shl 20

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun BackupSection(onImported: (Settings) -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val version = remember { ctx.appVersion().orEmpty() }
    var note by remember { mutableStateOf<String?>(null) }
    var exportChoice by remember { mutableStateOf<Map<Backup.Part, String?>?>(null) }
    var exportParts by remember { mutableStateOf(emptySet<Backup.Part>()) }
    var snapshot by remember { mutableStateOf<Backup.Snapshot?>(null) }

    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        val parts = exportParts
        scope.launch {
            val r = withContext(Dispatchers.IO) {
                runCatching {
                    val bytes = Backup.export(ctx, parts, version)
                    ctx.contentResolver.openOutputStream(uri, "wt")!!.use { it.write(bytes) }
                }
            }
            note = r.fold({ ctx.getString(R.string.settings_backup_saved) }, { ctx.getString(R.string.settings_backup_save_failed, it.message) })
        }
    }
    val open = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val r = withContext(Dispatchers.IO) {
                runCatching {
                    Backup.read(ctx.contentResolver.openInputStream(uri)!!.readLimited(MAX_FILE) ?: error(ctx.getString(R.string.settings_backup_file_too_large)))
                }
            }
            r.onSuccess {
                snapshot = it
                note = null
            }.onFailure { note = (it as? Backup.Invalid)?.let { e -> ctx.getString(e.reason) } ?: it.message ?: ctx.getString(R.string.settings_backup_read_failed) }
        }
    }

    Header(stringResource(R.string.settings_backup))
    Group(
        listOf(
            Item(Glyph.Upload, stringResource(R.string.settings_backup_export), stringResource(R.string.settings_backup_export_summary), action = true) {
                scope.launch { exportChoice = withContext(Dispatchers.IO) { Backup.available(ctx) } }
            },
            Item(Glyph.Download, stringResource(R.string.settings_backup_import), stringResource(R.string.settings_backup_import_summary), action = true) {
                open.launch(arrayOf("*/*"))
            }
        )
    )
    NoteText(note)

    exportChoice?.let { choice ->
        PartsSheet(stringResource(R.string.settings_backup_export), choice, stringResource(R.string.settings_save), onConfirm = { parts ->
            exportParts = parts
            save.launch(Backup.fileName())
        }, onDismiss = { exportChoice = null })
    }
    snapshot?.let { snap ->
        PartsSheet(
            stringResource(R.string.settings_backup_import),
            snap.parts.keys.associateWith { snap.summary(ctx, it) },
            stringResource(R.string.settings_apply),
            onConfirm = { parts ->
                scope.launch {
                    val r = withContext(Dispatchers.IO) { runCatching { Backup.apply(ctx, snap, parts) } }
                    r.onSuccess { (_, new) ->
                        onImported(new)
                        note = ctx.getString(R.string.settings_backup_applied)
                    }.onFailure { note = ctx.getString(R.string.settings_backup_apply_failed, it.message) }
                }
            },
            onDismiss = { snapshot = null }
        )
    }
}

@Composable
private fun PartsSheet(
    title: String,
    parts: Map<Backup.Part, String?>,
    action: String,
    onConfirm: (Set<Backup.Part>) -> Unit,
    onDismiss: () -> Unit
) {
    var chosen by remember { mutableStateOf(parts.keys) }
    var close by remember { mutableLongStateOf(0L) }
    var then by remember { mutableStateOf<(() -> Unit)?>(null) }
    AppSheet(
        title = title,
        onDismiss = {
            then?.invoke()
            onDismiss()
        },
        dismissRequestId = close,
        footer = {
            Row(Modifier.sheetFooter()) {
                PillButton(action, {
                    val picked = chosen
                    then = { onConfirm(picked) }
                    close++
                }, Modifier.weight(1f), enabled = chosen.isNotEmpty())
            }
        }
    ) {
        Column(Modifier.padding(horizontal = 16.dp)) {
            parts.forEach { (p, summary) ->
                val on = p in chosen
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clip(MaterialTheme.shapes.large)
                        .toggleable(on, role = Role.Checkbox) { chosen = if (it) chosen + p else chosen - p }
                        .padding(horizontal = 8.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Checkbox(checked = on, onCheckedChange = null)
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text(stringResource(p.title), style = MaterialTheme.typography.bodyLarge)
                        summary?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) }
                    }
                }
            }
        }
    }
}
