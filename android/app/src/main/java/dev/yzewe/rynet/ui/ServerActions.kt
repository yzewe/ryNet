@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Profile
import dev.yzewe.rynet.data.Service
import dev.yzewe.rynet.data.Services

class ServerEdit(val rename: (Profile, String) -> Unit, val remove: (Profile) -> Unit)

class ServerPrefs(val pinned: List<String>, val dns: Map<String, String>, val onPin: (Profile, Boolean) -> Unit, val onDns: (Profile, String) -> Unit, val source: (() -> String?)? = null, val sub: String? = null, val services: List<Service> = Services.DEFAULT)

@Composable
private fun RowScope.Tool(icon: ImageVector, text: String, container: Color = MaterialTheme.colorScheme.inner, content: Color = MaterialTheme.colorScheme.onSurface, onClick: () -> Unit) =
    PillButton(text, onClick, Modifier.weight(1f), accent = false, container = container, contentColor = content, leading = { Icon(icon, null, modifier = Modifier.size(20.dp)) })

@Composable
internal fun PrefActions(p: Profile, prefs: ServerPrefs) {
    var editing by remember { mutableStateOf(false) }
    val pinned = p.remarks in prefs.pinned
    val dns = prefs.dns[p.remarks].orEmpty()
    if (editing) ServerDnsDialog(p.name, dns, onConfirm = { prefs.onDns(p, it) }, onDismiss = { editing = false })
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Tool(
            Glyph.Pin,
            if (pinned) stringResource(R.string.servers_unpin) else stringResource(R.string.servers_pin),
            if (pinned) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.inner,
            if (pinned) MaterialTheme.colorScheme.onSecondaryContainer else MaterialTheme.colorScheme.onSurface
        ) { prefs.onPin(p, !pinned) }
        Tool(Glyph.Globe, dnsName(dns)) { editing = true }
    }
}

@Composable
internal fun EditActions(p: Profile, edit: ServerEdit, then: () -> Unit) {
    var renaming by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf(false) }
    if (renaming) {
        RenameDialog(p.remarks, onConfirm = {
            edit.rename(p, it)
            then()
        }, onDismiss = { renaming = false })
    }
    if (removing) {
        DeleteDialog(stringResource(R.string.servers_delete_server_q), stringResource(R.string.servers_will_be_deleted, p.name), stringResource(R.string.servers_delete), onConfirm = {
            edit.remove(p)
            then()
        }, onDismiss = { removing = false })
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Tool(Glyph.Edit, stringResource(R.string.servers_rename)) { renaming = true }
        Tool(Glyph.Delete, stringResource(R.string.servers_delete), content = MaterialTheme.colorScheme.error) { removing = true }
    }
}
