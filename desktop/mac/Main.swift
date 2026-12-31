import SwiftUI

struct MainView: View {
    @State private var model = Model.shared

    var body: some View {
        Group {
            if model.shell.intro {
                IntroView()
            } else {
                NavigationSplitView {
                    Sidebar().navigationSplitViewColumnWidth(min: 190, ideal: 220, max: 300)
                } detail: {
                    detail
                        .onGeometryChange(for: Bool.self) { $0.size.width >= 700 } action: { wide in
                            model.split = wide
                            act("mac:split", wide)
                        }
                        .navigationSplitViewColumnWidth(min: 420, ideal: 880)
                }
            }
        }
        .overlay(alignment: .bottom) { Notice() }
        .modifier(Dialogs(prefs: false))
        .environment(model)
    }

    @ViewBuilder private var detail: some View {
        switch model.shell.nav {
        case "servers" where model.shell.picking || !model.split: ServersView()
        case "routes": RoutesView()
        case "log": LogsView()
        default: HomeView()
        }
    }
}

struct Notice: View {
    private let model = Model.shared

    var body: some View {
        let text = model.shell.notice
        ZStack {
            if !text.isEmpty {
                Text(text).lineLimit(3).multilineTextAlignment(.center)
                    .padding(.horizontal, 18).padding(.vertical, 10)
                    .pane()
                    .padding(20)
                    .onTapGesture { act("win:notice") }
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.smooth(duration: 0.3), value: text)
    }
}

struct Sidebar: View {
    @Environment(Model.self) private var model

    private var choice: Binding<String?> {
        Binding {
            let s = model.shell
            return s.nav == "servers" && model.split && !s.picking ? "home" : s.nav
        } set: { if let to = $0 { act("nav:" + to) } }
    }

    var body: some View {
        List(selection: choice) {
            Label(t("Главная", "Home"), systemImage: "house").tag("home")
            if !model.split { Label(t("Серверы", "Servers"), systemImage: "server.rack").tag("servers") }
            Label(t("Маршруты", "Routes"), systemImage: "arrow.triangle.branch").tag("routes")
            Label(t("Логи", "Logs"), systemImage: "list.bullet.rectangle").tag("log")
        }
        .safeAreaInset(edge: .bottom) {
            Button { Desk.shared.showPrefs() } label: {
                HStack(spacing: 8) {
                    Image(systemName: "gearshape").frame(width: 20)
                    Text(t("Настройки", "Settings"))
                }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
            }
            .buttonStyle(.plain).padding(.horizontal, 18).padding(.vertical, 12)
        }
    }
}

struct Tabs: View {
    @Environment(Model.self) private var model

    private var s: Shell { model.shell }

    var body: some View {
        HStack(spacing: 6) {
            ScrollView(.horizontal) {
                HStack(spacing: 4) {
                    if !s.picking {
                        Button(t("Все серверы", "All servers")) { if !s.all { act("srv:all") } }.buttonStyle(Tab(on: s.all))
                    }
                    ForEach(Array(s.subs.enumerated()), id: \.element.id) { i, x in
                        one(x, on: !s.all && x.id == s.shown)
                            .draggable(x.id)
                            .dropDestination(for: String.self) { ids, _ in
                                guard let id = ids.first, s.subs.contains(where: { $0.id == id }) else { return false }
                                act("sub:" + id, "drop:\(i)")
                                return true
                            }
                    }
                }
            }
            .scrollIndicators(.never)
            if !s.picking {
                Button { act("srv:add") } label: { Label(t("Добавить", "Add"), systemImage: "plus").labelStyle(.iconOnly).font(.title3) }
                    .buttonStyle(.borderless).help(t("Добавить", "Add"))
            }
        }
        .padding(.horizontal, 14).padding(.vertical, 6)
    }

    @ViewBuilder private func one(_ x: Opt, on: Bool) -> some View {
        if on, !s.picking {
            Menu { MenuItems(id: "sub:" + x.id) } label: { Text(x.text) }
                .menuStyle(.button).menuIndicator(.hidden).buttonStyle(Tab(on: true, opens: true)).fixedSize()
        } else {
            Button(x.text) { act("srv:sub", x.id) }.buttonStyle(Tab(on: on)).contextMenu { MenuItems(id: "sub:" + x.id) }
        }
    }
}

struct ServersView: View {
    @Environment(Model.self) private var model
    var panel = false
    @State private var query = ""

    private var s: Servers { model.servers }

    private var title: String {
        panel ? t("Главная", "Home") : model.shell.picking ? s.title : t("Серверы", "Servers")
    }

    var body: some View {
        grid
            .overlay { if s.empty { none } }
            .safeAreaInset(edge: .bottom) {
                if panel, model.home.auto || model.home.chain != nil { HomeCard().padding(.horizontal, 14).padding(.bottom, 14) }
            }
            .modifier(Crown(bar: Tabs()))
            .searchable(text: $query, isPresented: Bindable(model).seek, prompt: t("Название или протокол", "Name or protocol"))
            .onChange(of: query) { act("srv:query", query) }
            .onDisappear {
                model.seek = false
                if !query.isEmpty { act("srv:query", "") }
            }
            .navigationTitle(title)
            .modifier(Progress(still: panel ? "" : s.facts))
            .toolbar { tools }
    }

    private var grid: some View {
        ScrollView {
            LazyVGrid(columns: [GridItem(s.wide ? .flexible() : .adaptive(minimum: 228), spacing: 8)], alignment: .leading, spacing: 8) {
                ForEach(model.blocks) { b in
                    Section {
                        ForEach(b.cells) { c in
                            SpotRow(spot: c)
                                .contextMenu { if !b.auto { MenuItems(id: "server:" + c.id) } }
                        }
                    } header: {
                        if !b.title.isEmpty || !b.note.isEmpty { head(b) }
                    }
                }
            }
            .padding(.horizontal, 14).padding(.bottom, 14)
        }
    }

    private func head(_ b: Block) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            if !b.title.isEmpty { Text(b.title).font(.subheadline.weight(.semibold)) }
            if !b.note.isEmpty { Text(b.note).font(.callout) }
        }
        .foregroundStyle(.secondary)
        .padding(.top, 8).padding(.leading, 4)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder private var none: some View {
        if query.isEmpty {
            ContentUnavailableView {
                Label(t("В этой подписке нет серверов", "No servers in this subscription"), systemImage: "server.rack")
            } actions: {
                Button(t("Обновить подписку", "Update subscription")) { act("srv:renew") }.main()
                Button(t("Добавить подписку", "Add subscription")) { act("srv:add") }
            }
        } else {
            ContentUnavailableView.search(text: query)
        }
    }

    @ToolbarContentBuilder private var tools: some ToolbarContent {
        if model.shell.picking {
            ToolbarItem(placement: .cancellationAction) { Button(t("Отмена", "Cancel")) { act("nav:home") } }
            if s.chain {
                ToolbarItem {
                    Button(t("Убрать цепочку", "Remove chain")) {
                        act("chain:", "off")
                        act("nav:home")
                    }
                }
            }
        }
        ToolbarItemGroup {
            PingButton()
            Menu {
                Picker(t("Сортировка", "Sort"), selection: Binding(get: { s.sort }, set: { act("sort:", $0) })) {
                    Text(t("По умолчанию", "Default")).tag("default")
                    Text(t("По пингу", "By ping")).tag("ping")
                    Text(t("А–Я", "A–Z")).tag("name")
                }
                .pickerStyle(.inline).labelsHidden()
            } label: { Label(t("Сортировка", "Sort"), systemImage: "arrow.up.arrow.down") }
            if !model.shell.picking {
                Button { act("srv:refresh") } label: { Label(t("Обновить подписки", "Update subscriptions"), systemImage: "arrow.clockwise") }
                    .help(t("Обновить подписки", "Update subscriptions")).disabled(model.shell.busy)
            }
        }
    }
}

struct SpotRow: View {
    let spot: Spot

    var body: some View { CellRow(cell: spot.cell) { act("srv:pick", spot.id) } }
}

struct PingButton: View {
    @Environment(Model.self) private var model

    var body: some View {
        let on = model.ping.on
        let text = on ? t("Остановить проверку", "Stop checking") : t("Проверить пинг", "Check ping")
        Button { act("srv:ping") } label: { Label(text, systemImage: on ? "stop.fill" : "bolt") }.help(text)
    }
}

struct Progress: ViewModifier {
    @Environment(Model.self) private var model
    let still: String

    func body(content: Content) -> some View {
        let p = model.ping
        content.navigationSubtitle(p.on && p.total > 0 ? "\(max(p.total - p.left, 0)) / \(p.total)" : still)
    }
}

struct Crown<Bar: View>: ViewModifier {
    let bar: Bar

    func body(content: Content) -> some View {
        if gpu, #available(macOS 26, *) {
            content.safeAreaBar(edge: .top, spacing: 0) { bar }
        } else {
            VStack(spacing: 0) {
                bar
                content
            }
        }
    }
}

struct RoutesView: View {
    @Environment(Model.self) private var model

    @State private var narrow = false

    private var r: Routes { model.routes }

    private var rows: [Row] { r.groups.flatMap { ($0.top + $0.rows + $0.tail).map(\.row) } }

    var body: some View {
        Group {
            if narrow, r.open { RoutePane(alone: true) } else { list }
        }
        .modifier(Side(open: Binding(get: { r.open && !narrow }, set: { if !$0, r.open, !narrow { act("pane:back") } }), pane: RoutePane()))
        .onGeometryChange(for: Bool.self) { $0.size.width < 640 } action: { narrow = $0 }
        .navigationTitle(t("Маршруты", "Routes"))
        .toolbar {
            if !r.tabs.isEmpty {
                ToolbarItem {
                    Picker("", selection: Binding(get: { r.tabs.first { $0.on }?.id ?? "" }, set: { act("routes:tab", $0) })) {
                        ForEach(r.tabs, id: \.id) { Text($0.text).tag($0.id) }
                    }
                    .pickerStyle(.menu)
                }
            }
            ToolbarItemGroup {
                Button { act("routes:flows") } label: { Label(t("Куда идёт трафик", "Where traffic goes"), systemImage: "chart.xyaxis.line") }
                    .help(t("Куда идёт трафик", "Where traffic goes"))
                Button { act("routes:add") } label: { Label(t("Добавить маршрут", "Add route"), systemImage: "plus") }.help(t("Добавить маршрут", "Add route"))
            }
        }
    }

    private var list: some View {
        List {
            ForEach(rows.filter { $0.kind == "rest" }, id: \.id) { RowView(row: $0).padding(.vertical, 4) }
            Section {
                ForEach(rows.filter { $0.kind == "route" }, id: \.id) { one in
                    Button { act(one.id) } label: { RouteRow(row: one).padding(.vertical, 4).contentShape(.rect) }
                        .buttonStyle(.plain)
                        .listRowBackground(one.on ? RoundedRectangle(cornerRadius: 8).fill(.selection.opacity(0.35)).padding(.horizontal, 6) : nil)
                        .contextMenu { MenuItems(id: one.id) }
                }
                .onMove { from, to in
                    let all = rows.filter { $0.kind == "route" }
                    if let i = from.first { act(all[i].id, "drop:\(to > i ? to - 1 : to)") }
                }
            }
        }
        .listStyle(.inset)
        .overlay {
            if let none = rows.first(where: { $0.kind == "empty" }) {
                ContentUnavailableView {
                    Label(none.title, systemImage: none.icon)
                } description: { Text(none.sub) } actions: {
                    Button(t("Добавить маршрут", "Add route")) { act("routes:add") }.main()
                }
            }
        }
    }
}

struct RoutePane: View {
    var alone = false
    @Environment(Model.self) private var model

    private var r: Routes { model.routes }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                if r.back || alone {
                    Button { act("pane:back") } label: { Image(systemName: "chevron.left").frame(width: 22, height: 22).contentShape(.rect) }.buttonStyle(.borderless).accessibilityLabel(t("Назад", "Back"))
                }
                Text(r.title).font(.headline).lineLimit(1)
                Spacer()
                ForEach(r.tools, id: \.id) { o in
                    if o.kind == "switch" {
                        Toggle("", isOn: Binding(get: { o.on }, set: { _ in act("pane:do", o.id) })).toggleStyle(.switch).controlSize(.small).labelsHidden().help(o.text)
                    } else {
                        Button { act("pane:do", o.id) } label: { Glyph(name: o.icon) }.buttonStyle(.borderless).help(o.text)
                    }
                }
                if !r.back && !alone {
                    Button { act("pane:back") } label: { Image(systemName: "xmark").frame(width: 22, height: 22).contentShape(.rect) }
                        .buttonStyle(.borderless).help(t("Закрыть", "Close")).accessibilityLabel(t("Закрыть", "Close"))
                }
            }
            .padding(.horizontal, 16).padding(.vertical, 10)
            if !r.hint.isEmpty {
                Entry(id: "pane:query", row: Row(["kind": "field", "sub": r.hint, "value": r.query, "on": true]))
                    .textFieldStyle(.roundedBorder).padding(.horizontal, 16).padding(.bottom, 6)
                    .id(r.key)
            }
            Page(groups: r.pane).id(r.key)
            if let b = r.bar {
                HStack {
                    Button { act(b.id, "dest") } label: {
                        HStack(spacing: 5) {
                            if !b.flag.isEmpty { Flag(b.flag, 18) }
                            Text(b.title).lineLimit(1)
                        }
                    }
                    Spacer()
                    Button(t("Сохранить", "Save")) { act(b.id, "done") }.main()
                }
                .padding(12)
            }
        }
    }
}

struct LogsView: View {
    @Environment(Model.self) private var model
    @State private var query = ""

    private var l: LogView { model.log }

    var body: some View {
        ScrollViewReader { at in
            List(l.lines) { x in
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text(x.time).foregroundStyle(.tertiary)
                    Text(x.text).foregroundStyle(x.level == "ERROR" ? .red : x.level == "WARN" ? .orange : .primary).textSelection(.enabled)
                }
                .font(.system(size: 11, design: .monospaced))
                .listRowSeparator(.hidden)
                .id(x.id)
            }
            .listStyle(.inset)
            .onAppear { if let e = l.lines.last { at.scrollTo(e.id, anchor: .bottom) } }
            .onChange(of: l.lines.last?.id) { if !l.paused, let e = l.lines.last { at.scrollTo(e.id, anchor: .bottom) } }
        }
        .overlay { if l.lines.isEmpty { ContentUnavailableView(l.none, systemImage: "list.bullet.rectangle") } }
        .searchable(text: $query, isPresented: Bindable(model).seek, prompt: t("Поиск по логам", "Search logs"))
        .onChange(of: query) { act("log:query", query) }
        .onDisappear {
            model.seek = false
            if !query.isEmpty { act("log:query", "") }
        }
        .navigationTitle(t("Логи", "Logs"))
        .toolbar {
            ToolbarItem {
                Picker("", selection: Binding(get: { l.level }, set: { act("log:level", $0) })) {
                    Text(t("Все", "All")).tag("")
                    Text(t("Предупреждения", "Warnings") + count(l.warnings)).tag("warn")
                    Text(t("Ошибки", "Errors") + count(l.errors)).tag("error")
                }
                .pickerStyle(.menu)
            }
            ToolbarItemGroup {
                Button { act("log:pause") } label: {
                    Label(l.paused ? t("Возобновить", "Resume") : t("Приостановить", "Pause"), systemImage: l.paused ? "play" : "pause")
                }
                .help(l.paused ? t("Возобновить", "Resume") : t("Приостановить", "Pause"))
                Button { act("log:save") } label: { Label(t("Сохранить логи", "Save logs"), systemImage: "square.and.arrow.down") }.help(t("Сохранить логи", "Save logs"))
                Menu { MenuItems(id: "log:") } label: { Label(t("Ещё", "More"), systemImage: "ellipsis") }
            }
        }
    }

    private func count(_ n: Int) -> String { n > 0 ? " \(n)" : "" }
}

struct IntroView: View {
    @Environment(Model.self) private var model
    @State private var link = ""

    private var s: Shell { model.shell }

    private var blank: Bool { link.trimmingCharacters(in: .whitespaces).isEmpty }

    var body: some View {
        VStack(spacing: 14) {
            Mark().fill(.tint).frame(width: 72, height: 72).padding(.bottom, 6)
            Text(t("Добавьте подписку", "Add a subscription")).font(.system(size: 22, weight: .semibold))
            VStack(spacing: 6) {
                TextField("", text: $link, prompt: Text(t("Ссылка на подписку или сервер", "Subscription or server link")))
                    .textFieldStyle(.roundedBorder).onSubmit(add)
                if !s.introError.isEmpty { Text(s.introError).font(.callout).foregroundStyle(.red).multilineTextAlignment(.center) }
            }
            HStack(spacing: 8) {
                way(t("Вставить", "Paste"), "doc.on.clipboard", "intro:paste")
                way(t("С телефона", "From phone"), "iphone", "intro:phone")
                way(t("QR-код", "QR code"), "qrcode", "intro:qr")
            }
            if s.introHwid {
                Button { act("intro:hwid") } label: { Text(t("Передать ID устройства (HWID)", "Send device ID (HWID)")).frame(maxWidth: .infinity) }
                    .main(false).disabled(s.busy)
            }
            Button(action: add) { Text(s.busy ? t("Загрузка…", "Loading…") : t("Продолжить", "Continue")).frame(maxWidth: .infinity) }
                .main().disabled(s.busy || blank)
            if s.introBack { Button(t("Отмена", "Cancel")) { act("intro:back") }.buttonStyle(.borderless) }
        }
        .controlSize(.large)
        .frame(maxWidth: 400)
        .padding(.bottom, 40)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onAppear { link = s.introLink }
        .onChange(of: s.introLink) { _, now in if !now.isEmpty { link = now } }
        .navigationTitle("ryNet")
        .toolbar {
            ToolbarItem { Button { Desk.shared.showPrefs() } label: { Label(t("Настройки", "Settings"), systemImage: "gearshape") } }
        }
    }

    private func way(_ text: String, _ icon: String, _ id: String) -> some View {
        Button { act(id) } label: { Label(text, systemImage: icon).lineLimit(1).frame(maxWidth: .infinity) }.main(false).disabled(s.busy)
    }

    private func add() { if !blank { act("intro:add", link) } }
}
