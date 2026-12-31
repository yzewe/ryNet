import Observation
import SwiftUI

typealias Dict = [String: Any]

extension Dictionary where Key == String, Value == Any {
    func s(_ k: String) -> String { self[k] as? String ?? "" }
    func b(_ k: String) -> Bool { self[k] as? Bool ?? false }
    func i(_ k: String) -> Int { (self[k] as? NSNumber)?.intValue ?? 0 }
    func d(_ k: String) -> Double { (self[k] as? NSNumber)?.doubleValue ?? 0 }
    func all(_ k: String) -> [Dict] { self[k] as? [Dict] ?? [] }
    func one(_ k: String) -> Dict { self[k] as? Dict ?? [:] }
}

struct Opt: Equatable {
    let id, text, sub, icon, kind: String
    let on, off, bad: Bool
    let color: Int
    let fill: Double

    var aside: Bool { kind == "flat" && id != "close" }

    init(_ d: Dict) {
        id = d.s("id")
        text = d.s("text")
        sub = d.s("sub")
        icon = d.s("icon")
        kind = d.s("kind")
        on = d.b("on")
        off = d.b("off")
        bad = d.b("bad")
        color = d.i("color")
        fill = d.d("fill")
    }
}

func emblem(_ flag: String, _ name: String) -> (String, String) {
    guard flag.isEmpty, let own = name.first, own.unicodeScalars.first?.properties.isEmojiPresentation == true else { return (flag, name) }
    let rest = name.dropFirst().trimmingCharacters(in: .whitespaces)
    return rest.isEmpty ? (flag, name) : (String(own), rest)
}

struct Row: Equatable {
    let id, kind, icon, flag, title, sub, note, value: String
    let on, off, bad, nest: Bool
    let tone, at, of: Int
    let opts: [Opt]

    init(_ d: Dict) {
        id = d.s("id")
        kind = d.s("kind")
        let (glyph, mark, text) = (d.s("icon"), d.s("flag"), d.s("title"))
        (flag, title) = glyph == "globe" ? emblem(mark, text) : (mark, text)
        icon = glyph == "globe" && !flag.isEmpty ? "" : glyph
        sub = d.s("sub")
        note = d.s("note")
        value = d.s("value")
        on = d.b("on")
        off = d.b("off")
        bad = d.b("bad")
        nest = d.b("nest")
        tone = d.i("tone")
        at = d.i("at")
        of = d.i("of")
        opts = d.all("opts").map(Opt.init)
    }
}

struct Bunch: Identifiable {
    let id: String
    let title, about, foot: String
    let rows: [(id: String, row: Row)]
    var top: [(id: String, row: Row)] = []
    var tail: [(id: String, row: Row)] = []

    var bare: Bool { title.isEmpty && Bunch.loose(rows) }
    var above: Bool { !top.isEmpty || !title.isEmpty || !about.isEmpty }
    var below: Bool { !tail.isEmpty || !foot.isEmpty }

    private static func loose(_ rows: [(id: String, row: Row)]) -> Bool {
        rows.allSatisfy { ["btns", "empty", "image", "text", "wait"].contains($0.row.kind) }
    }

    static func split(_ rows: [Row]) -> [Bunch] {
        var out: [Bunch] = []
        var title = ""
        var about = ""
        var held: [(id: String, row: Row)] = []
        var seen: [String: Int] = [:]
        func close() {
            func plain(_ one: (id: String, row: Row)?) -> Bool {
                held.count > 1 && !(title.isEmpty && loose(held)) && one.map { $0.row.kind == "text" && !$0.row.bad && !$0.row.on && $0.row.tone == 0 } ?? false
            }
            var foot = ""
            if about.isEmpty, plain(held.first) { about = held.removeFirst().row.title }
            if plain(held.last) { foot = held.removeLast().row.title }
            if !held.isEmpty || !title.isEmpty {
                out.append(Bunch(id: "\(out.count)/\(title)", title: title, about: about, foot: foot, rows: held))
            }
            (title, about, held) = ("", "", [])
        }
        for r in rows {
            if r.kind == "head" {
                close()
                (title, about) = (r.title, r.sub)
            } else if r.kind == "gap" {
                close()
            } else {
                let name = r.kind + r.id
                seen[name, default: 0] += 1
                held.append((id: "\(name)#\(seen[name] ?? 0)", row: r))
            }
        }
        close()
        if out.allSatisfy(\.bare) { return out }
        var full: [Bunch] = []
        var early: [(id: String, row: Row)] = []
        for var b in out {
            if !b.bare {
                (b.top, early) = (early, [])
                full.append(b)
            } else if full.isEmpty {
                early += b.rows
            } else {
                full[full.count - 1].tail += b.rows
            }
        }
        return full
    }
}

struct Cell: Equatable {
    let id, name, line, flag, ping: String
    let tone: Int
    let on, off, bad, waiting: Bool

    init(_ d: Dict) {
        id = d.s("id")
        (flag, name) = emblem(d.s("flag"), d.s("name"))
        line = d.s("line")
        ping = d.s("ping")
        tone = d.i("tone")
        on = d.b("on")
        off = d.b("off")
        bad = d.b("bad")
        waiting = d.b("waiting")
    }
}

@Observable
final class Spot: Identifiable {
    let id: String
    var cell: Cell

    init(_ cell: Cell) { (id, self.cell) = (cell.id, cell) }
}

struct Block: Identifiable {
    let id: String
    let title, note: String
    let auto: Bool
    let cells: [Spot]

    static func split(_ strips: [Dict], _ spot: (Dict) -> Spot) -> [Block] {
        var out: [Block] = []
        var title = ""
        var note = ""
        var cells: [Spot] = []
        func close() {
            if !cells.isEmpty || !note.isEmpty {
                out.append(Block(id: "\(out.count)/\(title)", title: title, note: note, auto: false, cells: cells))
            }
            (title, note, cells) = ("", "", [])
        }
        for s in strips {
            switch s.s("kind") {
            case "head":
                close()
                (title, note) = (s.s("title"), s.s("note"))
            case "auto":
                close()
                out.append(Block(id: "auto", title: "", note: "", auto: true, cells: s.all("cells").map(spot)))
            case "note":
                close()
                note = s.s("note")
                close()
            case "cells":
                cells += s.all("cells").map(spot)
            default:
                break
            }
        }
        close()
        return out
    }
}

struct Shell {
    var ru = Locale.preferredLanguages.first?.hasPrefix("ru") ?? false
    var nav = "home"
    var theme = "system"
    var intro = false
    var introBack = false
    var introHwid = false
    var introLink = ""
    var introError = ""
    var busy = false
    var notice = ""
    var picking = false
    var arranging = false
    var all = false
    var shown = ""
    var subs: [Opt] = []

    init() {}

    init(_ d: Dict) {
        ru = d.b("ru")
        nav = d.s("nav")
        theme = d.s("theme")
        intro = d.b("intro")
        introBack = d.b("introBack")
        introHwid = d.b("introHwid")
        introLink = d.s("introLink")
        introError = d.s("introError")
        busy = d.b("busy")
        notice = d.s("notice")
        picking = d.b("picking")
        arranging = d.b("arranging")
        all = d.b("all")
        shown = d.s("shown")
        subs = d.all("subs").map(Opt.init)
    }
}

struct Home {
    var status = 0
    var title = ""
    var place = ""
    var named = false
    var why = ""
    var details = ""
    var portBusy = false
    var blocked = false
    var down = false
    var since = 0
    var ip = ""
    var ipFlag = ""
    var proxy = false
    var ground = "dots"
    var alert = ""
    var alertLists = false
    var alertBusy = false
    var auto = false
    var card = Cell([:])
    var chain: Cell?

    init() {}

    init(_ d: Dict) {
        status = d.i("status")
        title = d.s("title")
        place = d.s("place")
        named = d.b("named")
        why = d.s("why")
        details = d.s("details")
        portBusy = d.b("portBusy")
        blocked = d.b("blocked")
        down = d.b("down")
        since = d.i("since")
        ip = d.s("ip")
        ipFlag = d.s("ipFlag")
        proxy = d.b("proxy")
        ground = d.s("ground")
        alert = d.s("alert")
        alertLists = d.b("alertLists")
        alertBusy = d.b("alertBusy")
        auto = d.b("auto")
        card = Cell(d.one("card"))
        chain = d["chain"].flatMap { $0 as? Dict }.map(Cell.init)
    }
}

struct Servers {
    var empty = false
    var title = ""
    var facts = ""
    var left = ""
    var sort = "default"
    var wide = false
    var chain = false

    init() {}

    init(_ d: Dict) {
        empty = d.b("empty")
        title = d.s("title")
        facts = d.s("facts")
        left = d.s("left")
        sort = d.s("sort")
        wide = d.b("wide")
        chain = d.b("chain")
    }
}

struct Routes {
    var tabs: [Opt] = []
    var groups: [Bunch] = []
    var open = false
    var back = false
    var key = 0
    var title = ""
    var hint = ""
    var query = ""
    var tools: [Opt] = []
    var pane: [Bunch] = []
    var bar: Row?

    init() {}

    init(_ d: Dict) {
        tabs = d.all("tabs").map(Opt.init)
        groups = Bunch.split(d.all("rows").map(Row.init))
        open = d.b("open")
        back = d.b("back")
        key = d.i("key")
        title = d.s("title")
        hint = d.s("hint")
        query = d.s("query")
        tools = d.all("tools").map(Opt.init)
        pane = Bunch.split(d.all("pane").map(Row.init))
        bar = d.all("bar").first.map(Row.init)
    }
}

struct LogLine: Identifiable {
    let id: Int
    let time, level, text: String

    func like(_ x: LogLine) -> Bool { time == x.time && text == x.text }

    static func read(_ all: [Dict], after old: [LogLine]) -> [LogLine] {
        let new = all.map { LogLine(id: 0, time: $0.s("time"), level: $0.s("level"), text: $0.s("text")) }
        let head = new.prefix(3)
        let at = old.indices.first { i in
            i + head.count <= old.count && zip(old[i...], head).allSatisfy { $0.like($1) }
        }
        let first = at.map { old[$0].id } ?? (old.last?.id ?? 0) + 1
        return new.enumerated().map { LogLine(id: first + $0, time: $1.time, level: $1.level, text: $1.text) }
    }
}

struct LogView {
    var lines: [LogLine] = []
    var none = ""
    var level = ""
    var warnings = 0
    var errors = 0
    var paused = false

    init() {}

    init(_ d: Dict, after old: [LogLine]) {
        lines = LogLine.read(d.all("lines"), after: old)
        none = d.s("none")
        level = d.s("level")
        warnings = d.i("warnings")
        errors = d.i("errors")
        paused = d.b("paused")
    }
}

struct Prefs {
    var sections: [Opt] = []
    var page = ""
    var title = ""
    var up = ""
    var groups: [Bunch] = []

    init() {}

    init(_ d: Dict) {
        sections = d.all("sections").map(Opt.init)
        page = d.s("page")
        title = d.s("title")
        up = d.s("up")
        groups = Bunch.split(d.all("rows").map(Row.init))
    }
}

struct Sheet {
    let key: Int
    let title, sub, icon: String
    let width: Int
    let tall, busy: Bool
    let rows: [Row]
    let buttons: [Opt]

    init?(_ d: Dict) {
        if d.isEmpty { return nil }
        key = d.i("key")
        title = d.s("title")
        sub = d.s("sub")
        icon = d.s("icon")
        width = d.i("width")
        tall = d.b("tall")
        busy = d.b("busy")
        rows = d.all("rows").map(Row.init)
        buttons = d.all("buttons").map(Opt.init)
    }

    var plain: Bool { !busy && icon.isEmpty && !rows.isEmpty && rows.allSatisfy { $0.kind == "text" } && buttons.count > 1 }
}

@Observable
final class Model {
    static let shared = Model()

    var shell = Shell()
    var home = Home()
    var held = false
    var split = false
    var down = 0
    var up = 0
    var servers = Servers()
    var blocks: [Block] = []
    var ping = (on: false, left: 0, total: 0)
    var seek = false
    var routes = Routes()
    var log = LogView()
    var prefs = Prefs()
    var sheet: Sheet?
    var sheetInPrefs = false
    @ObservationIgnored private var spots: [String: Spot] = [:]

    private func arrange(_ strips: [Dict]) {
        var next: [String: Spot] = [:]
        blocks = Block.split(strips) { d in
            let cell = Cell(d)
            let spot = next[cell.id] ?? spots[cell.id] ?? Spot(cell)
            if spot.cell != cell { spot.cell = cell }
            next[cell.id] = spot
            return spot
        }
        spots = next
    }

    func apply(_ d: Dict) {
        for (k, v) in d {
            if k == "open" {
                DispatchQueue.main.async { Desk.shared.showPrefs() }
                continue
            }
            guard let v = v as? Dict else { continue }
            switch k {
            case "shell":
                let next = Shell(v)
                if next.theme != shell.theme { Desk.shared.dress(next.theme) }
                shell = next
            case "home":
                let next = Home(v)
                held = next.status == 1 && (held || home.status == 2)
                home = next
            case "stats": (down, up) = (v.i("down"), v.i("up"))
            case "servers": servers = Servers(v)
            case "strips": arrange(v.all("all"))
            case "cells": v.all("all").map { Cell($0) }.forEach { spots[$0.id]?.cell = $0 }
            case "ping": ping = (v.b("on"), v.i("left"), v.i("total"))
            case "routes": routes = Routes(v)
            case "log": log = LogView(v, after: log.lines)
            case "settings": prefs = Prefs(v)
            case "dialog":
                let next = Sheet(v)
                if let next, next.key != sheet?.key, sheet == nil { sheetInPrefs = Desk.shared.prefsInFront }
                sheet = next
            default: break
            }
        }
    }
}

func t(_ ru: String, _ en: String) -> String { Model.shared.shell.ru ? ru : en }

func shade(_ tone: Int) -> Color {
    switch tone {
    case 1: .green
    case 2: .orange
    case 3: .red
    case 4: .accentColor
    default: .secondary
    }
}
