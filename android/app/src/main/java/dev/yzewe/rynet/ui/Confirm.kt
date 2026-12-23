package dev.yzewe.rynet.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Endpoints
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.hostOf

@Composable
fun DeleteDialog(title: String, text: String, confirmText: String, onConfirm: () -> Unit, onDismiss: () -> Unit, dismissText: String? = null) {
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(Glyph.Delete, contentDescription = null) },
        title = { Text(title) },
        text = { Text(text) },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                onConfirm()
            }) {
                Text(confirmText, color = MaterialTheme.colorScheme.error)
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(dismissText ?: stringResource(R.string.servers_cancel)) } }
    )
}

@Composable
fun RenameDialog(current: String, onConfirm: (String) -> Unit, onDismiss: () -> Unit) {
    var name by androidx.compose.runtime.saveable.rememberSaveable { androidx.compose.runtime.mutableStateOf(current) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.servers_name)) },
        text = {
            androidx.compose.material3.OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                singleLine = true,
                shape = MaterialTheme.shapes.large,
                modifier = Modifier.remoteField(MaterialTheme.shapes.large)
            )
        },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                onConfirm(name.trim())
            }, enabled = name.isNotBlank()) { Text(stringResource(R.string.servers_done)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.servers_cancel)) } }
    )
}

@Composable
fun ServerDnsDialog(name: String, current: String, onConfirm: (String) -> Unit, onDismiss: () -> Unit) {
    val presets = DNS_PRESETS + ("Google" to Endpoints.DNS_GOOGLE)
    var custom by androidx.compose.runtime.saveable.rememberSaveable { androidx.compose.runtime.mutableStateOf(current.isNotBlank() && presets.none { it.second == current }) }
    var choice by androidx.compose.runtime.saveable.rememberSaveable { androidx.compose.runtime.mutableStateOf(current) }
    var text by androidx.compose.runtime.saveable.rememberSaveable { androidx.compose.runtime.mutableStateOf(if (custom) current else "") }
    val valid = Settings.dnsList(text).let { it.isNotEmpty() && it.all(DNS_ADDRESS::matches) }
    val options = listOf("" to stringResource(R.string.servers_dns_as_in_settings)) + presets.map { it.second to it.first }
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(Glyph.Globe, contentDescription = null) },
        title = { Text(stringResource(R.string.servers_dns_for, name)) },
        text = {
            androidx.compose.foundation.layout.Column(Modifier.selectableGroup()) {
                val focus = androidx.compose.runtime.remember { androidx.compose.ui.focus.FocusRequester() }
                val focusManager = androidx.compose.ui.platform.LocalFocusManager.current
                for ((value, label) in options) {
                    DnsChoice(label, !custom && choice == value) {
                        custom = false
                        choice = value
                        focusManager.clearFocus()
                    }
                }
                DnsChoice(stringResource(R.string.servers_dns_custom), custom) {
                    custom = true
                    focus.requestFocus()
                }
                val dim by androidx.compose.animation.core.animateFloatAsState(if (custom) 1f else 0.38f, MaterialTheme.motionScheme.defaultEffectsSpec(), label = "dns field")
                androidx.compose.material3.OutlinedTextField(
                    value = text,
                    onValueChange = {
                        text = it
                        custom = true
                    },
                    placeholder = { Text("https://dns.example/dns-query") },
                    isError = custom && text.isNotBlank() && !valid,
                    maxLines = 3,
                    textStyle = MaterialTheme.typography.bodyLarge.copy(fontFamily = androidx.compose.ui.text.font.FontFamily.Monospace),
                    shape = MaterialTheme.shapes.large,
                    modifier = Modifier.fillMaxWidth().padding(top = 8.dp).alpha(dim).focusRequester(focus)
                        .onFocusChanged { if (it.isFocused) custom = true }.remoteField(MaterialTheme.shapes.large)
                )
            }
        },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                onConfirm(if (custom) text.trim() else choice)
            }, enabled = !custom || valid) { Text(stringResource(R.string.servers_done)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.servers_cancel)) } }
    )
}

@Composable
private fun DnsChoice(label: String, selected: Boolean, onClick: () -> Unit) {
    androidx.compose.foundation.layout.Row(
        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.large)
            .selectable(selected, onClick = onClick, role = androidx.compose.ui.semantics.Role.RadioButton)
            .padding(vertical = 4.dp),
        verticalAlignment = androidx.compose.ui.Alignment.CenterVertically
    ) {
        androidx.compose.material3.RadioButton(selected, onClick = null)
        androidx.compose.foundation.layout.Spacer(Modifier.width(8.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge)
    }
}

@Composable
fun SendLogsDialog(onConfirm: () -> Unit, onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(Glyph.Upload, contentDescription = null) },
        title = { Text(stringResource(R.string.servers_send_logs_title)) },
        text = {
            val uri = LocalUriHandler.current
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(
                    stringResource(R.string.servers_send_logs_text)
                )
                Text(
                    stringResource(R.string.servers_privacy_policy),
                    color = MaterialTheme.colorScheme.primary,
                    textDecoration = TextDecoration.Underline,
                    modifier = Modifier
                        .clip(MaterialTheme.shapes.small)
                        .clickable(role = Role.Button) { runCatching { uri.openUri(Endpoints.PRIVACY) } }
                        .padding(vertical = 2.dp)
                )
            }
        },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                onConfirm()
            }) { Text(stringResource(R.string.servers_turn_on)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.servers_cancel)) } }
    )
}

fun Settings.sendingLogs(on: Boolean) = copy(sendLogs = on, debugLog = on)

@Composable
fun AddServersDialog(text: String, switches: Boolean, onDismiss: () -> Unit, onConfirm: () -> Unit) {
    val found by androidx.compose.runtime.produceState<List<String>?>(null, text) {
        value = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { dev.yzewe.rynet.data.Local.preview(text) }
    }
    val list = found
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(Glyph.Link, contentDescription = null) },
        title = { Text(if ((list?.size ?: 1) == 1) stringResource(R.string.servers_add_server_q) else stringResource(R.string.servers_add_servers_q)) },
        text = {
            Text(
                when {
                    list == null -> "…"

                    list.isEmpty() -> stringResource(R.string.servers_not_server_link)

                    else -> (
                        list.take(5) +
                            listOfNotNull(
                                (list.size - 5).takeIf { it > 0 }?.let { stringResource(R.string.servers_and_more, it) },
                                stringResource(R.string.servers_vpn_will_switch).takeIf { switches }
                            )
                        ).joinToString("\n")
                }
            )
        },
        confirmButton = { if (!list.isNullOrEmpty()) TextButton(onClick = onConfirm) { Text(stringResource(R.string.servers_add)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.servers_cancel)) } }
    )
}

@Composable
fun AddLinkDialog(link: dev.yzewe.rynet.data.DeepLink.Target.Subscription, title: String?, exists: Boolean, onDismiss: () -> Unit, onConfirm: () -> Unit) {
    val host = hostOf(link.url)
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(Glyph.Link, contentDescription = null) },
        title = { Text(if (exists) stringResource(R.string.servers_sub_already_added) else stringResource(R.string.servers_add_sub_q)) },
        text = { Text(listOfNotNull(title ?: link.name, host).distinct().joinToString(" · ")) },
        confirmButton = { TextButton(onClick = onConfirm, modifier = Modifier.remoteFirst()) { Text(if (exists) stringResource(R.string.servers_update) else stringResource(R.string.servers_add)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.servers_cancel)) } }
    )
}
