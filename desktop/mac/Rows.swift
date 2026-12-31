import AppKit
import SwiftUI

struct Entry: View {
    let id: String
    let row: Row
    var enter: () -> Void = {}
    @State private var text = ""
    @State private var sent: [String] = []
    @State private var ready = false
    @FocusState private var active: Bool

    var body: some View {
        field
            .labelsHidden()
            .onAppear {
                (text, ready) = (row.value, true)
                if row.on { active = true }
            }
            .onChange(of: text) { _, now in
                if ready, now != row.value || !sent.isEmpty {
                    sent.append(now)
                    act(id, now)
                }
            }
            .onChange(of: row.value) { _, now in
                if let i = sent.firstIndex(of: now) {
                    sent.removeFirst(i + 1)
                } else {
                    sent = []
                    text = now
                }
            }
            .onSubmit(enter)
            .focused($active)
    }

    @ViewBuilder private var field: some View {
        if row.kind == "area" {
            TextEditor(text: $text)
                .font(row.tone == 5 ? .body : .system(size: 12, design: .monospaced))
                .scrollContentBackground(.hidden)
                .padding(6)
                .frame(height: row.at > 0 ? CGFloat(row.at) : 150)
                .background(.background.secondary, in: .rect(cornerRadius: 8))
                .overlay(alignment: .topLeading) {
                    if text.isEmpty { Text(row.sub).foregroundStyle(.tertiary).padding(.horizontal, 11).padding(.top, 6).allowsHitTesting(false) }
                }
        } else if row.kind == "secret" {
            SecureField("", text: $text, prompt: Text(row.sub))
        } else {
            TextField("", text: $text, prompt: Text(row.sub))
        }
    }
}

struct Words: View {
    let row: Row

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(row.title).foregroundStyle(row.bad ? .red : .primary)
            if !row.sub.isEmpty { Text(row.sub).font(.callout).foregroundStyle(.secondary) }
            if !row.note.isEmpty { Text(row.note).font(.callout).foregroundStyle(shade(row.tone)) }
        }
        .fixedSize(horizontal: false, vertical: true)
    }
}

struct Lead: View {
    let row: Row

    var body: some View {
        HStack(spacing: 10) {
            if !row.flag.isEmpty { Flag(row.flag) }
            if !row.icon.isEmpty {
                Glyph(name: row.icon).foregroundStyle(row.bad ? .red : row.tone > 0 && row.tone < 4 ? shade(row.tone) : .secondary).frame(width: 20)
            }
            Words(row: row)
        }
    }
}

struct Tag: View {
    let o: Opt

    var body: some View {
        Text(o.text).font(.caption).lineLimit(1)
            .foregroundStyle(o.bad ? Color.red : o.on ? .accentColor : .secondary)
            .padding(.horizontal, 7).padding(.vertical, 2)
            .background((o.bad ? Color.red : o.on ? .accentColor : .secondary).opacity(0.14), in: .capsule)
    }
}

struct Tail: View {
    let id: String
    let opts: [Opt]

    var body: some View {
        ForEach(Array(opts.enumerated()), id: \.offset) { _, o in
            switch o.kind {
            case "tag", "dest": Tag(o: o)
            case "switch":
                Toggle("", isOn: Binding(get: { o.on }, set: { _ in act(id, o.id) })).labelsHidden().toggleStyle(.switch).controlSize(.small)
            case "busy": ProgressView().controlSize(.small)
            case "hold": Color.clear.frame(width: 16, height: 16)
            case "plus", "num":
                if o.text.isEmpty {
                    Image(systemName: o.on || o.kind == "num" ? "checkmark.circle.fill" : "plus.circle")
                        .foregroundStyle(o.on || o.kind == "num" ? Color.accentColor : .secondary)
                } else {
                    Text(o.text).font(.caption.bold()).foregroundStyle(.white).frame(width: 18, height: 18).background(Color.accentColor, in: .circle)
                }
            case "pic": Glyph(name: o.icon, size: 14).foregroundStyle(.secondary)
            default:
                Button(role: o.bad ? .destructive : nil) { act(id, o.id) } label: { Glyph(name: o.icon) }
                    .buttonStyle(.borderless).help(o.text).disabled(o.off)
            }
        }
    }
}

struct RowView: View {
    let row: Row
    var scope = ""
    private var id: String { scope + row.id }

    private func send(_ v: String = "") { act(id, v) }

    var body: some View {
        content.disabled(row.off).padding(.leading, row.nest ? 20 : 0)
    }

    private func tap(_ value: String = "", @ViewBuilder _ label: () -> some View) -> some View {
        Button { send(value) } label: { label().contentShape(.rect) }.buttonStyle(.plain)
    }

    private var verb: String? {
        guard scope.isEmpty, row.id.hasPrefix("s:") else { return nil }
        return switch row.id {
        case "s:refreshSubs": t("Обновить", "Update")
        case "s:check": t("Проверить", "Check")
        case "s:export": t("Сохранить…", "Save…")
        case "s:import": t("Выбрать…", "Choose…")
        case "s:reset": t("Сбросить…", "Reset…")
        case "s:grant": t("Разрешить…", "Allow…")
        case "s:revoke": t("Забрать…", "Remove…")
        case "s:autoBack": t("Вернуться", "Return")
        case "s:version": t("Скопировать", "Copy")
        default: t("Изменить…", "Change…")
        }
    }

    private var link: Bool { ["s:site", "s:channel", "s:source", "s:privacy"].contains(row.id) }

    private var choice: Binding<String> {
        Binding(get: { row.opts.first { $0.on }?.id ?? "" }, set: { send($0) })
    }

    @ViewBuilder private var content: some View {
        switch row.kind {
        case "text":
            Text(row.title).font(.callout)
                .foregroundStyle(row.bad ? .red : row.tone > 0 && row.tone < 4 ? shade(row.tone) : .secondary)
                .frame(maxWidth: .infinity, alignment: row.on ? .center : .leading)
                .multilineTextAlignment(row.on ? .center : .leading)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)
        case "nav" where link:
            LabeledContent(row.title) { Button(row.sub) { send() }.buttonStyle(.link) }
        case "nav" where verb != nil:
            LabeledContent {
                HStack(spacing: 10) {
                    if !row.value.isEmpty { Text(row.value).lineLimit(1) }
                    Button(verb ?? "") { send() }
                }
            } label: { Lead(row: row) }
        case "nav":
            tap {
                HStack(spacing: 8) {
                    Lead(row: row)
                    Spacer(minLength: 12)
                    if !row.value.isEmpty { Text(row.value).foregroundStyle(.secondary).lineLimit(1) }
                    Tail(id: id, opts: row.opts)
                    if row.opts.isEmpty { Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(.tertiary) }
                }
            }
        case "entry", "check", "radio":
            HStack(spacing: 8) {
                if row.kind == "check" {
                    Toggle(isOn: Binding(get: { row.on }, set: { send($0 ? "1" : "0") })) { Lead(row: row) }.toggleStyle(.checkbox)
                    Spacer(minLength: 12)
                } else if row.kind == "entry" && !row.on {
                    Lead(row: row)
                    Spacer(minLength: 12)
                } else {
                    tap {
                        HStack(spacing: 8) {
                            if row.kind != "entry" { mark }
                            Lead(row: row)
                            Spacer(minLength: 12)
                        }
                    }
                }
                if !row.value.isEmpty {
                    Text(row.value).monospacedDigit().foregroundStyle(row.kind == "entry" ? shade(row.tone) : .secondary).lineLimit(1)
                }
                Tail(id: id, opts: row.opts)
            }
        case "switch":
            Toggle(isOn: Binding(get: { row.on }, set: { send($0 ? "1" : "0") })) { Lead(row: row).frame(maxWidth: .infinity, alignment: .leading) }.toggleStyle(.switch)
        case "seg" where row.title.isEmpty:
            VStack(alignment: .leading, spacing: 8) {
                Picker("", selection: choice) { ForEach(row.opts, id: \.id) { Text($0.text).tag($0.id) } }.pickerStyle(.segmented).labelsHidden()
                hint
            }
        case "pick", "seg":
            Picker(selection: choice) {
                ForEach(row.opts, id: \.id) { o in
                    HStack {
                        if !o.icon.isEmpty, o.icon.count < 40 { Image(systemName: o.icon) }
                        Text(o.text)
                    }
                    .tag(o.id)
                }
                if !row.opts.contains(where: \.on) { Text(row.value).tag("") }
            } label: { Lead(row: row) }
        case "steps":
            VStack(alignment: .leading, spacing: 6) {
                Slide(row: row, send: send)
                hint
            }
        case "chips" where row.id == "from":
            HStack(spacing: 8) { ForEach(row.opts, id: \.id) { o in Push(o: o) { send(o.id) } } }
        case "chips":
            Wrap {
                ForEach(Array(row.opts.enumerated()), id: \.offset) { _, o in
                    HStack(spacing: 5) {
                        if !o.icon.isEmpty { Glyph(name: o.icon, size: 13) }
                        Text(o.text).lineLimit(1)
                        if o.kind == "x" {
                            Button { send("x:" + o.id) } label: { Image(systemName: "xmark").font(.caption2.bold()) }
                                .buttonStyle(.plain).foregroundStyle(.secondary)
                                .accessibilityLabel(t("Убрать", "Remove"))
                        }
                    }
                    .padding(.horizontal, 10).padding(.vertical, 5)
                    .background(o.on ? AnyShapeStyle(Color.accentColor.opacity(0.2)) : AnyShapeStyle(.fill.tertiary), in: .capsule)
                    .foregroundStyle(o.on || o.kind == "add" ? Color.accentColor : .primary)
                    .contentShape(.capsule)
                    .onTapGesture { if !o.off { send(o.id) } }
                    .opacity(o.off ? 0.5 : 1)
                    .accessibilityAddTraits(.isButton)
                }
            }
        case "swatches":
            Wrap(gap: 8) {
                ForEach(row.opts, id: \.id) { o in
                    Button { send(o.id) } label: {
                        ZStack {
                            if o.icon.isEmpty {
                                Circle().fill(Color(hex: o.color))
                                if o.on { Circle().fill(.white).frame(width: 8, height: 8) }
                            } else {
                                RoundedRectangle(cornerRadius: 7).fill(o.on ? AnyShapeStyle(Color.accentColor) : AnyShapeStyle(.fill.tertiary))
                                Glyph(name: o.icon).foregroundStyle(o.on ? Color.white : .secondary)
                            }
                        }
                        .frame(width: 28, height: 28)
                    }
                    .buttonStyle(.plain).help(o.text)
                }
            }
        case "btns":
            Wrap(gap: 8) { ForEach(row.opts, id: \.id) { o in Push(o: o) { send(o.id) } } }
                .frame(maxWidth: .infinity, alignment: row.on ? .center : .leading)
        case "field", "area", "secret":
            VStack(alignment: .leading, spacing: 6) {
                if !row.title.isEmpty { Text(row.title) }
                HStack(spacing: 6) {
                    if !row.icon.isEmpty { Glyph(name: row.icon).foregroundStyle(.secondary) }
                    Entry(id: id, row: row) { act(scope + "enter") }.textFieldStyle(.roundedBorder)
                }
                if !row.note.isEmpty { Text(row.note).font(.callout).foregroundStyle(row.bad ? .red : .secondary).fixedSize(horizontal: false, vertical: true) }
            }
        case "name":
            HStack(spacing: 8) {
                ForEach(row.opts, id: \.id) { o in
                    Button { act(o.id) } label: { Glyph(name: o.icon).frame(width: 20, height: 20) }.help(o.text)
                }
                Entry(id: id, row: row).textFieldStyle(.roundedBorder)
            }
        case "image":
            Code(text: row.flag).frame(maxWidth: .infinity)
        case "bar":
            ProgressView(value: Double(min(max(row.at, 0), 1000)), total: 1000)
        case "wait":
            HStack(spacing: 10) {
                ProgressView().controlSize(.small)
                if !row.title.isEmpty { Text(row.title).foregroundStyle(.secondary) }
            }
            .frame(maxWidth: .infinity).padding(.vertical, 8)
        case "gauge":
            VStack(spacing: 6) {
                Text(row.value).font(.system(size: 44, weight: .semibold, design: .rounded)).monospacedDigit()
                Text(row.title).foregroundStyle(.secondary)
                ProgressView(value: Double(min(max(row.at, 0), 1000)), total: 1000).frame(width: 220).opacity(row.on ? 1 : 0)
            }
            .frame(maxWidth: .infinity).padding(.vertical, 8)
        case "facts":
            ForEach(Array(row.opts.enumerated()), id: \.offset) { _, o in
                LabeledContent(o.text) { Text(o.sub).textSelection(.enabled) }
            }
        case "stats":
            HStack {
                ForEach(Array(row.opts.enumerated()), id: \.offset) { _, o in
                    VStack(spacing: 2) {
                        Text(o.sub).font(.title3.weight(.semibold)).monospacedDigit()
                        Text(o.text).font(.callout).foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity)
                }
            }
        case "code":
            Text(row.value).font(.system(size: 11, design: .monospaced)).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
        case "empty":
            ContentUnavailableView(row.title, systemImage: row.icon, description: Text(row.sub))
        case "rest", "flow":
            Menu { MenuItems(id: id) } label: {
                HStack(spacing: 10) {
                    Lead(row: row)
                    Spacer(minLength: 12)
                    if !row.value.isEmpty { Text(row.value).foregroundStyle(.secondary) }
                    ForEach(Array(row.opts.enumerated()), id: \.offset) { _, o in Tag(o: o) }
                    Image(systemName: "chevron.up.chevron.down").font(.caption).foregroundStyle(.tertiary)
                }
                .contentShape(.rect)
            }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
        case "dest":
            tap {
                HStack(spacing: 10) {
                    Glyph(name: row.icon).foregroundStyle(row.bad ? .red : row.on ? .accentColor : .secondary).frame(width: 20)
                    Text(row.title)
                    Spacer()
                    Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(.tertiary)
                }
            }
        case "tiles":
            HStack(spacing: 10) {
                ForEach(row.opts, id: \.id) { o in
                    Button { send(o.id) } label: {
                        VStack(spacing: 8) {
                            Glyph(name: o.icon, size: 22).font(.title2).foregroundStyle(o.bad ? .red : o.kind == "lit" ? .accentColor : .secondary)
                            Text(o.text).lineLimit(2).multilineTextAlignment(.center)
                        }
                        .frame(maxWidth: .infinity, minHeight: 72)
                        .background(o.on ? AnyShapeStyle(Color.accentColor.opacity(0.18)) : AnyShapeStyle(.fill.quaternary), in: .rect(cornerRadius: 10))
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                }
            }
        case "server":
            HStack(spacing: 10) {
                if row.of > 1 { Text("\(row.at + 1)").foregroundStyle(.secondary).monospacedDigit() }
                Lead(row: row)
                Spacer(minLength: 12)
                if !row.value.isEmpty { Text(row.value).foregroundStyle(shade(row.tone)).monospacedDigit() }
                Tail(id: id, opts: row.opts)
            }
        case "route":
            tap { RouteRow(row: row) }
        default:
            EmptyView()
        }
    }

    private var mark: some View {
        Image(systemName: row.on ? "largecircle.fill.circle" : "circle")
            .foregroundStyle(row.on ? Color.accentColor : .secondary)
    }

    @ViewBuilder private var hint: some View {
        if !row.sub.isEmpty { Text(row.sub).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }
    }
}

struct RouteRow: View {
    let row: Row

    var body: some View {
        HStack(spacing: 10) {
            Glyph(name: row.icon).foregroundStyle(.tint).frame(width: 22)
            VStack(alignment: .leading, spacing: 2) {
                Text(row.title).lineLimit(1)
                HStack(spacing: 4) {
                    if !row.flag.isEmpty { Flag(row.flag, 16) }
                    Text(row.sub).font(.callout).foregroundStyle(row.tone > 0 ? .red : .secondary).lineLimit(1)
                }
            }
            Spacer(minLength: 12)
            Tail(id: row.id, opts: row.opts)
            if !row.value.isEmpty { Text(row.value).font(.callout).foregroundStyle(.secondary) }
        }
        .opacity(row.off ? 0.55 : 1)
    }
}

struct Slide: View {
    let row: Row
    let send: (String) -> Void
    @State private var at = 0.0
    @State private var held = false

    var body: some View {
        LabeledContent {
            HStack {
                Slider(value: $at, in: 0 ... Double(max(row.opts.count - 1, 1)), step: 1) { on in
                    held = on
                    if !on { push() }
                }
                Text(row.opts.indices.contains(Int(at)) ? row.opts[Int(at)].text : "")
                    .foregroundStyle(.secondary).monospacedDigit().frame(minWidth: 64, alignment: .trailing)
            }
        } label: { Text(row.title) }
            .onAppear { at = Double(max(row.at, 0)) }
            .onChange(of: row.at) { _, now in if !held { at = Double(max(now, 0)) } }
            .onChange(of: at) { if row.on || !held { push() } }
    }

    private func push() {
        if Int(at) != row.at, row.opts.indices.contains(Int(at)) { send(row.opts[Int(at)].id) }
    }
}

struct Push: View {
    let o: Opt
    let run: () -> Void

    var body: some View {
        Button(role: o.bad || o.kind == "bad" ? .destructive : nil, action: run) {
            if o.icon.isEmpty || o.icon.count > 40 { Text(o.text) } else { Label(o.text, systemImage: o.icon) }
        }
        .main(o.kind == "main")
        .disabled(o.off)
    }
}

struct Above: View {
    let g: Bunch
    let scope: String

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if !g.top.isEmpty { VStack(alignment: .leading, spacing: 12) { all(g.top, scope) }.font(.body).fontWeight(.regular).padding(.bottom, 8) }
            if !g.title.isEmpty { Text(g.title) }
            if !g.about.isEmpty { Text(g.about).font(.callout).fontWeight(.regular).foregroundStyle(.secondary) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct Below: View {
    let g: Bunch
    let scope: String

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if !g.foot.isEmpty { Text(g.foot).font(.callout).foregroundStyle(.secondary) }
            all(g.tail, scope)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

@MainActor private func all(_ rows: [(id: String, row: Row)], _ scope: String) -> some View {
    ForEach(rows, id: \.id) { RowView(row: $0.row, scope: scope) }
}

struct Rows: View {
    let groups: [Bunch]
    var scope = ""

    var body: some View {
        ForEach(groups) { g in
            Section {
                all(g.rows, scope)
            } header: {
                if g.above { Above(g: g, scope: scope) }
            } footer: {
                if g.below { Below(g: g, scope: scope) }
            }
        }
    }
}

struct Long: View {
    let groups: [Bunch]
    let scope: String

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(groups) { g in
                    if g.above { Above(g: g, scope: scope).font(.headline).padding(.horizontal, 10).padding(.top, g.id == groups.first?.id ? 0 : 20).padding(.bottom, 8) }
                    ForEach(g.rows, id: \.id) { one in
                        let (first, last) = (one.id == g.rows.first?.id, one.id == g.rows.last?.id)
                        RowView(row: one.row, scope: scope)
                            .frame(maxWidth: .infinity, minHeight: 20, alignment: .leading)
                            .padding(.horizontal, 10).padding(.vertical, 9)
                            .overlay(alignment: .bottom) { if !last { Divider().padding(.horizontal, 10) } }
                            .background(.quinary, in: UnevenRoundedRectangle(
                                topLeadingRadius: first ? 12 : 0, bottomLeadingRadius: last ? 12 : 0, bottomTrailingRadius: last ? 12 : 0, topTrailingRadius: first ? 12 : 0))
                    }
                    if g.below { Below(g: g, scope: scope).padding(.horizontal, 10).padding(.top, 8) }
                }
            }
            .padding(20)
        }
        .frame(idealHeight: 520)
    }
}

struct Page: View {
    let groups: [Bunch]
    var scope = ""

    @State private var long = false

    private var rows: [(id: String, row: Row)] { groups.flatMap(\.rows) }
    private var many: Bool { groups.reduce(0) { $0 + $1.rows.count } > 40 }

    var body: some View {
        content.onChange(of: many, initial: true) { if $1 { long = true } }
    }

    @ViewBuilder private var content: some View {
        if long || many {
            Long(groups: groups, scope: scope)
        } else if !groups.allSatisfy(\.bare) {
            Form { Rows(groups: groups, scope: scope) }.formStyle(.grouped)
        } else if let none = rows.first(where: { $0.row.kind == "empty" })?.row {
            ContentUnavailableView {
                Label(none.title, systemImage: none.icon)
            } description: {
                Text(([none.sub] + rows.filter { $0.row.kind == "text" }.map(\.row.title)).filter { !$0.isEmpty }.joined(separator: "\n\n"))
            } actions: {
                ForEach(rows.filter { $0.row.kind == "btns" }, id: \.id) { RowView(row: $0.row, scope: scope) }
            }
            .frame(maxWidth: 420, maxHeight: .infinity).frame(maxWidth: .infinity)
        } else {
            VStack(alignment: .leading, spacing: 14) {
                ForEach(groups) { g in
                    ForEach(g.rows, id: \.id) { RowView(row: $0.row, scope: scope) }
                }
            }
            .padding(20).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        }
    }
}

extension Color {
    init(hex: Int) {
        self.init(red: Double(hex >> 16 & 255) / 255, green: Double(hex >> 8 & 255) / 255, blue: Double(hex & 255) / 255)
    }
}
