import AppKit
import SwiftUI

@_cdecl("rynet_mini")
public func mini(_ at: UnsafeMutableRawPointer?) {
    if let at { Drop.shared.show(Unmanaged<NSView>.fromOpaque(at).takeUnretainedValue()) } else { Drop.shared.close() }
}

final class Drop: NSObject, NSPopoverDelegate {
    static let shared = Drop()

    private var open: NSPopover?
    private var watch: Any?

    func show(_ at: NSView) {
        close()
        Desk.shared.dress(Model.shared.shell.theme)
        let host = NSHostingController(rootView: MiniView().environment(Model.shared))
        host.sizingOptions = .preferredContentSize
        let p = NSPopover()
        p.contentViewController = host
        p.behavior = .transient
        p.delegate = self
        p.show(relativeTo: at.bounds, of: at, preferredEdge: .minY)
        host.view.window?.makeKey()
        watch = NSEvent.addGlobalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown]) { [weak self] _ in self?.close() }
        open = p
    }

    func close() { open?.close() }

    func popoverWillClose(_: Notification) {
        if let watch { NSEvent.removeMonitor(watch) }
        (watch, open) = (nil, nil)
        act("mac:mini")
    }
}

struct MiniView: View {
    @Environment(Model.self) private var model
    @State private var kept: CGFloat = 0

    private static let side: CGFloat = 16
    private static let high: CGFloat = 112
    private static let orb: CGFloat = 72
    private static let width: CGFloat = 336
    private static let row: CGFloat = 48

    private var h: Home { model.home }
    private var bad: Bool { h.status == 3 || h.down }

    var body: some View {
        VStack(spacing: 0) {
            head
            if h.status == 3 || h.status == 1 && !h.why.isEmpty { trouble }
            ModeSwitch(proxy: h.proxy)
            .padding(.horizontal, Self.side)
            subs
            if model.servers.empty {
                Text(t("В этой подписке нет серверов", "No servers in this subscription")).foregroundStyle(.secondary).frame(height: room)
            } else {
                list
            }
            Divider()
            foot
        }
        .frame(width: Self.width)
        .overlay(alignment: .bottom) { Notice().padding(.bottom, 44) }
        .background(alignment: .top) {
            Ground(
                look: h.ground, lit: h.status == 2 && !h.down || model.held, held: model.held, full: Self.width, inset: 1,
                spot: CGPoint(x: Self.width - Self.side - Self.orb / 2, y: Self.high / 2), core: Self.orb / 2
            )
            .frame(height: Self.high).allowsHitTesting(false).accessibilityHidden(true)
        }
        .animation(.smooth(duration: 0.25), value: h.status)
        .onChange(of: whole, initial: true) { kept = max(kept, whole) }
    }

    private var head: some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                Text(h.title).font(.title3.weight(.semibold)).foregroundStyle(bad ? .red : .primary).lineLimit(1).minimumScaleFactor(0.8)
                HStack(spacing: 6) {
                    if h.named, !h.card.flag.isEmpty { Flag(h.card.flag, 20) }
                    Text(h.named ? h.card.name : h.place).foregroundStyle(.secondary).lineLimit(1)
                }
                if h.status == 2 {
                    HStack(spacing: 10) {
                        if h.since > 0 { Text(Date(timeIntervalSince1970: Double(h.since) / 1000), style: .timer) }
                        Label(amount(model.down), systemImage: "arrow.down")
                        Label(amount(model.up), systemImage: "arrow.up")
                    }
                    .labelStyle(Tight()).font(.callout).monospacedDigit().foregroundStyle(.secondary).lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Power(status: h.status, blocked: h.blocked, down: h.down, size: Self.orb, sign: 24)
        }
        .padding(.horizontal, Self.side).frame(height: Self.high)
    }

    private var trouble: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !h.why.isEmpty { Text(h.why).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }
            if h.status == 3 {
                HStack {
                    Button(h.blocked ? t("Снять блокировку", "Unblock traffic") : t("Повторить", "Retry")) { act(h.blocked ? "home:off" : "home:retry") }.main()
                    if h.portBusy { Button(t("Сменить порт", "Change port")) { act("home:port") }.main(false) }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Self.side).padding(.bottom, 14)
    }

    private var subs: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                if model.shell.subs.count > 1 {
                    ScrollView(.horizontal) {
                        HStack(spacing: 4) {
                            ForEach(model.shell.subs, id: \.id) { x in
                                Button(x.text) { act("srv:sub", x.id) }.buttonStyle(Tab(on: !model.shell.all && x.id == model.shell.shown))
                            }
                        }
                    }
                    .scrollIndicators(.never)
                } else {
                    Text(model.shell.subs.first?.text ?? "").fontWeight(.medium).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
                PingButton().labelStyle(.iconOnly).buttonStyle(.borderless)
            }
            .frame(height: 28)
            if !model.servers.left.isEmpty { Text(model.servers.left).font(.callout).foregroundStyle(.secondary).lineLimit(1).frame(height: 16) }
        }
        .padding(.horizontal, Self.side).padding(.vertical, 10)
    }

    private func titled(_ b: Block) -> Bool { !b.note.isEmpty || !b.title.isEmpty && model.blocks.count > 1 }

    private var line: CGFloat { model.servers.left.isEmpty ? 0 : 22 }
    private var whole: CGFloat { line + (model.servers.empty ? 72 : tall) }
    private var room: CGFloat { max(kept, whole) - line }

    private var tall: CGFloat {
        let all = model.blocks.reduce(8) { $0 + CGFloat($1.cells.count) * Self.row + (titled($1) ? 30 : 0) }
        return all < Self.row * 6.5 ? all : Self.row * 5.5
    }

    private var list: some View {
        ScrollViewReader { reader in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(model.blocks) { b in
                        if titled(b) {
                            Text(b.title.isEmpty ? b.note : b.title).font(.subheadline.weight(.semibold)).foregroundStyle(.secondary)
                                .lineLimit(1).padding(.leading, 8).frame(height: 30, alignment: .bottomLeading)
                        }
                        ForEach(b.cells) { MiniRow(spot: $0, high: Self.row).id($0.id) }
                    }
                }
                .padding(.horizontal, 8).padding(.bottom, 8)
            }
            .frame(height: room)
            .scrollBounceBehavior(.basedOnSize)
            .onAppear {
                if let on = model.blocks.flatMap(\.cells).first(where: { $0.cell.on }) { reader.scrollTo(on.id, anchor: .center) }
            }
        }
    }

    private var foot: some View {
        HStack(spacing: 14) {
            Button(t("Открыть ryNet", "Open ryNet")) { act("mini:open") }.main(false)
            Spacer()
            Button { act("mini:settings") } label: { Label(t("Настройки", "Settings"), systemImage: "gearshape").labelStyle(.iconOnly) }
                .help(t("Настройки", "Settings")).buttonStyle(.borderless)
            Button(t("Завершить", "Quit")) { act("mac:quit") }.buttonStyle(.borderless)
        }
        .padding(.horizontal, Self.side).padding(.vertical, 10)
    }
}

struct MiniRow: View {
    let spot: Spot
    let high: CGFloat

    var body: some View { CellRow(cell: spot.cell, bare: true, high: high) { act("srv:pick", spot.id) } }
}
