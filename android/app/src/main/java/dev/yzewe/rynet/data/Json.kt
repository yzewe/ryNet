package dev.yzewe.rynet.data

import org.json.JSONArray
import org.json.JSONObject

internal fun jsonOrNull(text: String?): JSONObject? = text?.let { runCatching { JSONObject(it) }.getOrNull() }

internal fun JSONArray?.strings(): List<String> = this?.let { a -> (0 until a.length()).map(a::optString) }.orEmpty()

internal fun JSONArray?.names(): List<String> = strings().filter(String::isNotEmpty)

internal fun JSONArray?.objects(): List<JSONObject> = this?.let { a -> (0 until a.length()).mapNotNull(a::optJSONObject) }.orEmpty()

internal fun JSONObject.text(key: String): String? = optString(key).takeIf { !isNull(key) && it.isNotBlank() }

internal fun <T> JSONObject?.entries(read: JSONObject.(String) -> T): Map<String, T> = this?.let { o -> o.keys().asSequence().associateWith { o.read(it) } }.orEmpty()

internal fun JSONObject?.texts(): Map<String, String> = entries { optString(it) }.filterValues(String::isNotBlank)

internal fun JSONObject?.lists(): Map<String, List<String>> = entries { optJSONArray(it).names() }.filterValues { it.isNotEmpty() }
