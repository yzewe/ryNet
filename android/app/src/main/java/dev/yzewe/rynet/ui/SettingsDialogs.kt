@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class, androidx.compose.material3.ExperimentalMaterial3Api::class)

package dev.yzewe.rynet.ui

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.data.Hwid

private val URL = Regex("""^https?://[^\s/]+(/\S*)?$""")

@Composable
internal fun PingUrlDialog(current: String, onDismiss: () -> Unit, onSave: (String) -> Unit) = UrlDialog(
    R.string.settings_ping_url, R.string.settings_ping_url_hint, "http://www.gstatic.com/generate_204", 1..4, current, onDismiss, onSave
) { it.split(Regex("[\\s,;]+")).filter(String::isNotEmpty) }

@Composable
internal fun IpUrlDialog(current: String, onDismiss: () -> Unit, onSave: (String) -> Unit) = UrlDialog(
    R.string.settings_ping_ip_url, R.string.settings_ping_ip_url_hint, "https://ipwho.is/?fields=success,ip,country_code", 1..1, current, onDismiss, onSave
) { listOf(it.trim()) }

@Composable
private fun UrlDialog(@StringRes title: Int, @StringRes hint: Int, example: String, lines: IntRange, current: String, onDismiss: () -> Unit, onSave: (String) -> Unit, links: (String) -> List<String>) {
    var text by rememberSaveable { mutableStateOf(current) }
    val valid = text.isBlank() || links(text).all(URL::matches)
    AppSheet(
        stringResource(title),
        onDismiss,
        imePadding = true,
        footer = {
            SheetButtons {
                PillButton(stringResource(R.string.settings_default), { text = "" }, Modifier.weight(1f), accent = false)
                PillButton(stringResource(R.string.settings_save), { onSave(text.trim()) }, Modifier.weight(1f), enabled = valid)
            }
        }
    ) {
        MonoField(text, { text = it }, Modifier.padding(horizontal = 20.dp).padding(bottom = 8.dp), example, stringResource(hint), !valid, KeyboardType.Uri, lines)
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun HwidDialog(current: String, default: String, onDismiss: () -> Unit, onSave: (String) -> Unit) {
    var text by rememberSaveable { mutableStateOf(current.ifBlank { default }) }
    AppSheet(
        "HWID",
        onDismiss,
        imePadding = true,
        footer = {
            SheetButtons {
                PillButton(stringResource(R.string.settings_cancel), onDismiss, Modifier.weight(1f), accent = false)
                PillButton(stringResource(R.string.settings_save), { onSave(if (text == default) "" else text) }, Modifier.weight(1f), enabled = text.isNotBlank())
            }
        }
    ) {
        Column(Modifier.padding(horizontal = 20.dp).padding(bottom = 8.dp)) {
            Text(
                stringResource(R.string.settings_hwid_hint),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            Spacer(Modifier.height(16.dp))
            MonoField(text, { text = it.trim() })
            Spacer(Modifier.height(8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PillButton(stringResource(R.string.settings_hwid_random), { text = Hwid.random() }, Modifier.weight(1f), accent = false, height = ButtonDefaults.MinHeight)
                PillButton(stringResource(R.string.settings_default), { text = default }, Modifier.weight(1f), accent = false, height = ButtonDefaults.MinHeight)
            }
        }
    }
}
