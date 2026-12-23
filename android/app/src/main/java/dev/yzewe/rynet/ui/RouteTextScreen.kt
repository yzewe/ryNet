@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class, androidx.compose.material3.ExperimentalMaterial3Api::class)

package dev.yzewe.rynet.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R
import dev.yzewe.rynet.core.Native
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private val RULES_HINT: String
    @Composable get() = stringResource(R.string.rules_text_hint) + """
DOMAIN-KEYWORD,sber,DIRECT
GEOSITE,category-ads-all,REJECT
RULE-SET,https://example.com/list.txt,DIRECT"""

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun RouteTextScreen(initial: String, onSave: (String) -> Unit, onBack: () -> Unit) {
    var text by rememberSaveable { mutableStateOf(initial) }
    var note by rememberSaveable { mutableStateOf<String?>(null) }
    val clipboard = androidx.compose.ui.platform.LocalClipboardManager.current
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val res = LocalResources.current
    Scaffold(containerColor = pageColor(), topBar = { PageTopBar(stringResource(R.string.routes_own_text), true, onBack) }) { pad ->
        Column(Modifier.fillMaxSize().padding(pad).imePadding().padding(16.dp)) {
            androidx.compose.material3.OutlinedButton(
                onClick = {
                    val input = clipboard.getText()?.text?.trim().orEmpty()
                    scope.launch {
                        note = runCatching {
                            if (input.isEmpty()) error(res.getString(R.string.rules_text_clipboard_empty))
                            val r = withContext(Dispatchers.Default) { org.json.JSONObject(Native.importRules(input)) }
                            text = r.getString("rules")
                            val skipped = r.getJSONArray("skipped").length()
                            if (skipped == 0) {
                                res.getString(R.string.rules_text_imported)
                            } else {
                                res.getString(R.string.rules_text_imported_skipped, skipped)
                            }
                        }.getOrElse { it.message ?: res.getString(R.string.rules_text_parse_failed) }
                    }
                },
                modifier = Modifier.fillMaxWidth()
            ) { Text(stringResource(R.string.rules_text_import)) }
            note?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 6.dp)) }
            Spacer(Modifier.height(12.dp))
            OutlinedTextField(
                value = text,
                onValueChange = { text = it },
                placeholder = { Text(RULES_HINT, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall) },
                textStyle = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace),
                shape = MaterialTheme.shapes.large,
                modifier = Modifier.fillMaxWidth().weight(1f).remoteField(MaterialTheme.shapes.large)
            )
            Spacer(Modifier.height(12.dp))
            Button(onClick = { onSave(text) }, shapes = ButtonDefaults.shapes(), modifier = Modifier.fillMaxWidth().height(56.dp)) { Text(stringResource(R.string.rules_save)) }
        }
    }
}
