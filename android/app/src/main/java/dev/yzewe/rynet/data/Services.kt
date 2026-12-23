package dev.yzewe.rynet.data

import androidx.annotation.DrawableRes
import dev.yzewe.rynet.R
import org.json.JSONArray
import org.json.JSONObject

enum class ReadyService(override val key: String, val title: String, val host: String, @DrawableRes val icon: Int, val special: Boolean = false) : Keyed {
    ChatGpt("chatgpt", "ChatGPT", "chatgpt.com", R.drawable.ic_service_chatgpt, special = true),
    Claude("claude", "Claude", "claude.ai", R.drawable.ic_service_claude, special = true),
    Gemini("gemini", "Gemini", "gemini.google.com", R.drawable.ic_service_gemini, special = true),
    Perplexity("perplexity", "Perplexity", "www.perplexity.ai", R.drawable.ic_service_perplexity),
    YouTube("youtube", "YouTube", "www.youtube.com", R.drawable.ic_service_youtube),
    Netflix("netflix", "Netflix", "www.netflix.com", R.drawable.ic_service_netflix),
    Spotify("spotify", "Spotify", "open.spotify.com", R.drawable.ic_service_spotify),
    TikTok("tiktok", "TikTok", "www.tiktok.com", R.drawable.ic_service_tiktok),
    Twitch("twitch", "Twitch", "www.twitch.tv", R.drawable.ic_service_twitch),
    Kinopoisk("kinopoisk", "Кинопоиск", "www.kinopoisk.ru", R.drawable.ic_service_kinopoisk),
    Telegram("telegram", "Telegram", "web.telegram.org", R.drawable.ic_service_telegram),
    WhatsApp("whatsapp", "WhatsApp", "web.whatsapp.com", R.drawable.ic_service_whatsapp),
    Instagram("instagram", "Instagram", "www.instagram.com", R.drawable.ic_service_instagram),
    Discord("discord", "Discord", "discord.com", R.drawable.ic_service_discord),
    X("x", "X", "x.com", R.drawable.ic_service_x),
    GitHub("github", "GitHub", "github.com", R.drawable.ic_service_github),
    Steam("steam", "Steam", "store.steampowered.com", R.drawable.ic_service_steam),
    Notion("notion", "Notion", "www.notion.com", R.drawable.ic_service_notion);

    val category: String
        get() = when (this) {
            ChatGpt -> "openai"
            Claude -> "anthropic"
            Gemini -> "google-gemini"
            X -> "twitter"
            else -> key
        }

    val pieces: List<Piece> get() = listOfNotNull(Piece(Part.Category, category), Piece(Part.Net, "geoip:telegram").takeIf { this == Telegram })

    companion object : ByKey<ReadyService>({ entries })
}

data class Service(val key: String, val name: String = "", val url: String = "", val icon: Int = 0, val deny: String = "") {
    val ready: ReadyService? get() = ReadyService.of(key)
    val host: String get() = (ready?.host ?: hostOf(url)).removePrefix("www.")
    val title: String get() = ready?.title ?: name.ifBlank { host }
    val probe: String get() = "$key\n$url\n$deny"

    fun query(): JSONObject {
        val address = ready?.let { r -> "https://${r.host}/".takeUnless { r.special } } ?: url
        return JSONObject().put("key", key).put("url", address).put("deny", deny)
    }
}

object Services {
    const val MAX = 12
    const val MAX_NAME = 24
    val DEFAULT = listOf(ReadyService.ChatGpt, ReadyService.Claude, ReadyService.Gemini).map { Service(it.key) }
    private val ADDRESS = Regex("""^(https?)://([^/?#\s]+)([/?]\S*)?$""", RegexOption.IGNORE_CASE)
    private val HOST = Regex("""^(([\w-]+\.)+[a-z][\w-]+|\d{1,3}(\.\d{1,3}){3})(:\d{1,5})?$""")
    private val ZONES = setOf("co", "com", "org", "net", "gov", "edu", "ac")

    fun address(text: String): String? {
        val raw = text.trim().let { if ("://" in it) it else "https://$it" }
        val (scheme, host, path) = ADDRESS.matchEntire(raw)?.destructured ?: return null
        val name = runCatching { java.net.IDN.toASCII(host.lowercase()) }.getOrNull()?.takeIf(HOST::matches) ?: return null
        return scheme.lowercase() + "://" + name + path.ifEmpty { "/" }
    }

    fun nameOf(url: String): String {
        val host = java.net.IDN.toUnicode(hostOf(url).substringBefore(':')).removePrefix("www.")
        val labels = host.split('.').dropLast(1)
        if (host.last().isDigit() || labels.isEmpty()) return host
        val label = labels.last().takeIf { it !in ZONES || labels.size == 1 } ?: labels[labels.size - 2]
        return label.replaceFirstChar { it.uppercase() }.take(MAX_NAME)
    }

    fun toJson(list: List<Service>): JSONArray = JSONArray(
        list.map { s ->
            JSONObject().put("key", s.key).apply {
                if (s.ready == null) put("name", s.name).put("url", s.url).put("icon", s.icon).put("deny", s.deny)
            }
        }
    )

    fun fromJson(a: JSONArray?): List<Service> = if (a == null) {
        DEFAULT
    } else {
        a.objects().mapNotNull { o ->
            val key = o.optString("key")
            if (ReadyService.of(key) != null) return@mapNotNull Service(key)
            val url = address(o.optString("url")) ?: return@mapNotNull null
            Service(key.ifEmpty { Routes.newId() }, o.optString("name").take(MAX_NAME), url, o.optInt("icon"), o.optString("deny"))
        }.distinctBy { it.key }.take(MAX)
    }
}
