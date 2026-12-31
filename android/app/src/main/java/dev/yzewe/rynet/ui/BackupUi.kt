package dev.yzewe.rynet.ui

import android.net.Uri
import android.widget.Toast
import java.io.File
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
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
import dev.yzewe.rynet.data.Profiling
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.appVersion
import dev.yzewe.rynet.data.readLimited
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val MAX_FILE = 32 shl 20

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun BackupSection(settings: Settings, onImported: (Settings) -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val version = remember { ctx.appVersion().orEmpty() }
    var note by remember { mutableStateOf<String?>(null) }
    var exportChoice by remember { mutableStateOf<Map<Backup.Part, String?>?>(null) }
    var exportParts by remember { mutableStateOf(emptySet<Backup.Part>()) }
    var reset by remember { mutableStateOf(false) }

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
            note = r.fold({ ctx.getString(R.string.settings_backup_saved) }, { ctx.getString(R.string.settings_backup_save_failed, it.reason(ctx, R.string.error_file)) })
        }
    }
    val restore = rememberRestore(onImported) { note = it }
    fun send(parts: Set<Backup.Part>) {
        scope.launch {
            withContext(Dispatchers.IO) {
                runCatching {
                    val dir = Profiling.exportDir(ctx)
                    dir.listFiles()?.filter { it.name.endsWith(".rynet") }?.forEach { it.delete() }
                    File(dir, Backup.fileName()).apply { writeBytes(Backup.export(ctx, parts, version)) }
                }
            }.onSuccess { ctx.shareFiles(listOf(it), ctx.getString(R.string.settings_backup), "application/octet-stream") }
                .onFailure { note = ctx.getString(R.string.settings_backup_save_failed, it.reason(ctx, R.string.error_file)) }
        }
    }

    Header(stringResource(R.string.settings_backup))
    Group(
        listOf(
            Item(Glyph.Upload, stringResource(R.string.settings_backup_export), stringResource(R.string.settings_backup_export_summary), action = true) {
                scope.launch { exportChoice = withContext(Dispatchers.IO) { Backup.available(ctx) } }
            },
            Item(Glyph.Download, stringResource(R.string.settings_backup_import), stringResource(R.string.settings_backup_import_summary), action = true, onClick = restore),
            Item(Glyph.Refresh, stringResource(R.string.settings_reset), stringResource(R.string.settings_reset_summary), action = true) { reset = true }
        )
    )
    NoteText(note)

    if (reset) {
        DeleteDialog(
            stringResource(R.string.settings_reset_title),
            stringResource(R.string.settings_reset_text),
            stringResource(R.string.settings_reset),
            onConfirm = {
                onImported(settings.reset())
                note = ctx.getString(R.string.settings_reset_done)
            },
            onDismiss = { reset = false },
            dismissText = stringResource(R.string.settings_cancel),
            icon = Glyph.Refresh
        )
    }

    exportChoice?.let { choice ->
        PartsSheet(stringResource(R.string.settings_backup_export), choice, stringResource(R.string.settings_backup_pick), onConfirm = { parts ->
            exportParts = parts
            save.launch(Backup.fileName())
        }, onDismiss = { exportChoice = null }, onShare = ::send)
    }
}

@Composable
internal fun rememberRestore(onImported: (Settings) -> Unit, onNote: (String?) -> Unit): () -> Unit {
    val read = rememberRead(onImported, onNote)
    val open = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> uri?.let(read) }
    return { open.launch(arrayOf("*/*")) }
}

@Composable
internal fun RestoreFile(file: Uri, onImported: (Settings) -> Unit) {
    val ctx = LocalContext.current
    var taken by rememberSaveable { mutableStateOf(false) }
    val read = rememberRead(onImported) { note -> note?.let { Toast.makeText(ctx, it, Toast.LENGTH_LONG).show() } }
    LaunchedEffect(file) {
        if (!taken) {
            taken = true
            read(file)
        }
    }
}

@Composable
private fun rememberRead(onImported: (Settings) -> Unit, onNote: (String?) -> Unit): (Uri) -> Unit {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    var snapshot by remember { mutableStateOf<Backup.Snapshot?>(null) }
    val read = { uri: Uri ->
        scope.launch {
            val r = withContext(Dispatchers.IO) {
                runCatching {
                    Backup.read(ctx.contentResolver.openInputStream(uri)!!.readLimited(MAX_FILE) ?: error(ctx.getString(R.string.settings_backup_file_too_large)))
                }
            }
            r.onSuccess {
                snapshot = it
                onNote(null)
            }.onFailure { onNote((it as? Backup.Invalid)?.let { e -> ctx.getString(e.reason) } ?: (it as? IllegalStateException)?.message ?: ctx.getString(R.string.settings_backup_read_failed)) }
        }
        Unit
    }
    snapshot?.let { snap ->
        PartsSheet(
            stringResource(R.string.settings_backup_import),
            snap.parts.keys.associateWith { snap.summary(ctx, it) },
            stringResource(R.string.settings_backup_restore),
            onConfirm = { parts ->
                scope.launch {
                    val r = withContext(Dispatchers.IO) { runCatching { Backup.apply(ctx, snap, parts) } }
                    r.onSuccess { (_, new) ->
                        onImported(new)
                        onNote(ctx.getString(R.string.settings_backup_applied))
                    }.onFailure { onNote(ctx.getString(R.string.settings_backup_apply_failed, it.reason(ctx, R.string.error_file))) }
                }
            },
            onDismiss = { snapshot = null },
            warning = stringResource(R.string.settings_backup_warning)
        )
    }
    return read
}

@Composable
private fun PartsSheet(
    title: String,
    parts: Map<Backup.Part, String?>,
    action: String,
    onConfirm: (Set<Backup.Part>) -> Unit,
    onDismiss: () -> Unit,
    warning: String? = null,
    onShare: ((Set<Backup.Part>) -> Unit)? = null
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
            fun leave(f: (Set<Backup.Part>) -> Unit) {
                val picked = chosen
                then = { f(picked) }
                close++
            }
            Row(Modifier.sheetFooter(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (onShare != null) PillButton(stringResource(R.string.settings_backup_share), { leave(onShare) }, Modifier.weight(1f), accent = false, enabled = chosen.isNotEmpty())
                PillButton(action, { leave(onConfirm) }, Modifier.weight(1f), enabled = chosen.isNotEmpty())
            }
        }
    ) {
        Column(Modifier.padding(horizontal = 16.dp)) {
            warning?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = 8.dp, end = 8.dp, bottom = 8.dp)) }
            parts.forEach { (p, summary) ->
                val on = p in chosen
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clip(Segments.Card)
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
