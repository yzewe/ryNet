package dev.yzewe.rynet.data

import android.content.Context
import android.os.SystemClock
import android.system.Os
import android.system.OsConstants
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import org.json.JSONArray
import org.json.JSONObject

internal data class ThreadLoad(val tid: Int, val name: String, val user: Long, val sys: Long) {
    val total get() = user + sys

    companion object {
        fun parse(stat: String): ThreadLoad? = runCatching {
            val rest = stat.substringAfterLast(')').trim().split(' ')
            ThreadLoad(stat.substringBefore(' ').toInt(), stat.substringAfter('(').substringBeforeLast(')'), rest[11].toLong(), rest[12].toLong())
        }.getOrNull()

        fun since(old: List<ThreadLoad>, new: List<ThreadLoad>): List<ThreadLoad> {
            val was = old.associateBy { it.tid }
            return new.map { n -> was[n.tid]?.takeIf { it.name == n.name && it.total <= n.total }?.let { n.copy(user = n.user - it.user, sys = n.sys - it.sys) } ?: n }
                .filter { it.total > 0 }.sortedByDescending { it.total }
        }
    }
}

internal object IdleWatch {
    private const val SETTLE_MS = 15_000L
    private const val SPAN_MS = 60_000L
    private const val EVERY_MS = 15 * 60_000L
    private const val BUSY = 0.05
    private const val REPORTS = 3
    private const val THREADS = 3
    private const val LOOKS = 8
    private const val LOOK_MS = 25L
    private const val STACKS = 3
    private const val FRAMES = 16

    private class Seen(val at: Long, val whole: ThreadLoad?, val threads: List<ThreadLoad>)

    private val pool by lazy { Executors.newSingleThreadScheduledExecutor(daemon("rynet-idle")) }
    private val tick by lazy { 1000 / Os.sysconf(OsConstants._SC_CLK_TCK).coerceAtLeast(1) }

    @Volatile private var turn = 0

    @Volatile private var task: ScheduledFuture<*>? = null

    fun opened() {
        turn++
        task?.cancel(false)
    }

    fun closed(ctx: Context) {
        opened()
        if (Settings.load(ctx).debugLog) next(ctx.applicationContext, turn, SETTLE_MS, null, REPORTS)
    }

    private fun next(ctx: Context, mine: Int, wait: Long, old: Seen?, left: Int) {
        task = pool.schedule({
            if (mine == turn) {
                val new = look()
                val said = old != null && busy(old, new).also { if (it) report(ctx, old, new) }
                val rest = if (said) left - 1 else left
                if (mine == turn && rest > 0) next(ctx, mine, if (old == null) SPAN_MS else EVERY_MS, new, rest)
            }
        }, wait, TimeUnit.MILLISECONDS)
    }

    private fun look() = Seen(
        SystemClock.uptimeMillis(),
        runCatching { ThreadLoad.parse(File("/proc/self/stat").readText()) }.getOrNull(),
        File("/proc/self/task").listFiles().orEmpty().mapNotNull { runCatching { ThreadLoad.parse(File(it, "stat").readText()) }.getOrNull() }
    )

    private fun spent(old: Seen, new: Seen): ThreadLoad? = ThreadLoad.since(listOfNotNull(old.whole), listOfNotNull(new.whole)).firstOrNull()

    private fun busy(old: Seen, new: Seen): Boolean = (spent(old, new)?.total ?: 0) * tick > (new.at - old.at) * BUSY

    private fun report(ctx: Context, old: Seen, new: Seen) {
        val whole = spent(old, new) ?: return
        val top = ThreadLoad.since(old.threads, new.threads).take(THREADS)
        val stacks = top.associate { it.tid to linkedSetOf<String>() }
        repeat(LOOKS) {
            val all = Thread.getAllStackTraces()
            for (t in top) {
                val main = t.tid == whole.tid
                all.entries.filter { (j, s) -> s.isNotEmpty() && if (main) j.name == "main" else named(t.name, j.name) }
                    .minByOrNull { (j, _) -> if (j.state == Thread.State.RUNNABLE) 0 else 1 }
                    ?.let { (_, s) -> stacks[t.tid]?.takeIf { it.size < STACKS }?.add(s.take(FRAMES).joinToString("\n")) }
            }
            Thread.sleep(LOOK_MS)
        }
        val list = top.map { t ->
            JSONObject().put("name", t.name).put("user_ms", t.user * tick).put("sys_ms", t.sys * tick).put("stacks", JSONArray(stacks[t.tid].orEmpty()))
        }
        Diag.busy(ctx, "ms" to new.at - old.at, "user_ms" to whole.user * tick, "sys_ms" to whole.sys * tick, "threads" to JSONArray(list))
    }

    internal fun named(short: String, full: String) = short.isNotEmpty() && (full.startsWith(short) || full.endsWith(short))
}
