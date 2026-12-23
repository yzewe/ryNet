package dev.yzewe.rynet.ui

import android.content.Context
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import dev.yzewe.rynet.data.Hwid
import dev.yzewe.rynet.data.Routes
import dev.yzewe.rynet.data.Settings
import dev.yzewe.rynet.data.Status
import dev.yzewe.rynet.data.VpnState
import dev.yzewe.rynet.data.appVersion

class SettingsActivity : ComponentActivity() {
    private var settings by mutableStateOf(Settings())

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        settings = Settings.load(this)
        val route = intent.getStringExtra(EXTRA_ROUTE) ?: ROOT
        setContent {
            AppFrame(settings) { if (isWide()) Wide(route) else Route(route) }
        }
    }

    override fun onStart() {
        super.onStart()
        settings = Settings.load(this)
    }

    private fun change(new: Settings) {
        Settings.change(this, settings, new)
        settings = new
    }

    private fun open(route: String) = startActivity(intent(this, route))

    @androidx.compose.runtime.Composable
    private fun Wide(route: String) {
        val tab = when {
            route.startsWith("route") || route == TRAFFIC -> RailTab.Rules
            route == DIAG -> RailTab.Log
            else -> RailTab.Settings
        }
        val inner = route != ROOT && route != ROUTES && route != DIAG
        WideFrame(tab, inner = inner) {
            when {
                route == ROOT || route.startsWith(PAGE) -> {
                    var picked by rememberSaveable { mutableStateOf(route.removePrefix(PAGE)) }
                    val page = SettingsPage.entries.firstOrNull { it.name == picked } ?: SettingsPage.Network
                    Pane(Modifier.weight(1f)) { SettingsPanes(page, remember { appVersion().orEmpty() }, { picked = it.name }) { Route(PAGE + page.name) } }
                }

                route == ROUTES -> {
                    var picked by rememberSaveable { mutableStateOf<String?>(null) }
                    val shown = picked?.takeIf { id -> settings.routes.any { it.id == id } } ?: settings.routes.firstOrNull()?.id
                    Pane(Modifier.weight(if (shown == null) 1f else 0.42f)) { RoutesPage(beside = true, shown = shown) { picked = it } }
                    if (shown != null) {
                        val editor = remember { FocusRequester() }
                        if (picked != null) key(picked) { RemoteStart(editor) }
                        Pane(Modifier.weight(0.58f).focusRequester(editor)) { key(shown) { RoutePage(shown) { picked = null } } }
                    }
                }

                else -> Pane(Modifier.weight(1f), root = route == DIAG) { Route(route) }
            }
        }
    }

    @androidx.compose.runtime.Composable
    private fun Route(route: String) {
        when {
            route == ROOT -> {
                val version = remember { appVersion().orEmpty() }
                SettingsScreen(
                    version = version,
                    onPage = { open(PAGE + it.name) },
                    onDiag = { open(DIAG) },
                    onBack = ::finish
                )
            }

            route.startsWith(PAGE) -> {
                val page = SettingsPage.entries.firstOrNull { it.name == route.removePrefix(PAGE) } ?: SettingsPage.Network
                SettingsPageScreen(
                    page,
                    settings,
                    defaultHwid = remember { Hwid.default(this) },
                    onChange = ::change,
                    onOpen = { if (it == Screen.Rules) open(ROUTES) },
                    onBack = ::finish
                )
            }

            route == ROUTES -> RoutesPage { open(ROUTE + it) }

            route.startsWith(ROUTE_ADD) -> RouteAddScreen(
                settings,
                onChange = ::change,
                onText = {
                    open(ROUTE_TEXT)
                    finish()
                },
                onGeo = { open(GEO) },
                onBack = ::finish,
                scope = route.removePrefix(ROUTE_ADD).ifEmpty { null }
            )

            route.startsWith(ROUTE_WHAT) -> RoutePickScreen(route.removePrefix(ROUTE_WHAT), false, settings, onChange = ::change, onBack = ::finish)

            route.startsWith(ROUTE_EXCEPT) -> RoutePickScreen(route.removePrefix(ROUTE_EXCEPT), true, settings, onChange = ::change, onBack = ::finish)

            route.startsWith(ROUTE_TEXT) -> {
                val old = settings.routes.firstOrNull { it.id == route.removePrefix(ROUTE_TEXT) }
                RouteTextScreen(
                    old?.text.orEmpty(),
                    onSave = { text ->
                        if (old != null || text.isNotBlank()) change(settings.copy(routes = Routes.put(settings.routes, (old ?: Routes.text(Routes.newId(), "")).copy(text = text.trim()))))
                        finish()
                    },
                    onBack = ::finish
                )
            }

            route.startsWith(ROUTE) -> RoutePage(route.removePrefix(ROUTE), ::finish)

            route == TRAFFIC -> TrafficScreen(settings, onChange = ::change, onBack = ::finish)

            route == GEO -> GeoScreen(settings, onChange = ::change, onBack = ::finish)

            route == APPEARANCE -> AppearanceScreen(settings, onChange = ::change, onBack = ::finish)

            route == DIAG -> DiagScreen(settings, VpnState.load(this).status == Status.On, onChange = ::change, onBack = ::finish)
            route == ABOUT -> AboutScreen(onBack = ::finish)
            route == SERVICES -> ServicesScreen(settings, onChange = ::change, onBack = ::finish)
            route == PLUGINS -> PluginsScreen(onOpen = { open(PLUGIN + it) }, onBack = ::finish, incoming = remember { intent.data })
            route.startsWith(PLUGIN) -> PluginScreen(route.removePrefix(PLUGIN), onBack = ::finish)
        }
    }

    @androidx.compose.runtime.Composable
    private fun RoutesPage(beside: Boolean = false, shown: String? = null, onOpen: (String) -> Unit) = RoutesScreen(
        settings,
        onChange = ::change,
        onOpen = onOpen,
        onAdd = { open(ROUTE_ADD + it.orEmpty()) },
        onTraffic = { open(TRAFFIC) },
        onBack = ::finish,
        incoming = remember { intent.getStringExtra(EXTRA_ROUTE_LINK) },
        beside = beside,
        shown = shown
    )

    @androidx.compose.runtime.Composable
    private fun RoutePage(id: String, onBack: () -> Unit) = RouteScreen(id, settings, onChange = ::change, onPick = { r, except -> open((if (except) ROUTE_EXCEPT else ROUTE_WHAT) + r) }, onText = { open(ROUTE_TEXT + it) }, onBack = onBack)

    companion object {
        private const val EXTRA_ROUTE = "route"
        private const val ROOT = "root"
        private const val PAGE = "page:"
        private const val ROUTES = "routes"
        private const val ROUTE = "route:"
        private const val ROUTE_ADD = "route-add:"
        private const val ROUTE_WHAT = "route-what:"
        private const val ROUTE_EXCEPT = "route-except:"
        private const val ROUTE_TEXT = "route-text:"
        private const val TRAFFIC = "traffic"
        private const val GEO = "routes-geo"
        private const val EXTRA_ROUTE_LINK = "route-link"
        private const val DIAG = "diag"
        private const val ABOUT = "about"
        private const val APPEARANCE = "appearance"
        private const val PLUGINS = "plugins"
        private const val SERVICES = "services"
        private const val PLUGIN = "plugin:"

        fun page(p: SettingsPage): String = PAGE + p.name

        fun intent(ctx: Context, route: String = ROOT): Intent = Intent(ctx, SettingsActivity::class.java).putExtra(EXTRA_ROUTE, route)

        fun appearance(ctx: Context): Intent = intent(ctx, APPEARANCE)

        fun diag(ctx: Context): Intent = intent(ctx, DIAG)

        fun about(ctx: Context): Intent = intent(ctx, ABOUT)

        fun routes(ctx: Context): Intent = intent(ctx, ROUTES)

        fun plugins(ctx: Context): Intent = intent(ctx, PLUGINS)

        fun services(ctx: Context): Intent = intent(ctx, SERVICES)

        fun installPlugin(ctx: Context, file: android.net.Uri): Intent =
            intent(ctx, PLUGINS).setData(file).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)

        fun importRoute(ctx: Context, link: String): Intent = intent(ctx, ROUTES).putExtra(EXTRA_ROUTE_LINK, link)
    }
}
