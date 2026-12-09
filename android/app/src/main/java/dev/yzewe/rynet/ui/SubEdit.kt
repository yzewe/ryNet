@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Sub
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.hostOf

val LocalSubEdit = staticCompositionLocalOf<((Sub) -> Unit)?> { null }

@Composable
fun SubEditDialog(
    sub: Sub,
    balancers: Boolean,
    split: Boolean,
    dedupe: Boolean,
    onDismiss: () -> Unit,
    onSave: (name: String?, url: String, split: Boolean, dedupe: Boolean, done: (String?) -> Unit) -> Unit
) {
    val host = hostOf(sub.info.url)
    val initialName = sub.name ?: sub.panelTitle.orEmpty()
    var name by rememberSaveable { mutableStateOf(initialName) }
    var url by rememberSaveable { mutableStateOf(sub.info.url) }
    var busy by rememberSaveable { mutableStateOf(false) }
    var failed by rememberSaveable { mutableStateOf<String?>(null) }
    var splitOn by rememberSaveable { mutableStateOf(split) }
    var dedupeOn by rememberSaveable { mutableStateOf(dedupe) }
    val view = LocalView.current
    val plugin = dev.yzewe.rynet.data.Plugins.idOf(sub.info.url) != null
    val valid = plugin || Subs.validUrl(url)
    val nameFocus = remember { FocusRequester() }
    val urlFocus = remember { FocusRequester() }

    fun save() {
        if (!valid || busy) return
        val typed = name.trim()
        val resolved = when {
            typed == initialName.trim() -> sub.name
            typed.isEmpty() || typed == sub.panelTitle -> null
            else -> typed
        }
        if (resolved == sub.name && Subs.sameUrl(Subs.withScheme(url), sub.info.url) && splitOn == split && dedupeOn == dedupe) return onDismiss()
        busy = true
        failed = null
        onSave(resolved, url.trim(), splitOn, dedupeOn) { error ->
            busy = false
            failed = error
            view.haptic(if (error == null) Haptic.Confirm else Haptic.Reject)
            if (error != null) view.post { runCatching { urlFocus.requestFocus() } }
        }
    }

    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        properties = DialogProperties(dismissOnClickOutside = !busy, dismissOnBackPress = !busy),
        icon = { Icon(Glyph.Edit, contentDescription = null) },
        title = { Text(stringResource(R.string.servers_subscription)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text(stringResource(R.string.servers_name)) },
                    placeholder = { Text(sub.panelTitle ?: host) },
                    singleLine = true,
                    enabled = !busy,
                    shape = MaterialTheme.shapes.large,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
                    trailingIcon = name.takeIf { it.isNotEmpty() }?.let {
                        {
                            IconButton(onClick = {
                                name = ""
                                runCatching { nameFocus.requestFocus() }
                            }, enabled = !busy) { Icon(Glyph.Close, stringResource(R.string.servers_clear)) }
                        }
                    },
                    modifier = Modifier.fillMaxWidth().focusRequester(nameFocus).remoteField(MaterialTheme.shapes.large)
                )
                if (!plugin) OutlinedTextField(
                    value = url,
                    onValueChange = {
                        url = it
                        failed = null
                    },
                    label = { Text(stringResource(R.string.servers_link)) },
                    maxLines = 4,
                    enabled = !busy,
                    isError = !valid || failed != null,
                    supportingText = (failed ?: stringResource(R.string.servers_needs_http).takeIf { !valid })?.let { t -> { Text(t) } },
                    shape = MaterialTheme.shapes.large,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Done),
                    keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { save() }),
                    modifier = Modifier.fillMaxWidth().focusRequester(urlFocus).remoteField(MaterialTheme.shapes.large)
                )
                if (balancers) SwitchRow(stringResource(R.string.servers_expand_balancers), stringResource(R.string.servers_expand_balancers_hint), splitOn, !busy) { splitOn = it }
                SwitchRow(stringResource(R.string.servers_hide_duplicates), stringResource(R.string.servers_hide_duplicates_hint), dedupeOn, !busy) { dedupeOn = it }
            }
        },
        confirmButton = {
            TextButton(onClick = ::save, enabled = valid && !busy) {
                AnimatedContent(busy, transitionSpec = { fadeIn() togetherWith fadeOut() }, contentAlignment = Alignment.Center, label = "save") { b ->
                    if (b) LoadingIndicator(Modifier.size(24.dp)) else Text(stringResource(R.string.servers_save))
                }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss, enabled = !busy) { Text(stringResource(R.string.servers_cancel)) } }
    )
}

@Composable
private fun SwitchRow(title: String, hint: String, checked: Boolean, enabled: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.large).toggleable(checked, enabled = enabled, role = Role.Switch, onValueChange = onChange)
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            Text(hint, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Spacer(Modifier.width(12.dp))
        Switch(checked = checked, onCheckedChange = null, enabled = enabled)
    }
}
