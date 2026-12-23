@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package dev.yzewe.rynet.ui

import android.content.res.Resources
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import dev.yzewe.rynet.R

internal data class ErrorReason(val title: String, val hint: String, val details: String?)

internal fun errorReason(res: Resources, message: String?): ErrorReason {
    val m = message.orEmpty().trim()
    val update = res.getString(R.string.connect_error_update_hint)
    val other = res.getString(R.string.connect_error_other_hint)
    val net = res.getString(R.string.connect_error_net_hint)
    val failed = res.getString(R.string.connect_error_failed)
    fun r(title: String, hint: String) = ErrorReason(title, hint, m.takeIf { it.isNotEmpty() && it != title })
    fun has(vararg s: String) = s.any { m.contains(it, ignoreCase = true) }
    return when {
        m.isEmpty() -> ErrorReason(failed, net, null)

        has("разрешения на VPN", "VPN permission") -> ErrorReason(res.getString(R.string.connect_error_vpn_busy), res.getString(R.string.connect_error_vpn_busy_hint), null)

        has("Не выбран сервер", "No server selected") -> ErrorReason(res.getString(R.string.connect_error_no_server), res.getString(R.string.connect_error_no_server_hint), null)

        has("ключ REALITY", "REALITY key") -> r(res.getString(R.string.connect_error_key), update)

        has("Неверный пароль", "неверный UUID", "Wrong password", "wrong UUID") -> r(res.getString(R.string.connect_error_password), update)

        has("Сертификат", "certificate") -> r(res.getString(R.string.connect_error_certificate), update)

        has("отказал в TLS", "не по TLS", "ошибкой HTTP", "HTTP/2", "не так, как ждали", "rejected TLS", "answer with TLS", "HTTP error", "Unexpected server reply") ->
            r(res.getString(R.string.connect_error_settings), update)

        has("Разрыв TLS", "блокировк", "TLS dropped", "blocking") -> r(res.getString(R.string.connect_error_blocking), res.getString(R.string.connect_error_blocking_hint))

        has("Таймаут", "Timeout") -> r(res.getString(R.string.connect_error_no_response), net)

        has("отклонил соединение", "refused the connection") -> r(res.getString(R.string.connect_error_refused), other)

        has("закрыл соединение", "оборвал поток", "Соединение прервано", "closed the connection", "dropped the stream", "Connection aborted") ->
            r(res.getString(R.string.connect_error_dropped), update)

        has("Нет сети", "Нет доступа к сети", "No network") -> r(res.getString(R.string.connect_error_no_network), res.getString(R.string.connect_error_no_network_hint))

        has("недоступен", "unreachable", "not available") -> r(res.getString(R.string.connect_error_unreachable), net)

        has("(DNS)") -> r(res.getString(R.string.connect_error_dns), res.getString(R.string.connect_error_dns_hint))

        has("Неправильная конфигурация", "Invalid configuration") -> r(res.getString(R.string.connect_error_misconfigured), update)

        has("Не поддерживается", "not supported") -> r(res.getString(R.string.connect_error_unsupported), other)

        has("Ядро остановилось", "Core stopped") -> r(res.getString(R.string.connect_error_interrupted), res.getString(R.string.connect_error_try_again))

        else -> {
            val head = m.substringBefore(": ").removePrefix("Ошибка").removePrefix("Error").trim().ifEmpty { failed }
            ErrorReason(head.replaceFirstChar { it.uppercase() }, net, m.takeIf { it != head })
        }
    }
}

@Composable
internal fun ConnectError(message: String?, onRetry: () -> Unit, onServers: (() -> Unit)?, modifier: Modifier = Modifier, align: Alignment.Horizontal = Alignment.CenterHorizontally) {
    val res = LocalResources.current
    val reason = remember(message, res) { errorReason(res, message) }
    Column(modifier.fillMaxWidth(), horizontalAlignment = align) {
        ReasonCard(reason)
        Spacer(Modifier.height(16.dp))
        RetryActions(onRetry, onServers)
    }
}

@Composable
internal fun RetryActions(onRetry: () -> Unit, onServers: (() -> Unit)?, modifier: Modifier = Modifier) {
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        PillButton(stringResource(R.string.connect_error_retry), onRetry, haptic = Haptic.Confirm, leading = { Icon(Glyph.Refresh, null, modifier = Modifier.size(22.dp)) })
        if (onServers != null) PillButton(stringResource(R.string.connect_error_another_server), onServers, accent = false)
    }
}

@Composable
private fun ReasonCard(reason: ErrorReason) {
    val c = MaterialTheme.colorScheme
    var open by rememberSaveable(reason) { mutableStateOf(false) }
    val turn by animateFloatAsState(if (open) 180f else 0f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "more")
    Column(
        Modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.extraLarge)
            .background(c.errorContainer)
            .padding(16.dp)
    ) {
        Row(verticalAlignment = Alignment.Top) {
            Icon(Glyph.Warning, null, tint = c.onErrorContainer, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(reason.title, style = MaterialTheme.typography.titleSmall, color = c.onErrorContainer)
                Text(reason.hint, style = MaterialTheme.typography.bodyMedium, color = c.onErrorContainer)
            }
        }
        val details = reason.details ?: return@Column
        AnimatedVisibility(open) {
            Text(
                details,
                style = MaterialTheme.typography.bodySmall,
                color = c.onErrorContainer,
                modifier = Modifier.padding(start = 32.dp, top = 8.dp)
            )
        }
        Row(
            Modifier
                .padding(start = 20.dp, top = 4.dp)
                .clip(MaterialTheme.shapes.small)
                .clickable(role = Role.Button, onClickLabel = if (open) stringResource(R.string.connect_error_hide) else stringResource(R.string.connect_error_details)) { open = !open }
                .padding(horizontal = 12.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            Text(if (open) stringResource(R.string.connect_error_hide) else stringResource(R.string.connect_error_details), style = MaterialTheme.typography.labelLarge, color = c.onErrorContainer)
            Icon(Glyph.ArrowDown, null, tint = c.onErrorContainer, modifier = Modifier.size(18.dp).rotate(turn))
        }
    }
}
