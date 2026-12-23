package dev.yzewe.rynet.vpn

import android.os.SystemClock
import dev.yzewe.rynet.R
import dev.yzewe.rynet.core.CaRoots
import dev.yzewe.rynet.core.Native
import dev.yzewe.rynet.core.SpeedSink
import dev.yzewe.rynet.data.Selection
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.SpeedResult
import dev.yzewe.rynet.data.SpeedRun
import dev.yzewe.rynet.data.SpeedTest
import dev.yzewe.rynet.data.Subs
import dev.yzewe.rynet.data.Tune
import dev.yzewe.rynet.data.byRemarks
import org.json.JSONObject

internal fun RynetService.speedtest(sel: Selection, startId: Int) {
    if (speeding) return
    speeding = true
    speedCancel = false
    Native.speedtestReset()
    Thread({
        var run = SpeedRun(SpeedRun.Phase.Servers)
        SpeedTest.publish(this, run)
        val samples = ArrayList<Double>()
        var shownAt = 0L
        try {
            val file = subFile(sel.sub)
            val profile = Subs.servers(this, sel.sub).byRemarks(sel.profile) ?: error(getString(R.string.vpn_no_server_named, sel.profile))
            val settings = Settings.load(this)
            if (tunnelUp()) {
                val hosts = profile.hosts + (Tune.entry(this, settings, sel)?.hosts ?: emptyList())
                Native.addHosts(resolveHosts(hosts.distinct()).toString())
            }
            CaRoots.ensure()
            val sink = object : SpeedSink {
                override fun server(json: String) {
                    val s = runCatching { JSONObject(json).getJSONObject("server") }.getOrNull() ?: return
                    run = run.copy(server = listOf(s.optString("sponsor"), SpeedTest.place(s)).filter { it.isNotBlank() }.joinToString(" · "))
                    SpeedTest.publish(this@speedtest, run)
                }
                override fun progress(phase: Int, value: Double, fraction: Double) {
                    run = when (phase) {
                        0 -> run.copy(phase = SpeedRun.Phase.Servers, value = 0.0, fraction = 0.0)

                        1 -> {
                            if (value > 0) samples += value
                            run.copy(
                                phase = SpeedRun.Phase.Ping,
                                value = value,
                                fraction = fraction,
                                ping = samples.minOrNull(),
                                jitter = samples.zipWithNext { a, b -> kotlin.math.abs(b - a) }.takeIf { it.isNotEmpty() }?.average()
                            )
                        }

                        2 -> run.copy(phase = SpeedRun.Phase.Download, value = value, fraction = fraction, download = if (fraction >= 1.0) value else run.download)

                        else -> run.copy(phase = SpeedRun.Phase.Upload, value = value, fraction = fraction, upload = if (fraction >= 1.0) value else run.upload)
                    }
                    val now = SystemClock.elapsedRealtime()
                    if (now - shownAt >= 100 || fraction >= 1.0) {
                        shownAt = now
                        SpeedTest.publish(this@speedtest, run)
                    }
                }
            }
            val json = JSONObject(
                Native.speedtest(
                    autoService(),
                    file,
                    sel.profile,
                    Tune.json(this, settings, chain = true, exit = sel, servers = false).toString(),
                    sink
                )
            )
            val server = json.optJSONObject("server") ?: JSONObject()
            val result = SpeedResult(
                at = System.currentTimeMillis(),
                name = profile.name, flag = profile.flag,
                target = SpeedTest.place(server),
                sponsor = server.optString("sponsor"),
                ping = json.optDouble("ping"), jitter = json.optDouble("jitter"),
                download = json.optDouble("download"), upload = json.optDouble("upload")
            )
            SpeedTest.add(this, result)
            run = run.copy(
                phase = SpeedRun.Phase.Done,
                fraction = 1.0,
                result = result,
                ping = result.ping,
                jitter = result.jitter,
                download = result.download,
                upload = result.upload
            )
        } catch (e: Throwable) {
            run = if (speedCancel) SpeedRun() else run.copy(phase = SpeedRun.Phase.Error, error = e.message?.ifBlank { null } ?: getString(R.string.vpn_failed))
        }
        SpeedTest.publish(this, run)
        speeding = false
        if (idle()) stopSelf(startId)
    }, "rynet-speedtest").start()
}
