import SwiftUI

struct PrefsView: View {
    @State private var model = Model.shared

    private var p: Prefs { model.prefs }

    var body: some View {
        NavigationSplitView {
            List(selection: Binding<String?>(get: { p.sections.first { $0.on }?.id }, set: { if let to = $0 { act("section:" + to) } })) {
                ForEach(p.sections, id: \.id) { s in
                    Label { Text(s.text) } icon: { Glyph(name: s.icon) }.tag(s.id)
                }
            }
            .toolbar(removing: .sidebarToggle)
            .navigationSplitViewColumnWidth(min: 190, ideal: 205, max: 260)
        } detail: {
            Page(groups: p.groups)
                .id(p.page)
                .navigationTitle(p.title)
                .toolbar {
                    ToolbarItem(placement: .navigation) {
                        Button { act("section:" + p.up) } label: { Label(t("Назад", "Back"), systemImage: "chevron.left") }
                            .disabled(p.up.isEmpty)
                    }
                }
        }
        .modifier(Dialogs(prefs: true))
        .environment(model)
    }
}

struct Dialogs: ViewModifier {
    let prefs: Bool
    private let model = Model.shared

    private var mine: Sheet? { model.sheetInPrefs == prefs ? model.sheet : nil }

    func body(content: Content) -> some View {
        content
            .alert(
                mine?.title ?? "",
                isPresented: Binding(get: { mine?.plain ?? false }, set: { _ in }),
                presenting: mine.flatMap { $0.plain ? $0 : nil }
            ) { d in
                ForEach(d.buttons.filter { $0.kind == "main" } + d.buttons.filter { $0.kind != "main" }, id: \.id) { o in
                    Button(o.text, role: o.id == "close" || o.id == "cancel" ? .cancel : o.bad || o.kind == "bad" ? .destructive : nil) { act("dlg:" + o.id) }
                }
            } message: { d in
                Text(d.rows.map(\.title).joined(separator: "\n\n"))
            }
            .sheet(isPresented: Binding(get: { mine.map { !$0.plain } ?? false }, set: { if !$0, model.sheet != nil { act("dlg:close") } })) {
                if let d = model.sheet { SheetView(d: d) }
            }
    }
}

struct SheetView: View {
    let d: Sheet

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                if !d.icon.isEmpty { Glyph(name: d.icon, size: 26).font(.title2).foregroundStyle(.tint) }
                VStack(alignment: .leading, spacing: 2) {
                    Text(d.title).font(.title3.weight(.semibold))
                    if !d.sub.isEmpty { Text(d.sub).foregroundStyle(.secondary) }
                }
                Spacer()
                if d.busy { ProgressView().controlSize(.small) }
            }
            .padding(.horizontal, 20).padding(.top, 18).padding(.bottom, 4)
            Page(groups: Bunch.split(d.rows), scope: "dlg:")
                .id(d.key)
                .scrollContentBackground(.hidden)
                .scrollBounceBehavior(.basedOnSize)
                .frame(minHeight: d.tall ? 360 : nil, maxHeight: 520)
                .fixedSize(horizontal: false, vertical: !d.tall)
            if !d.buttons.isEmpty {
                HStack {
                    ForEach(d.buttons.filter(\.aside), id: \.id) { o in Push(o: o) { act("dlg:" + o.id) } }
                    Spacer()
                    ForEach(d.buttons.filter { !$0.aside }, id: \.id) { o in
                        if o.kind == "main" {
                            Push(o: o) { act("dlg:" + o.id) }.keyboardShortcut(.defaultAction)
                        } else {
                            Push(o: o) { act("dlg:" + o.id) }
                        }
                    }
                }
                .padding(.horizontal, 20).padding(.bottom, 18).padding(.top, 4)
            }
        }
        .frame(width: CGFloat(max(d.width, 360)))
        .background { Button("") { act("dlg:close") }.keyboardShortcut(.cancelAction).opacity(0) }
    }
}
