import CoreImage.CIFilterBuiltins
import Metal
import SwiftUI

let gpu = !MTLCopyAllDevices().isEmpty

struct Mark: Shape {
    static let points: [CGFloat] = [
        321.7, 539.8, 333.2, 539, 344.7, 538.2, 391, 535, 433, 565.1, 444.9, 610, 456.8, 654.8, 435.1, 701.8, 393.3, 721.8,
        384.3, 726.1, 375.4, 730.4, 366.5, 734.7, 337.4, 748.6, 321.8, 780.8, 329, 812.3, 336.1, 843.7, 364.1, 866, 396.3, 866,
        467.7, 866, 539, 866, 610.4, 866, 657.2, 866, 699.5, 838.2, 718.1, 795.3, 736.7, 752.3, 728, 702.4, 696, 668.3,
        691.4, 663.4, 686.8, 658.5, 682.2, 653.5, 657.2, 626.9, 653.6, 586.6, 673.5, 555.9, 678, 549.1, 682.4, 542.2, 686.9, 535.4,
        736.3, 459.2, 731.4, 360, 674.7, 289.1, 618, 218.2, 522.2, 191.6, 437.1, 223.1, 352, 254.7, 296.6, 337.2, 299.8, 428,
    ]

    func path(in r: CGRect) -> Path {
        let k = min(r.width, r.height) / 750
        func at(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: r.minX + (x - 141) * k, y: r.minY + (y - 153) * k) }
        var p = Path()
        p.move(to: at(310.3, 540.6))
        for i in stride(from: 0, to: Mark.points.count, by: 6) {
            let c = Mark.points[i ..< i + 6].map { $0 }
            p.addCurve(to: at(c[4], c[5]), control1: at(c[0], c[1]), control2: at(c[2], c[3]))
        }
        return p.strokedPath(StrokeStyle(lineWidth: 68 * k, lineCap: .round, lineJoin: .round))
    }
}

struct Glyph: View {
    let name: String
    var size: CGFloat = 16

    var body: some View {
        if name.hasPrefix("app:") {
            if let icon = Programs.icon(String(name.dropFirst(4))) {
                Image(nsImage: icon).resizable().frame(width: size + 4, height: size + 4)
            } else {
                Image(systemName: "app")
            }
        } else if name.count > 40 {
            Logo(name).frame(width: size, height: size)
        } else if !name.isEmpty {
            Image(systemName: name)
        }
    }
}

enum Programs {
    private static var known: [String: NSImage] = [:]

    static func icon(_ path: String) -> NSImage? {
        guard !path.isEmpty else { return nil }
        if let old = known[path] { return old }
        let icon = NSWorkspace.shared.icon(forFile: path)
        known[path] = icon
        return icon
    }
}

struct Logo: Shape {
    let source: String

    init(_ source: String) { self.source = source }

    private func numbers(_ s: Substring, arc: Bool) -> [CGFloat] {
        var out: [CGFloat] = []
        var word = ""
        func close() {
            if let v = Double(word) { out.append(CGFloat(v)) }
            word = ""
        }
        for c in s {
            let flag = arc && (out.count % 7 == 3 || out.count % 7 == 4) && word.isEmpty
            if flag, c == "0" || c == "1" {
                out.append(c == "1" ? 1 : 0)
            } else if c.isNumber {
                word.append(c)
            } else if c == "e" || c == "E" {
                word.append(c)
            } else if c == "." {
                if word.contains("."), !word.contains("e") { close() }
                word.append(c)
            } else if c == "-" {
                if !word.isEmpty, word.last != "e" { close() }
                word.append(c)
            } else {
                close()
            }
        }
        close()
        return out
    }

    func path(in r: CGRect) -> Path {
        var p = Path()
        var at = CGPoint.zero
        var from = CGPoint.zero
        var hand: (CGPoint, Character)?
        let marks = source.indices.filter { source[$0].isLetter && source[$0] != "e" && source[$0] != "E" }
        for (n, i) in marks.enumerated() {
            let c = source[i]
            let end = n + 1 < marks.count ? marks[n + 1] : source.endIndex
            let low = Character(c.lowercased())
            let near = c.isLowercase
            let v = numbers(source[source.index(after: i) ..< end], arc: low == "a")
            func to(_ x: CGFloat, _ y: CGFloat) -> CGPoint { near ? CGPoint(x: at.x + x, y: at.y + y) : CGPoint(x: x, y: y) }
            func mirror(_ kind: String) -> CGPoint {
                guard let h = hand, kind.contains(h.1) else { return at }
                return CGPoint(x: 2 * at.x - h.0.x, y: 2 * at.y - h.0.y)
            }
            let step = ["m": 2, "l": 2, "h": 1, "v": 1, "c": 6, "s": 4, "q": 4, "t": 2, "a": 7][low] ?? 0
            if low == "z" {
                p.closeSubpath()
                (at, hand) = (from, nil)
                continue
            }
            if step == 0 { continue }
            for k in stride(from: 0, to: v.count - step + 1, by: step) {
                let a = Array(v[k ..< k + step])
                switch low {
                case "m":
                    let next = to(a[0], a[1])
                    if k == 0 {
                        p.move(to: next)
                        from = next
                    } else {
                        p.addLine(to: next)
                    }
                    (at, hand) = (next, nil)
                case "l":
                    let next = to(a[0], a[1])
                    p.addLine(to: next)
                    (at, hand) = (next, nil)
                case "h":
                    at.x = near ? at.x + a[0] : a[0]
                    p.addLine(to: at)
                    hand = nil
                case "v":
                    at.y = near ? at.y + a[0] : a[0]
                    p.addLine(to: at)
                    hand = nil
                case "c", "s":
                    let one = low == "c" ? to(a[0], a[1]) : mirror("cs")
                    let o = low == "c" ? 2 : 0
                    let two = to(a[o], a[o + 1])
                    let next = to(a[o + 2], a[o + 3])
                    p.addCurve(to: next, control1: one, control2: two)
                    (at, hand) = (next, (two, low))
                case "q", "t":
                    let one = low == "q" ? to(a[0], a[1]) : mirror("qt")
                    let next = low == "q" ? to(a[2], a[3]) : to(a[0], a[1])
                    p.addQuadCurve(to: next, control: one)
                    (at, hand) = (next, (one, low))
                default:
                    let next = to(a[5], a[6])
                    arc(&p, at, next, a[0], a[1], a[2] * .pi / 180, a[3] != 0, a[4] != 0)
                    (at, hand) = (next, nil)
                }
            }
        }
        let k = min(r.width, r.height) / 24
        return p.applying(CGAffineTransform(scaleX: k, y: k).concatenating(CGAffineTransform(translationX: r.minX, y: r.minY)))
    }

    private func arc(_ p: inout Path, _ a: CGPoint, _ b: CGPoint, _ rx: CGFloat, _ ry: CGFloat, _ turn: CGFloat, _ large: Bool, _ sweep: Bool) {
        if a == b { return }
        if rx == 0 || ry == 0 { return p.addLine(to: b) }
        let (s, c) = (sin(turn), cos(turn))
        let (dx, dy) = ((a.x - b.x) / 2, (a.y - b.y) / 2)
        let (x, y) = (c * dx + s * dy, -s * dx + c * dy)
        var (w, h) = (abs(rx), abs(ry))
        let over = x * x / (w * w) + y * y / (h * h)
        if over > 1 { (w, h) = (w * sqrt(over), h * sqrt(over)) }
        let top = w * w * h * h - w * w * y * y - h * h * x * x
        let f = (large == sweep ? -1 : 1) * sqrt(max(0, top / (w * w * y * y + h * h * x * x)))
        let (cx, cy) = (f * w * y / h, -f * h * x / w)
        let mid = CGPoint(x: c * cx - s * cy + (a.x + b.x) / 2, y: s * cx + c * cy + (a.y + b.y) / 2)
        let begin = atan2((y - cy) / h, (x - cx) / w)
        var span = atan2((-y - cy) / h, (-x - cx) / w) - begin
        if sweep, span < 0 { span += 2 * .pi }
        if !sweep, span > 0 { span -= 2 * .pi }
        let n = max(1, Int(ceil(abs(span) / (.pi / 2))))
        let d = span / CGFloat(n)
        let q = 4 / 3 * tan(d / 4)
        func put(_ u: CGFloat, _ v: CGFloat) -> CGPoint {
            CGPoint(x: mid.x + c * w * u - s * h * v, y: mid.y + s * w * u + c * h * v)
        }
        for i in 0 ..< n {
            let (m, e) = (begin + d * CGFloat(i), begin + d * CGFloat(i + 1))
            p.addCurve(
                to: put(cos(e), sin(e)),
                control1: put(cos(m) - q * sin(m), sin(m) + q * cos(m)),
                control2: put(cos(e) + q * sin(e), sin(e) - q * cos(e))
            )
        }
    }
}

struct Wrap: Layout {
    var gap: CGFloat = 6

    private func place(_ width: CGFloat, _ all: Subviews) -> (CGSize, [CGPoint]) {
        var (x, y, tall, wide): (CGFloat, CGFloat, CGFloat, CGFloat) = (0, 0, 0, 0)
        var out: [CGPoint] = []
        for v in all {
            let s = v.sizeThatFits(.unspecified)
            if x > 0, x + s.width > width { (x, y, tall) = (0, y + tall + gap, 0) }
            out.append(CGPoint(x: x, y: y))
            x += s.width + gap
            tall = max(tall, s.height)
            wide = max(wide, x - gap)
        }
        return (CGSize(width: wide, height: y + tall), out)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache _: inout ()) -> CGSize {
        place(proposal.width ?? .infinity, subviews).0
    }

    func placeSubviews(in r: CGRect, proposal _: ProposedViewSize, subviews: Subviews, cache _: inout ()) {
        for (v, p) in zip(subviews, place(r.width, subviews).1) {
            v.place(at: CGPoint(x: r.minX + p.x, y: r.minY + p.y), proposal: .unspecified)
        }
    }
}

struct Code: View {
    let text: String

    var image: NSImage? {
        let f = CIFilter.qrCodeGenerator()
        f.message = Data(text.utf8)
        f.correctionLevel = "L"
        guard let out = f.outputImage, let made = CIContext().createCGImage(out, from: out.extent) else { return nil }
        return NSImage(cgImage: made, size: out.extent.size)
    }

    var body: some View {
        if let image {
            Image(nsImage: image).interpolation(.none).resizable().frame(width: 232, height: 232).padding(14)
                .background(.white, in: .rect(cornerRadius: 12))
        }
    }
}

struct MenuItems: View {
    let id: String
    var body: some View { Items(id: id, list: ask(id)) }
}

struct Items: View {
    let id: String
    let list: [Opt]

    var body: some View {
        ForEach(Array(list.enumerated()), id: \.offset) { _, o in
            if o.kind == "line" {
                Divider()
            } else if o.kind == "info" {
                if !o.text.isEmpty { Text(o.text) }
                if !o.sub.isEmpty { Text(o.sub) }
            } else if o.on {
                Toggle(isOn: Binding(get: { true }, set: { _ in act(id, o.id) })) { Text(o.text) }
            } else {
                Button(role: o.bad ? .destructive : nil) { act(id, o.id) } label: {
                    if o.icon.isEmpty || o.icon.count > 40 { Text(o.text) } else { Label(o.text, systemImage: o.icon) }
                }
                .disabled(o.off)
            }
        }
    }
}

struct Flag: View {
    private static var seen: [String: NSImage] = [:]
    private let emoji: String
    private let wide: CGFloat

    init(_ emoji: String, _ wide: CGFloat = 24) { (self.emoji, self.wide) = (emoji, wide) }

    private var picture: NSImage? {
        if let old = Self.seen[emoji] { return old }
        var size = 0
        guard let file = toFlag?(emoji, &size), let made = NSImage(data: Data(bytes: file, count: size)) else { return nil }
        Self.seen[emoji] = made
        return made
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: wide * 0.17, style: .continuous)
        if let picture {
            Image(nsImage: picture).resizable().interpolation(.high).frame(width: wide, height: wide * 0.75)
                .clipShape(shape).overlay(shape.strokeBorder(.primary.opacity(0.12), lineWidth: 0.5))
        } else if "🌍🌎🌏🌐".contains(emoji) {
            Image(systemName: "globe").font(.system(size: wide * 0.7)).foregroundStyle(.secondary).frame(width: wide)
        } else {
            Text(emoji).font(.system(size: wide * 0.85)).frame(width: wide)
        }
    }
}

extension View {
    @ViewBuilder func main(_ on: Bool = true) -> some View {
        if gpu, #available(macOS 26, *) {
            if on { buttonStyle(.glassProminent) } else { buttonStyle(.glass) }
        } else {
            if on { buttonStyle(.borderedProminent) } else { buttonStyle(.bordered) }
        }
    }

    @ViewBuilder func pane(_ shape: some Shape = Capsule()) -> some View {
        if gpu, #available(macOS 26, *) {
            glassEffect(.regular, in: shape)
        } else if gpu {
            background(.regularMaterial, in: shape)
        } else {
            background { shape.fill(Color(nsColor: .windowBackgroundColor)).overlay(shape.fill(.quaternary)) }
        }
    }
}

struct ModeSwitch: View {
    let proxy: Bool

    private var names: [String] { [t("Весь трафик", "All traffic"), t("Прокси", "Proxy")] }

    var body: some View {
        if #available(macOS 26, *) {
            GlassSwitch(names: names, at: proxy ? 1 : 0) { act("home:mode", $0 == 1) }
        } else {
            Picker("", selection: Binding(get: { proxy }, set: { act("home:mode", $0) })) {
                Text(names[0]).tag(false)
                Text(names[1]).tag(true)
            }
            .pickerStyle(.segmented).labelsHidden().controlSize(.large)
        }
    }
}

@available(macOS 26, *)
struct GlassSwitch: View {
    let names: [String]
    let at: Int
    let pick: (Int) -> Void

    @GestureState private var held = false
    @GestureState private var pull: CGFloat?
    @State private var want: Int?
    @Environment(\.accessibilityReduceMotion) private var calm

    private static let high: CGFloat = 36
    private static let rim: CGFloat = 3

    private var shown: Int { want ?? at }

    var body: some View {
        GeometryReader { box in
            let wide = (box.size.width - 2 * Self.rim) / CGFloat(names.count)
            let x = pull ?? CGFloat(shown) * wide
            ZStack(alignment: .leading) {
                Capsule().fill(.quaternary.opacity(0.7))
                Color.clear.pane()
                    .frame(width: wide, height: Self.high - 2 * Self.rim)
                    .scaleEffect(x: held ? 1.04 : 1, y: held ? 1.14 : 1)
                    .offset(x: Self.rim + x)
                HStack(spacing: 0) {
                    ForEach(names.indices, id: \.self) { i in
                        Text(names[i]).font(.system(size: 13, weight: .medium)).lineLimit(1).minimumScaleFactor(0.8)
                            .foregroundStyle(i == shown ? .primary : .secondary)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                    }
                }
                .padding(.horizontal, Self.rim)
                .allowsHitTesting(false)
            }
            .contentShape(Capsule())
            .gesture(
                DragGesture(minimumDistance: 0)
                    .updating($held) { _, on, _ in on = true }
                    .updating($pull) { g, to, _ in
                        guard to != nil || abs(g.translation.width) > 4 else { return }
                        to = min(max(CGFloat(at) * wide + g.translation.width, 0), CGFloat(names.count - 1) * wide)
                    }
                    .onEnded { g in
                        let far = abs(g.translation.width) > 4
                        let spot = far ? CGFloat(at) * wide + g.translation.width + wide / 2 : g.location.x - Self.rim
                        choose(min(max(Int(spot / wide), 0), names.count - 1))
                    }
            )
            .animation(calm ? nil : pull == nil ? .spring(duration: 0.4, bounce: 0.28) : .interactiveSpring(duration: 0.12), value: x)
            .animation(calm ? nil : .spring(duration: 0.28, bounce: 0.35), value: held)
            .animation(.smooth(duration: 0.2), value: shown)
        }
        .frame(height: Self.high)
        .focusable(interactions: .activate)
        .onMoveCommand { way in
            if way == .left { choose(max(shown - 1, 0)) }
            if way == .right { choose(min(shown + 1, names.count - 1)) }
        }
        .onChange(of: at) { want = nil }
        .task(id: want) {
            guard want != nil else { return }
            try? await Task.sleep(for: .seconds(0.6))
            if !Task.isCancelled { want = nil }
        }
        .accessibilityRepresentation {
            Picker("", selection: Binding(get: { at }, set: { pick($0) })) {
                ForEach(names.indices, id: \.self) { Text(names[$0]).tag($0) }
            }
            .pickerStyle(.segmented)
        }
    }

    private func choose(_ i: Int) {
        want = i == at ? nil : i
        if i != at { pick(i) }
    }
}

struct Side<Pane: View>: ViewModifier {
    let open: Binding<Bool>
    let pane: Pane

    func body(content: Content) -> some View {
        if gpu {
            content.inspector(isPresented: open) { pane.inspectorColumnWidth(min: 280, ideal: 330, max: 460) }
        } else {
            HStack(spacing: 0) {
                content
                if open.wrappedValue {
                    Divider()
                    pane.frame(width: 330)
                }
            }
        }
    }
}
