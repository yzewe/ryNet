import SwiftUI

struct Plan {
    let size, gap, top: CGFloat

    init(_ room: CGSize, _ floor: CGFloat) {
        size = max(84, min(260, min(room.width * 0.56, min(room.height * 0.42, room.height - 244))))
        gap = max(12, min(36, room.height * 0.045))
        top = max(floor, min((room.height - size - 190) / 2, room.height - size - gap - 190))
    }
}

struct HomeView: View {
    @Environment(Model.self) private var model

    private var h: Home { model.home }

    private func panel(_ width: CGFloat) -> CGFloat {
        if !model.split { return 0 }
        return model.servers.wide ? max(340, min(480, width * 0.4)) : min(764, max(width * 0.52, min(516, width - 372)))
    }

    var body: some View {
        GeometryReader { g in
            let side = panel(g.size.width)
            let low: CGFloat = model.split ? 0 : h.chain == nil ? 76 : 120
            let room = CGSize(width: max(1, g.size.width - side), height: max(1, g.size.height - low))
            let plan = Plan(room, h.alert.isEmpty ? 8 : 68)
            HStack(spacing: 0) {
                VStack(spacing: 0) {
                    Hero(room: room, plan: plan, find: find)
                    if !model.split {
                        HomeCard().frame(maxWidth: 560).padding(.horizontal, 20).frame(height: low, alignment: .top)
                    }
                }
                .frame(width: room.width)
                if model.split { ServersView(panel: true).frame(width: side) }
            }
            .background(alignment: .topLeading) { ground(g, room, plan) }
        }
        .navigationTitle(t("Главная", "Home"))
        .toolbar {
            ToolbarItem {
                Button { act("nav:speed") } label: { Label(t("Проверить скорость", "Test speed"), systemImage: "gauge.with.dots.needle.67percent") }
                    .help(t("Проверить скорость", "Test speed"))
            }
        }
    }

    private func ground(_ g: GeometryProxy, _ room: CGSize, _ plan: Plan) -> some View {
        let edge = g.safeAreaInsets
        return Ground(
            look: h.ground, lit: h.status == 2 && !h.down || model.held, held: model.held,
            full: g.size.width + edge.leading, inset: edge.leading > 0 ? 0 : 1,
            spot: CGPoint(x: edge.leading + room.width / 2, y: edge.top + plan.top + plan.size / 2), core: plan.size / 2
        )
        .frame(width: room.width + edge.leading, height: g.size.height + edge.top + edge.bottom)
        .offset(x: -edge.leading, y: -edge.top)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func find() {
        if model.split { model.seek = true } else { act("nav:servers") }
    }
}

struct Hero: View {
    @Environment(Model.self) private var model
    let room: CGSize
    let plan: Plan
    let find: () -> Void

    private var h: Home { model.home }

    var body: some View {
        VStack(spacing: 0) {
            Power(status: h.status, blocked: h.blocked, down: h.down, size: plan.size).padding(.bottom, plan.gap)
            Text(h.title).font(.system(size: 26, weight: .semibold)).lineLimit(1).minimumScaleFactor(0.7)
                .foregroundStyle(h.status == 3 || h.down ? .red : .primary)
            Text(h.place.isEmpty ? " " : h.place).font(.system(size: 14)).foregroundStyle(.secondary).lineLimit(1).padding(.top, 3)
            ModeSwitch(proxy: h.proxy)
            .frame(width: min(300, room.width - 32))
            .padding(.top, 18).padding(.bottom, 16)
            foot.transition(.opacity)
        }
        .padding(.horizontal, 24).padding(.top, plan.top)
        .frame(width: room.width, height: room.height, alignment: .top)
        .overlay(alignment: .top) { if !h.alert.isEmpty { alert.transition(.move(edge: .top).combined(with: .opacity)) } }
        .animation(.smooth(duration: 0.28), value: h.status)
        .animation(.smooth(duration: 0.28), value: h.alert.isEmpty)
    }

    @ViewBuilder private var foot: some View {
        if h.status == 2 {
            VStack(spacing: 10) {
                HStack(spacing: 24) {
                    if h.since > 0 {
                        Label { Text(Date(timeIntervalSince1970: Double(h.since) / 1000), style: .timer) } icon: { Image(systemName: "clock") }
                    }
                    Label(amount(model.down), systemImage: "arrow.down")
                    Label(amount(model.up), systemImage: "arrow.up")
                }
                .labelStyle(Tight()).monospacedDigit()
                if !h.ip.isEmpty {
                    HStack(spacing: 7) {
                        if !h.ipFlag.isEmpty { Flag(h.ipFlag, 18) }
                        Text(h.ip).textSelection(.enabled)
                    }
                }
            }
            .foregroundStyle(.secondary)
        } else if h.status == 1, !h.why.isEmpty {
            Text(h.why).foregroundStyle(.secondary).multilineTextAlignment(.center)
        } else if h.status == 3 {
            trouble
        }
    }

    private var trouble: some View {
        VStack(spacing: 10) {
            if !h.why.isEmpty { Text(h.why).foregroundStyle(.secondary).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true) }
            HStack {
                Button(h.blocked ? t("Снять блокировку", "Unblock traffic") : t("Повторить", "Retry")) { act(h.blocked ? "home:off" : "home:retry") }.main()
                Button(h.portBusy ? t("Сменить порт", "Change port") : t("Выбрать сервер", "Choose server")) {
                    if h.portBusy { act("home:port") } else { find() }
                }
                .main(false)
            }
            if !h.details.isEmpty {
                DisclosureGroup(t("Подробнее", "Details")) {
                    ScrollView {
                        Text(h.details).font(.system(size: 11, design: .monospaced)).foregroundStyle(.secondary)
                            .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(maxHeight: 90)
                }
            }
        }
        .frame(maxWidth: 460)
    }

    private var alert: some View {
        HStack(spacing: 10) {
            Image(systemName: h.alertLists ? "globe" : "clock").foregroundStyle(.orange)
            Text(h.alert).lineLimit(2).frame(maxWidth: .infinity, alignment: .leading)
            if h.alertLists {
                Button(h.alertBusy ? t("Загрузка…", "Downloading…") : t("Скачать", "Download")) { act("home:geo") }.disabled(h.alertBusy)
            } else {
                Button { act("home:alert") } label: { Label(t("Скрыть", "Hide"), systemImage: "xmark").labelStyle(.iconOnly) }
                    .buttonStyle(.borderless).help(t("Скрыть", "Hide"))
            }
        }
        .padding(.horizontal, 14).frame(minHeight: 44)
        .pane(.rect(cornerRadius: 16))
        .frame(maxWidth: 520).padding(.horizontal, 16).padding(.top, 8)
    }
}

func amount(_ n: Int) -> String {
    n < 1024 ? t("0 кБ", "0 kB") : Int64(n).formatted(.byteCount(style: .binary))
}

struct Tight: LabelStyle {
    func makeBody(configuration c: Configuration) -> some View {
        HStack(spacing: 6) { c.icon.font(.callout.weight(.semibold)); c.title }
    }
}

struct HomeCard: View {
    @Environment(Model.self) private var model

    private var h: Home { model.home }

    var body: some View {
        VStack(spacing: 0) {
            if let c = h.chain {
                Button { act("home:entry") } label: {
                    HStack(spacing: 10) {
                        if c.flag.isEmpty { Image(systemName: "link").foregroundStyle(.secondary).frame(width: 24) } else { Flag(c.flag) }
                        Text(c.line).foregroundStyle(.secondary)
                        Text(c.name).fontWeight(.medium).lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    .frame(minHeight: 44)
                }
                .buttonStyle(Tile(bare: true))
                .contextMenu { MenuItems(id: "chain:") }
                Divider().padding(.horizontal, 12)
            }
            CellRow(cell: h.card, chevron: true, bare: true) {
                act(model.split && !h.auto ? "server:" + h.card.id : h.auto ? "home:card" : "nav:servers", model.split && !h.auto ? "details" : "")
            }
            .contextMenu { if !h.card.id.isEmpty { MenuItems(id: "server:" + h.card.id) } }
        }
        .pane(.rect(cornerRadius: 18))
    }
}

struct Wave: Shape {
    var turn = 0.0

    var animatableData: Double {
        get { turn }
        set { turn = newValue }
    }

    func path(in r: CGRect) -> Path {
        let big = min(r.width, r.height) / 2
        let spots = (0 ... 41).map { i -> CGPoint in
            let (a, d) = ((Double(i) + turn * 2) * .pi / 20, big * (i % 2 == 0 ? 1 : 0.9))
            return CGPoint(x: r.midX + d * cos(a), y: r.midY + d * sin(a))
        }
        var p = Path()
        p.move(to: CGPoint(x: (spots[0].x + spots[1].x) / 2, y: (spots[0].y + spots[1].y) / 2))
        for i in 1 ... 40 { p.addArc(tangent1End: spots[i], tangent2End: spots[i + 1], radius: big * 0.1) }
        p.closeSubpath()
        return p
    }
}

struct Jolt {
    var size = 1.0
    var shift = 0.0
}

struct Power: View {
    let status: Int
    let blocked, down: Bool
    let size: CGFloat
    var sign: CGFloat = 28
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceMotion) private var calm
    @State private var turn = 0.0
    @State private var spins = false

    private var label: String {
        status == 1 ? t("Отменить подключение", "Cancel connection")
            : blocked ? t("Снять блокировку", "Unblock traffic")
            : status == 2 ? t("Отключить", "Disconnect") : t("Подключить", "Connect")
    }

    private var good: Bool { status == 2 && !down }

    private func line(_ ink: [Color]) -> Color {
        status == 3 || down ? .red : status == 1 ? .accentColor.opacity(0.7) : good ? ink[4] : ink[1].opacity(0.45)
    }

    var body: some View {
        let ink = inks(scheme == .dark)
        let pain = status == 3 && !calm ? 14.0 : 0
        Button { act("home:toggle") } label: {
            Image(systemName: "power").font(.system(size: sign, weight: .medium)).foregroundStyle(good ? ink[5] : ink[2])
                .frame(width: size, height: size).contentShape(Wave())
        }
        .buttonStyle(.plain)
        .modifier(Orb(turn: turn, fill: good ? ink[3] : ink[0], lit: good))
        .overlay { Wave(turn: turn).stroke(line(ink), lineWidth: good ? 2.25 : 1.75).allowsHitTesting(false) }
        .keyframeAnimator(initialValue: Jolt(), trigger: status) { view, jolt in
            view.scaleEffect(jolt.size).offset(x: jolt.shift)
        } keyframes: { _ in
            KeyframeTrack(\.size) {
                SpringKeyframe(good && !calm ? 1.05 : 1, duration: 0.2)
                SpringKeyframe(1, duration: 0.7, spring: .bouncy)
            }
            KeyframeTrack(\.shift) {
                LinearKeyframe(pain, duration: 0.05)
                LinearKeyframe(-pain * 0.7, duration: 0.1)
                LinearKeyframe(pain * 0.4, duration: 0.1)
                LinearKeyframe(-pain * 0.2, duration: 0.1)
                LinearKeyframe(0, duration: 0.1)
            }
        }
        .accessibilityLabel(label).help(label)
        .animation(.smooth(duration: 0.3), value: status)
        .onChange(of: status, initial: true) { _, now in
            if now == 1, !calm {
                spins = true
                withAnimation(.linear(duration: 0.7).repeatForever(autoreverses: false)) { turn += 1 }
            } else if spins {
                spins = false
                withAnimation(.easeOut(duration: 0.9)) { turn += 1 }
            }
        }
    }
}

struct Orb: ViewModifier {
    let turn: Double
    let fill: Color
    let lit: Bool

    func body(content: Content) -> some View {
        if gpu, #available(macOS 26, *) {
            content.glassEffect(lit ? .clear.tint(fill.opacity(0.4)).interactive() : .regular.interactive(), in: Wave(turn: turn))
        } else {
            content.background(fill, in: Wave(turn: turn))
        }
    }
}

struct Tile: ButtonStyle {
    var on = false
    var bare = false

    func makeBody(configuration c: Configuration) -> some View {
        Face(on: on, bare: bare, down: c.isPressed) { c.label.padding(.horizontal, 12).frame(maxWidth: .infinity) }
    }
}

struct Tab: ButtonStyle {
    let on: Bool
    var opens = false

    func makeBody(configuration c: Configuration) -> some View {
        Face(on: on, bare: true, down: c.isPressed) {
            HStack(spacing: 5) {
                c.label.fontWeight(.medium).lineLimit(1)
                if opens { Image(systemName: "chevron.down").font(.caption2.bold()) }
            }
            .foregroundStyle(on ? .primary : .secondary).padding(.horizontal, 11).frame(height: 28)
        }
    }
}

struct Face<Inner: View>: View {
    let on, bare, down: Bool
    @ViewBuilder let inner: Inner
    @State private var hot = false

    var body: some View {
        inner
            .background(
                on ? Color.accentColor.opacity(down ? 0.28 : hot ? 0.22 : 0.17) : Color.primary.opacity(down ? 0.11 : hot ? 0.08 : bare ? 0 : 0.045),
                in: .rect(cornerRadius: 14)
            )
            .contentShape(.rect(cornerRadius: 14))
            .onHover { hot = $0 }
            .animation(.easeOut(duration: 0.12), value: hot)
    }
}

struct CellRow: View {
    let cell: Cell
    var chevron = false
    var bare = false
    var high: CGFloat = 52
    let run: () -> Void

    var body: some View {
        Button(action: run) {
            HStack(spacing: 10) {
                if cell.flag.isEmpty {
                    Image(systemName: cell.id.isEmpty || cell.id == "auto" ? "sparkles" : "globe").foregroundStyle(.secondary).frame(width: 28)
                } else {
                    Flag(cell.flag, 28)
                }
                VStack(alignment: .leading, spacing: 1) {
                    Text(cell.name).fontWeight(.medium).lineLimit(1)
                    if !cell.line.isEmpty { Text(cell.line).font(.callout).foregroundStyle(cell.bad ? .red : .secondary).lineLimit(1) }
                }
                Spacer(minLength: 4)
                if cell.waiting {
                    ProgressView().controlSize(.small)
                } else if !cell.ping.isEmpty {
                    Text(cell.ping).font(.callout).foregroundStyle(shade(cell.tone)).monospacedDigit()
                }
                if chevron { Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(.tertiary) }
            }
            .frame(minHeight: high)
            .opacity(cell.off ? 0.5 : 1)
        }
        .buttonStyle(Tile(on: cell.on && !chevron, bare: bare))
    }
}
