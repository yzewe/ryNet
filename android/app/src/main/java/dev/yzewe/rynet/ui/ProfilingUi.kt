package dev.yzewe.rynet.ui

import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Profiling
import dev.yzewe.rynet.vpn.RynetService
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val DUMP_TYPE = "application/octet-stream"

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ProfilingSection(vpnOn: Boolean, extra: List<Item> = emptyList()) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    var dumping by remember { mutableStateOf(false) }
    var tracing by remember { mutableStateOf(Profiling.isTracing) }
    var note by remember { mutableStateOf<String?>(null) }

    fun dump() {
        dumping = true
        note = null
        scope.launch {
            val files = withContext(Dispatchers.IO) {
                Profiling.clean(ctx)
                val stamp = Profiling.stamp()
                val ui = File(Profiling.exportDir(ctx), "rynet-ui-$stamp.hprof")
                val core = File(Profiling.exportDir(ctx), "rynet-core-$stamp.hprof")
                if (vpnOn) RynetService.dumpHeap(ctx, core.path)
                Profiling.dumpHeap(ui)
                if (vpnOn) repeat(60) { if (!core.exists()) delay(500) }
                listOf(ui, core).filter { it.exists() }
            }
            dumping = false
            if (files.isEmpty()) note = ctx.getString(R.string.settings_prof_dump_failed) else ctx.shareFiles(files, ctx.getString(R.string.settings_prof_dump_chooser), DUMP_TYPE)
        }
    }

    fun trace() {
        if (!tracing) {
            Profiling.clean(ctx)
            runCatching { Profiling.startTrace(ctx) }
                .onSuccess {
                    tracing = true
                    note = ctx.getString(R.string.settings_prof_tracing)
                }
                .onFailure { note = ctx.getString(R.string.settings_prof_trace_failed, it.message) }
        } else {
            val f = Profiling.stopTrace()
            tracing = false
            note = null
            if (f != null && f.exists()) ctx.shareFiles(listOf(f), ctx.getString(R.string.settings_prof_trace_chooser), DUMP_TYPE) else note = ctx.getString(R.string.settings_prof_trace_empty)
        }
    }

    Header(stringResource(R.string.settings_prof))
    Group(
        listOf(
            Item(
                Glyph.Memory,
                stringResource(R.string.settings_prof_dump),
                null,
                action = true,
                busy = dumping,
                enabled = !tracing,
                onClick = ::dump
            ),
            Item(
                Glyph.Timer,
                if (tracing) stringResource(R.string.settings_prof_stop) else stringResource(R.string.settings_prof_trace),
                null,
                action = true,
                enabled = !dumping,
                onClick = ::trace
            )
        ) + extra
    )
    NoteText(note)
}
