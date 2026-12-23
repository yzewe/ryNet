package dev.yzewe.rynet.data

interface Keyed {
    val key: String
}

abstract class ByKey<T : Keyed>(private val all: () -> List<T>) {
    fun of(key: String?): T? = all().firstOrNull { it.key == key }
}
