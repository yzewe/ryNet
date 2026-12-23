package dev.yzewe.rynet.data

import android.content.Context
import dev.yzewe.rynet.Lang
import dev.yzewe.rynet.core.Native
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

object Plugins {
    data class Field(
        val key: String,
        val type: String,
        val label: String,
        val help: String,
        val placeholder: String,
        val default: Any?,
        val required: Boolean,
        val min: Long?,
        val max: Long?,
        val choices: List<Pair<String, String>>,
        val advanced: Boolean,
        val icon: String = "",
        val showIf: Pair<String, Any?>? = null,
    )

    data class Manifest(
        val id: String,
        val name: String,
        val version: String,
        val author: String,
        val homepage: String,
        val description: String,
        val kind: String,
        val carries: String,
        val protocols: List<String>,
        val schemes: List<String>,
        val hosts: List<String>,
        val memoryMb: Int,
        val storage: Boolean,
        val settings: List<Field>,
        val global: List<Field>,
        val servers: Boolean = false,
        val icon: String = "",
    )

    data class Info(
        val manifest: Manifest,
        val sha256: String,
        val size: Long,
        val enabled: Boolean,
        val denied: List<String>,
        val global: JSONObject,
        val dangerous: List<String>,
        val traps: Int,
        val connections: Long,
        val failures: Long,
        val lastError: String,
        val resting: Boolean,
        val secrets: List<String> = emptyList(),
    )

    data class Inspect(
        val manifest: Manifest,
        val sha256: String,
        val size: Long,
        val dangerous: List<String>,
        val newDangerous: List<String>,
        val installed: String?,
        val conflicts: List<String>,
    )

    data class LogLine(val time: Long, val level: Int, val message: String)

    const val MIME = "application/vnd.rynet.plugin"

    fun dir(ctx: Context): File = File(ctx.filesDir, "plugins")

    private fun call(op: String, arg: JSONObject = JSONObject(), bytes: ByteArray? = null): String = Native.plugins(op, arg.toString(), bytes)

    @Volatile private var ready = false

    private fun installed(ctx: Context): Boolean = dir(ctx).list().orEmpty().any { !it.startsWith(".") }

    fun init(ctx: Context, installing: Boolean = false): List<String> {
        if (!installing && !ready && !installed(ctx)) return emptyList()
        return runCatching {
            val arg = JSONObject().put("dir", dir(ctx).path)
            sealKey(ctx)?.let { arg.put("key", it) }
            JSONObject(call("init", arg)).optJSONArray("errors").strings()
        }.getOrElse { listOf(it.message.orEmpty()) }.also { ready = true }
    }

    fun ensure(ctx: Context) {
        if (!ready) init(ctx)
    }

    private const val KEY_ALIAS = "rynet-plugins"

    private fun sealKey(ctx: Context): String? = runCatching {
        val ks = java.security.KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val master = (ks.getKey(KEY_ALIAS, null) as? javax.crypto.SecretKey) ?: javax.crypto.KeyGenerator.getInstance(android.security.keystore.KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").run {
            init(
                android.security.keystore.KeyGenParameterSpec.Builder(KEY_ALIAS, android.security.keystore.KeyProperties.PURPOSE_ENCRYPT or android.security.keystore.KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(android.security.keystore.KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(android.security.keystore.KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(256)
                    .build()
            )
            generateKey()
        }
        val file = File(dir(ctx), ".key")
        val raw = if (file.exists()) {
            val b = file.readBytes()
            javax.crypto.Cipher.getInstance("AES/GCM/NoPadding").run {
                init(javax.crypto.Cipher.DECRYPT_MODE, master, javax.crypto.spec.GCMParameterSpec(128, b, 0, 12))
                doFinal(b, 12, b.size - 12)
            }
        } else {
            val k = ByteArray(32).also { java.security.SecureRandom().nextBytes(it) }
            val c = javax.crypto.Cipher.getInstance("AES/GCM/NoPadding").apply { init(javax.crypto.Cipher.ENCRYPT_MODE, master) }
            dir(ctx).mkdirs()
            val tmp = File(file.path + ".tmp")
            tmp.writeBytes(c.iv + c.doFinal(k))
            tmp.renameTo(file)
            k
        }
        raw.hex()
    }.getOrNull()

    const val SERVERS_SCHEME = "plugin://"

    fun serversUrl(id: String): String = SERVERS_SCHEME + id

    fun idOf(url: String): String? = url.takeIf { it.startsWith(SERVERS_SCHEME) }?.removePrefix(SERVERS_SCHEME)?.substringBefore('?')?.takeIf { it.isNotEmpty() }

    data class Servers(val links: String, val title: String?, val expire: Long)

    fun servers(id: String): Servers {
        val o = JSONObject(call("servers", JSONObject().put("id", id)))
        return Servers(o.optString("links"), o.optString("title").takeIf { !o.isNull("title") && it.isNotEmpty() }, if (o.isNull("expire")) 0L else o.optLong("expire"))
    }

    fun list(): List<Info> = JSONArray(call("list")).objects().map(::info)

    fun schemes(): Set<String> = runCatching { list().filter { it.enabled }.flatMap { it.manifest.schemes }.map { it.lowercase() }.toSet() }.getOrDefault(emptySet())

    fun inspect(bytes: ByteArray): Inspect {
        val o = JSONObject(call("inspect", bytes = bytes))
        return Inspect(
            manifest(o.getJSONObject("manifest")),
            o.optString("sha256"),
            o.optLong("size"),
            o.optJSONArray("dangerous").strings(),
            o.optJSONArray("new_dangerous").strings(),
            o.optString("installed").takeIf { !o.isNull("installed") && it.isNotEmpty() },
            o.optJSONArray("conflicts").strings(),
        )
    }

    fun install(bytes: ByteArray, denied: List<String>): Info = info(JSONObject(call("install", JSONObject().put("denied", JSONArray(denied)), bytes)))

    fun remove(id: String) {
        call("remove", JSONObject().put("id", id))
    }

    fun enable(id: String, on: Boolean): Info = info(JSONObject(call("enable", JSONObject().put("id", id).put("on", on))))

    fun deny(id: String, denied: List<String>): Info = info(JSONObject(call("deny", JSONObject().put("id", id).put("denied", JSONArray(denied)))))

    fun setGlobal(id: String, values: JSONObject): Info = info(JSONObject(call("global", JSONObject().put("id", id).put("values", values))))

    fun logs(id: String): List<LogLine> = JSONArray(call("logs", JSONObject().put("id", id))).objects().map {
        LogLine(it.optLong("time"), it.optInt("level"), it.optString("message"))
    }

    fun clearLogs(id: String) {
        call("clear_logs", JSONObject().put("id", id))
    }

    private fun text(v: Any?): String = when (v) {
        is JSONObject -> (if (Lang.ru) v.optString("ru") else v.optString("en")).ifEmpty { v.optString("en").ifEmpty { v.optString("ru") } }
        is String -> v
        else -> ""
    }

    private fun field(o: JSONObject) = Field(
        key = o.optString("key"),
        type = o.optString("type"),
        label = text(o.opt("label")).ifEmpty { o.optString("key") },
        help = text(o.opt("help")),
        placeholder = text(o.opt("placeholder")),
        default = o.opt("default").takeIf { it != JSONObject.NULL },
        required = o.optBoolean("required"),
        min = if (o.isNull("min")) null else o.optLong("min"),
        max = if (o.isNull("max")) null else o.optLong("max"),
        choices = o.optJSONArray("choices").objects().map { it.optString("value") to text(it.opt("label")).ifEmpty { it.optString("value") } },
        advanced = o.optBoolean("advanced"),
        icon = o.optString("icon"),
        showIf = o.optJSONObject("show_if")?.let { it.optString("key") to it.opt("equals").takeIf { v -> v != JSONObject.NULL } },
    )

    private fun manifest(o: JSONObject): Manifest {
        val p = o.optJSONObject("permissions") ?: JSONObject()
        return Manifest(
            id = o.optString("id"),
            name = o.optString("name"),
            version = o.optString("version"),
            author = o.optString("author"),
            homepage = o.optString("homepage"),
            description = text(o.opt("description")),
            kind = o.optString("kind"),
            carries = o.optString("carries"),
            protocols = o.optJSONArray("protocols").strings(),
            schemes = o.optJSONArray("schemes").strings(),
            hosts = p.optJSONArray("hosts").strings(),
            memoryMb = p.optInt("memory_mb"),
            storage = p.optBoolean("storage"),
            settings = o.optJSONArray("settings").objects().map(::field),
            global = o.optJSONArray("global").objects().map(::field),
            servers = o.optBoolean("servers"),
            icon = o.optString("icon"),
        )
    }

    private fun info(o: JSONObject): Info {
        val d = o.optJSONObject("diag") ?: JSONObject()
        return Info(
            manifest(o.getJSONObject("manifest")),
            o.optString("sha256"),
            o.optLong("size"),
            o.optBoolean("enabled"),
            o.optJSONArray("denied").strings(),
            o.optJSONObject("global") ?: JSONObject(),
            o.optJSONArray("dangerous").strings(),
            d.optInt("traps"),
            d.optLong("connections"),
            d.optLong("failures"),
            d.optString("last_error"),
            d.optBoolean("resting"),
            o.optJSONArray("secrets").strings(),
        )
    }
}
