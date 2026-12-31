import AppKit
import ServiceManagement
import SwiftUI
import UserNotifications

public typealias Act = @convention(c) (UnsafePointer<CChar>?, UnsafePointer<CChar>?) -> Void
public typealias Ask = @convention(c) (UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>?
public typealias Free = @convention(c) (UnsafeMutablePointer<CChar>?) -> Void
public typealias Sky = @convention(c) (UnsafePointer<Float>?, UInt32, UInt32, UInt32, UInt32, UInt32, UnsafeMutablePointer<UInt8>?) -> Void
public typealias Orbs = @convention(c) (UInt32, Bool, UnsafeMutablePointer<UInt32>?) -> Void
public typealias Pic = @convention(c) (UnsafePointer<CChar>?, UnsafeMutablePointer<Int>?) -> UnsafePointer<UInt8>?

private var toAct: Act?
private var toAsk: Ask?
private var toFree: Free?
private(set) var toSky: Sky?
private(set) var toOrbs: Orbs?
private(set) var toFlag: Pic?

func act(_ id: String, _ value: String = "") { toAct?(id, value) }

func act(_ id: String, _ on: Bool) { act(id, on ? "1" : "0") }

func ask(_ id: String) -> [Opt] {
    guard let raw = toAsk?(id) else { return [] }
    defer { toFree?(raw) }
    let data = Data(bytes: raw, count: strlen(raw))
    return ((try? JSONSerialization.jsonObject(with: data)) as? [Dict] ?? []).map(Opt.init)
}

@_cdecl("rynet_start")
public func start(_ act: @escaping Act, _ ask: @escaping Ask, _ free: @escaping Free, _ sky: @escaping Sky, _ orbs: @escaping Orbs, _ flag: @escaping Pic) {
    (toAct, toAsk, toFree, toSky, toOrbs, toFlag) = (act, ask, free, sky, orbs, flag)
}

@_cdecl("rynet_login")
public func login(_ on: Bool) -> Int32 {
    let own = SMAppService.mainApp
    do {
        if on { try own.register() } else if own.status != .notRegistered, own.status != .notFound { try own.unregister() }
    } catch {
        NSLog("login item: %@", error.localizedDescription)
        if own.status != .requiresApproval { return 1 }
    }
    if on, own.status == .requiresApproval {
        SMAppService.openSystemSettingsLoginItems()
        return 2
    }
    return 0
}

@_cdecl("rynet_push")
public func push(_ text: UnsafePointer<CChar>) {
    let data = Data(bytes: text, count: strlen(text))
    if let d = (try? JSONSerialization.jsonObject(with: data)) as? Dict { Model.shared.apply(d) }
}

@_cdecl("rynet_show")
public func show() { Desk.shared.show() }

@_cdecl("rynet_close")
public func close() { Desk.shared.close() }

@_cdecl("rynet_notify")
public func notify(_ title: UnsafePointer<CChar>, _ text: UnsafePointer<CChar>) -> Bool {
    if Bundle.main.bundleIdentifier == nil { return false }
    let news = UNMutableNotificationContent()
    (news.title, news.body) = (String(cString: title), String(cString: text))
    let center = UNUserNotificationCenter.current()
    center.delegate = Bell.shared
    center.requestAuthorization(options: [.alert]) { allowed, _ in
        if allowed { center.add(UNNotificationRequest(identifier: "status", content: news, trigger: nil)) }
    }
    return true
}

@_cdecl("rynet_admin")
public func admin(_ script: UnsafePointer<CChar>, _ prompt: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    let quoted = [script, prompt].map {
        "\"" + String(cString: $0).replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"") + "\""
    }
    var fault: NSDictionary?
    let run = NSAppleScript(source: "do shell script \(quoted[0]) with prompt \(quoted[1]) with administrator privileges")
    if run?.executeAndReturnError(&fault) != nil, fault == nil { return nil }
    let text = fault?[NSAppleScript.errorMessage] as? String ?? ""
    return strdup("\(text) (\(fault?[NSAppleScript.errorNumber] as? Int ?? 0))")
}

final class Bell: NSObject, UNUserNotificationCenterDelegate {
    static let shared = Bell()

    func userNotificationCenter(_: UNUserNotificationCenter, willPresent _: UNNotification, withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void) {
        done([.banner, .list])
    }

    func userNotificationCenter(_: UNUserNotificationCenter, didReceive _: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void) {
        DispatchQueue.main.async {
            act("mac:show")
            done()
        }
    }
}

final class Desk: NSObject, NSWindowDelegate, NSMenuItemValidation {
    static let shared = Desk()

    private var main: NSWindow?
    private var prefs: NSWindow?
    private static let least = NSSize(width: 640, height: 480)
    private static let small = NSSize(width: 620, height: 420)
    private var quiet = false

    var prefsInFront: Bool { prefs?.isKeyWindow ?? false }

    private func window<V: View>(_ view: V, _ size: NSSize, _ least: NSSize, _ name: String, _ title: String) -> NSWindow {
        let host = NSHostingController(rootView: view)
        host.sceneBridgingOptions = [.all]
        host.sizingOptions = []
        let w = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [], backing: .buffered, defer: true)
        w.title = title
        w.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        w.hasShadow = true
        w.toolbarStyle = .unified
        w.contentViewController = host
        w.tabbingMode = .disallowed
        w.isReleasedWhenClosed = false
        w.setContentSize(size)
        w.center()
        w.setFrameAutosaveName(name)
        w.minSize = least
        if w.frame.width < least.width || w.frame.height < least.height { w.setContentSize(size) }
        w.delegate = self
        return w
    }

    func show() {
        dress(Model.shared.shell.theme)
        if main == nil {
            let w = window(MainView(), NSSize(width: 1100, height: 720), Desk.least, "home", "ryNet")
            main = w
        }
        main?.makeKeyAndOrderFront(nil)
        NSApp.activate()
        DispatchQueue.main.async { self.fillMenu() }
    }

    func showPrefs() {
        if prefs == nil {
            let w = window(PrefsView(), NSSize(width: 720, height: 600), Desk.small, "settings", t("Настройки", "Settings"))
            w.styleMask.remove(.miniaturizable)
            w.collectionBehavior = .fullScreenNone
            w.standardWindowButton(.zoomButton)?.isEnabled = false
            prefs = w
        }
        prefs?.makeKeyAndOrderFront(nil)
        NSApp.activate()
        act("mac:prefs", true)
    }

    func close() {
        quiet = true
        prefs?.close()
        main?.close()
        (prefs, main) = (nil, nil)
        NSApp.appearance = nil
        quiet = false
    }

    func windowWillResize(_ w: NSWindow, to size: NSSize) -> NSSize {
        let least = w === prefs ? Desk.small : Desk.least
        if w.minSize != least { w.minSize = least }
        return NSSize(width: max(size.width, least.width), height: max(size.height, least.height))
    }

    func dress(_ theme: String) {
        switch theme {
        case "light": NSApp.appearance = NSAppearance(named: .aqua)
        case "dark", "amoled": NSApp.appearance = NSAppearance(named: .darkAqua)
        default: NSApp.appearance = nil
        }
    }

    private func seen() {
        let on = [main, prefs].contains { $0.map { $0.isVisible && $0.occlusionState.contains(.visible) } ?? false }
        if !quiet { act("mac:seen", on) }
    }

    func windowDidChangeOcclusionState(_: Notification) { seen() }

    func windowDidBecomeKey(_: Notification) { act("mac:focus", true) }

    func windowDidResignKey(_: Notification) { act("mac:focus", false) }

    func windowWillClose(_ n: Notification) {
        if quiet { return }
        if n.object as? NSWindow === prefs {
            prefs = nil
            act("mac:prefs", false)
        } else {
            main = nil
            if prefs == nil { act("mac:closed") }
        }
        DispatchQueue.main.async {
            if self.main == nil, self.prefs == nil { act("mac:closed") }
        }
    }

    private func fillMenu() {
        let bar = NSMenu()
        func menu(_ title: String, _ items: [NSMenuItem]) -> NSMenu {
            let m = NSMenu(title: title)
            items.forEach(m.addItem)
            let top = NSMenuItem()
            top.submenu = m
            bar.addItem(top)
            return m
        }
        func item(_ title: String, _ action: Selector?, _ key: String = "", own: Bool = false) -> NSMenuItem {
            let i = NSMenuItem(title: title, action: action, keyEquivalent: key)
            if own { i.target = self }
            return i
        }
        let line = NSMenuItem.separator
        let others = item(t("Скрыть остальные", "Hide Others"), #selector(NSApplication.hideOtherApplications(_:)), "h")
        others.keyEquivalentModifierMask = [.command, .option]
        let services = item(t("Службы", "Services"), nil)
        let offers = NSMenu()
        services.submenu = offers
        _ = menu("ryNet", [
            item(t("О программе ryNet", "About ryNet"), #selector(NSApplication.orderFrontStandardAboutPanel(_:))),
            line(),
            item(t("Настройки…", "Settings…"), #selector(openPrefs), ",", own: true),
            line(),
            services,
            line(),
            item(t("Скрыть ryNet", "Hide ryNet"), #selector(NSApplication.hide(_:)), "h"),
            others,
            item(t("Показать все", "Show All"), #selector(NSApplication.unhideAllApplications(_:))),
            line(),
            item(t("Завершить ryNet", "Quit ryNet"), #selector(leave), "q", own: true),
        ])
        _ = menu(t("Файл", "File"), [
            item(t("Добавить…", "Add…"), #selector(add), "n", own: true),
            line(),
            item(t("Закрыть", "Close"), #selector(NSWindow.performClose(_:)), "w"),
        ])
        let redo = item(t("Повторить", "Redo"), Selector(("redo:")), "z")
        redo.keyEquivalentModifierMask = [.command, .shift]
        _ = menu(t("Правка", "Edit"), [
            item(t("Отменить", "Undo"), Selector(("undo:")), "z"),
            redo,
            line(),
            item(t("Вырезать", "Cut"), #selector(NSText.cut(_:)), "x"),
            item(t("Скопировать", "Copy"), #selector(NSText.copy(_:)), "c"),
            item(t("Вставить", "Paste"), #selector(paste(_:)), "v"),
            item(t("Выбрать все", "Select All"), #selector(NSText.selectAll(_:)), "a"),
            line(),
            item(t("Найти", "Find"), #selector(find), "f", own: true),
        ])
        let order = item(t("Сортировка серверов", "Sort Servers"), nil)
        order.submenu = NSMenu()
        for (id, text) in [("default", t("По умолчанию", "Default")), ("ping", t("По пингу", "By Ping")), ("name", t("А–Я", "A–Z"))] {
            let one = item(text, #selector(sort(_:)), own: true)
            one.representedObject = id
            order.submenu?.addItem(one)
        }
        let side = item(t("Показать или скрыть боковое меню", "Show or Hide Sidebar"), #selector(NSSplitViewController.toggleSidebar(_:)), "s")
        side.keyEquivalentModifierMask = [.command, .control]
        let full = item(t("Полноэкранный режим", "Full Screen"), #selector(NSWindow.toggleFullScreen(_:)), "f")
        full.keyEquivalentModifierMask = [.command, .control]
        _ = menu(t("Вид", "View"), [
            item(t("Главная", "Home"), #selector(home), "1", own: true),
            item(t("Маршруты", "Routes"), #selector(routes), "2", own: true),
            item(t("Логи", "Logs"), #selector(logs), "3", own: true),
            line(),
            order,
            line(),
            side,
            full,
        ])
        _ = menu(t("Подключение", "Connection"), [
            item(t("Подключить", "Connect"), #selector(toggle), "k", own: true),
            item(t("Проверить скорость", "Test Speed"), #selector(speed), own: true),
            line(),
            item(t("Обновить подписки", "Update Subscriptions"), #selector(refresh), "r", own: true),
            item(t("Проверить пинг", "Check Ping"), #selector(ping), "p", own: true),
        ])
        let windows = menu(t("Окно", "Window"), [
            item(t("Свернуть", "Minimize"), #selector(NSWindow.performMiniaturize(_:)), "m"),
            item(t("Масштаб", "Zoom"), #selector(NSWindow.performZoom(_:))),
        ])
        let help = menu(t("Справка", "Help"), [item(t("Сайт и документация", "Site and Docs"), #selector(site), "?", own: true)])
        NSApp.mainMenu = bar
        NSApp.servicesMenu = offers
        NSApp.windowsMenu = windows
        NSApp.helpMenu = help
    }

    @objc private func openPrefs() { showPrefs() }
    @objc private func leave() { act("mac:quit") }
    @objc private func add() { act("srv:add") }
    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        if item.action == #selector(toggle) {
            item.title = [0, 3].contains(Model.shared.home.status) ? t("Подключить", "Connect") : t("Отключить", "Disconnect")
        }
        if item.action == #selector(sort(_:)) { item.state = item.representedObject as? String == Model.shared.servers.sort ? .on : .off }
        return true
    }

    @objc private func sort(_ item: NSMenuItem) { act("sort:", item.representedObject as? String ?? "") }
    @objc private func home() { act("nav:home") }
    @objc private func routes() { act("nav:routes") }
    @objc private func logs() { act("nav:log") }
    @objc private func site() { act("s:site") }
    @objc private func toggle() { act("home:toggle") }
    @objc private func speed() { act("nav:speed") }
    @objc private func refresh() { act("srv:refresh") }
    @objc private func ping() { act("srv:ping") }

    @objc private func find() {
        let m = Model.shared
        if m.shell.nav == "routes" { return }
        if m.shell.nav == "home", !m.split { act("nav:servers") }
        DispatchQueue.main.async { m.seek = true }
    }
    @objc func paste(_: Any?) { act("win:paste") }
}
