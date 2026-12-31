import AppKit
import SwiftUI

@_cdecl("rynet_setup")
public func setup() {
    let app = NSApplication.shared
    app.setActivationPolicy(.regular)
    let menu = NSMenu()
    menu.addItem(withTitle: t("Завершить ryNet", "Quit ryNet"), action: #selector(NSApplication.terminate), keyEquivalent: "q")
    let bar = NSMenu()
    bar.addItem(withTitle: "ryNet", action: nil, keyEquivalent: "").submenu = menu
    app.mainMenu = bar
    app.delegate = Setup.shared
    app.run()
}

@Observable
final class Setup: NSObject, NSApplicationDelegate {
    static let shared = Setup()

    enum Stage { case ready, busy, done }

    private(set) var stage = Stage.ready
    private(set) var fault = ""
    @ObservationIgnored private var window: NSWindow?
    @ObservationIgnored private let files = FileManager.default
    let old: Bool
    private let target: URL

    override init() {
        let own = files.homeDirectoryForCurrentUser.appending(path: "Applications")
        let folder = files.isWritableFile(atPath: "/Applications") ? URL(filePath: "/Applications") : own
        target = folder.appending(path: "ryNet.app")
        old = files.fileExists(atPath: target.path)
        super.init()
    }

    func applicationDidFinishLaunching(_: Notification) {
        let w = NSWindow(contentRect: NSRect(origin: .zero, size: SetupView.size), styleMask: [.titled, .closable, .fullSizeContentView], backing: .buffered, defer: false)
        w.title = "ryNet"
        w.titleVisibility = .hidden
        w.titlebarAppearsTransparent = true
        w.isMovableByWindowBackground = true
        w.isReleasedWhenClosed = false
        w.contentView = NSHostingView(rootView: SetupView())
        w.center()
        w.makeKeyAndOrderFront(nil)
        NSApp.activate()
        window = w
    }

    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool { true }

    func applicationShouldTerminate(_: NSApplication) -> NSApplication.TerminateReply { stage == .busy ? .terminateCancel : .terminateNow }

    @MainActor func run() {
        if stage != .ready { return }
        (stage, fault) = (.busy, "")
        Task {
            let begun = ContinuousClock.now
            do {
                try await quitOld()
                try await Task.detached { [self] in try copy() }.value
                try? await Task.sleep(until: begun + .seconds(1.2))
                stage = .done
                try? await Task.sleep(for: .seconds(0.6))
                let how = NSWorkspace.OpenConfiguration()
                how.createsNewApplicationInstance = true
                _ = try await NSWorkspace.shared.openApplication(at: target, configuration: how)
                eject()
                NSApp.terminate(nil)
            } catch {
                (stage, fault) = (.ready, error.localizedDescription)
            }
        }
    }

    @MainActor private func quitOld() async throws {
        let mine = ProcessInfo.processInfo.processIdentifier
        let others = NSRunningApplication.runningApplications(withBundleIdentifier: Bundle.main.bundleIdentifier ?? "").filter { $0.processIdentifier != mine }
        others.forEach { $0.terminate() }
        for _ in 0 ..< 50 where others.contains(where: { !$0.isTerminated }) { try await Task.sleep(for: .seconds(0.2)) }
        if others.contains(where: { !$0.isTerminated }) { throw Trouble() }
    }

    private struct Trouble: LocalizedError {
        var errorDescription: String? { t("Закройте ryNet и повторите", "Quit ryNet and try again") }
    }

    private func copy() throws {
        let folder = target.deletingLastPathComponent()
        try files.createDirectory(at: folder, withIntermediateDirectories: true)
        let fresh = folder.appending(path: ".ryNet-\(UUID().uuidString).app")
        defer { try? files.removeItem(at: fresh) }
        try files.copyItem(at: Bundle.main.bundleURL, to: fresh)
        let strip = Process()
        strip.executableURL = URL(filePath: "/usr/bin/xattr")
        strip.arguments = ["-dr", "com.apple.quarantine", fresh.path]
        strip.standardError = FileHandle.nullDevice
        try strip.run()
        strip.waitUntilExit()
        if files.fileExists(atPath: target.path) { _ = try files.replaceItemAt(target, withItemAt: fresh) } else { try files.moveItem(at: fresh, to: target) }
    }

    private func eject() {
        let disks = files.mountedVolumeURLs(includingResourceValuesForKeys: [.volumeIsReadOnlyKey]) ?? []
        for disk in disks where disk.lastPathComponent.hasPrefix("ryNet") && files.fileExists(atPath: disk.appending(path: "ryNet.app").path) {
            guard (try? disk.resourceValues(forKeys: [.volumeIsReadOnlyKey]))?.volumeIsReadOnly == true else { continue }
            let later = Process()
            later.executableURL = URL(filePath: "/bin/sh")
            later.arguments = ["-c", "while kill -0 $1 2>/dev/null; do sleep 0.2; done; for n in 1 2 3 4 5 6 7 8 9 10; do hdiutil detach -quiet \"$2\" && break; sleep 1; done", "sh", "\(ProcessInfo.processInfo.processIdentifier)", disk.path]
            try? later.run()
        }
    }
}

struct SetupView: View {
    static let size = NSSize(width: 400, height: 420)
    private static let orb: CGFloat = 148
    private static let top: CGFloat = 72

    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceMotion) private var calm
    @State private var turn = 0.0

    private var it: Setup { .shared }

    var body: some View {
        let (ink, lit) = (inks(scheme == .dark), it.stage != .ready)
        VStack(spacing: 0) {
            Button { it.run() } label: {
                Image(systemName: it.stage == .done ? "checkmark" : "arrow.down").font(.system(size: 40, weight: .medium))
                    .foregroundStyle(lit ? ink[5] : ink[2]).contentTransition(.symbolEffect(.replace))
                    .frame(width: Self.orb, height: Self.orb).contentShape(Wave())
            }
            .buttonStyle(.plain)
            .modifier(Orb(turn: turn, fill: lit ? ink[3] : ink[0], lit: lit))
            .overlay { Wave(turn: turn).stroke(lit ? ink[4] : ink[1].opacity(0.45), lineWidth: lit ? 2.25 : 1.75).allowsHitTesting(false) }
            .accessibilityHidden(true)
            .padding(.top, Self.top)
            Text("ryNet").font(.largeTitle.weight(.semibold)).padding(.top, 22)
            Text(it.fault.isEmpty ? Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "" : it.fault)
                .foregroundStyle(it.fault.isEmpty ? Color.secondary : .red).multilineTextAlignment(.center).lineLimit(2).padding(.horizontal, 24).padding(.top, 2)
            Spacer(minLength: 0)
            ZStack {
                if lit {
                    Text(label).foregroundStyle(.secondary)
                } else {
                    Button { it.run() } label: { Text(label).frame(minWidth: 140) }
                        .main().controlSize(.large).keyboardShortcut(.defaultAction)
                }
            }
            .frame(height: 32).padding(.bottom, 32)
        }
        .frame(width: Self.size.width, height: Self.size.height)
        .background {
            Ground(
                look: "dots", lit: lit, held: false, full: Self.size.width, inset: 0,
                spot: CGPoint(x: Self.size.width / 2, y: Self.top + Self.orb / 2), core: Self.orb / 2
            )
            .allowsHitTesting(false).accessibilityHidden(true)
        }
        .ignoresSafeArea()
        .animation(.smooth(duration: 0.3), value: it.stage)
        .onChange(of: it.stage) { _, now in
            if calm { return }
            if now == .busy {
                withAnimation(.linear(duration: 0.7).repeatForever(autoreverses: false)) { turn += 1 }
            } else {
                withAnimation(.easeOut(duration: 0.9)) { turn += 1 }
            }
        }
    }

    private var label: String {
        switch it.stage {
        case .ready: it.old ? t("Обновить", "Update") : t("Установить", "Install")
        case .busy: it.old ? t("Обновляется…", "Updating…") : t("Устанавливается…", "Installing…")
        case .done: t("Готово", "Done")
        }
    }
}
