import AppKit
import SwiftUI

private func code(_ c: NSColor) -> UInt32 {
    let c = c.usingColorSpace(.sRGB) ?? NSColor(srgbRed: 0, green: 0, blue: 0, alpha: 1)
    return [c.redComponent, c.greenComponent, c.blueComponent].reduce(0) { $0 << 8 | UInt32(max(0, min(255, ($1 * 255).rounded()))) }
}

func inks(_ dark: Bool) -> [Color] {
    var out = [UInt32](repeating: 0, count: 6)
    toOrbs?(code(.controlAccentColor), dark, &out)
    return out.map { Color(.sRGB, red: Double($0 >> 16 & 255) / 255, green: Double($0 >> 8 & 255) / 255, blue: Double($0 & 255) / 255) }
}

struct Ground: NSViewRepresentable {
    let look: String
    let lit, held: Bool
    let full, inset: CGFloat
    let spot: CGPoint
    let core: CGFloat

    func makeNSView(context _: Context) -> Field { Field(self) }

    func updateNSView(_ view: Field, context _: Context) { view.take(self) }

    final class Field: NSView {
        private var now: Ground
        private var link: CADisplayLink?
        private var shown: CGFloat
        private var from: CGFloat = 0
        private var begun: CFTimeInterval = 0
        private var last: CFTimeInterval = 0
        private var wave: CGFloat = 0

        private var goal: CGFloat { now.lit ? 1 : 0 }

        init(_ first: Ground) {
            now = first
            shown = first.lit ? 1 : 0
            super.init(frame: .zero)
            wantsLayer = true
            layerContentsRedrawPolicy = .onSetNeedsDisplay
        }

        @available(*, unavailable)
        required init?(coder _: NSCoder) { nil }

        override var isFlipped: Bool { true }
        override var wantsUpdateLayer: Bool { true }

        override func hitTest(_: NSPoint) -> NSView? { nil }

        override func setFrameSize(_ size: NSSize) {
            super.setFrameSize(size)
            needsDisplay = true
        }

        override func viewDidChangeBackingProperties() {
            super.viewDidChangeBackingProperties()
            needsDisplay = true
        }

        override func viewDidChangeEffectiveAppearance() {
            super.viewDidChangeEffectiveAppearance()
            needsDisplay = true
        }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            if window == nil {
                link?.invalidate()
                link = nil
            }
        }

        func take(_ next: Ground) {
            let (lit, held) = (now.lit, now.held)
            now = next
            needsDisplay = true
            if lit != next.lit {
                (from, begun) = (shown, CACurrentMediaTime())
                if NSWorkspace.shared.accessibilityDisplayShouldReduceMotion || next.look == "plain" { shown = goal }
            }
            if lit != next.lit || next.held && !held { run() }
        }

        private func run() {
            if window == nil {
                shown = goal
                return
            }
            if link == nil {
                link = displayLink(target: self, selector: #selector(tick))
                link?.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 60, preferred: 60)
                link?.add(to: .main, forMode: .common)
            }
            last = CACurrentMediaTime()
            link?.isPaused = false
        }

        @objc private func tick() {
            let time = CACurrentMediaTime()
            if shown != goal {
                let part = min(1, (time - begun) / (now.lit ? 1.5 : 0.95))
                let curve: UnitCurve = now.lit
                    ? .bezier(startControlPoint: UnitPoint(x: 0.15, y: 0.55), endControlPoint: UnitPoint(x: 0.3, y: 1))
                    : .bezier(startControlPoint: UnitPoint(x: 0.45, y: 0), endControlPoint: UnitPoint(x: 0.55, y: 1))
                shown = part >= 1 ? goal : from + (goal - from) * CGFloat(curve.value(at: part))
            }
            let pulses = now.look == "dots" && shown == 1 && (now.held || wave > 0)
            wave = pulses ? wave + CGFloat(time - last) * 0.54 : 0
            if wave >= 1.9 { wave = 0 }
            last = time
            needsDisplay = true
            if shown == goal, wave == 0, !now.held { link?.isPaused = true }
        }

        override func updateLayer() {
            guard let layer else { return }
            let smooth = now.look == "smooth"
            let scale = smooth ? 0.25 : window?.backingScaleFactor ?? 2
            let (wide, high) = (Int((bounds.width * scale).rounded(.up)), Int((bounds.height * scale).rounded(.up)))
            guard now.look != "plain", shown > 0, wide > 0, high > 0,
                  let space = CGColorSpace(name: CGColorSpace.sRGB),
                  let page = CGContext(
                      data: nil, width: wide, height: high, bitsPerComponent: 8, bytesPerRow: wide * 4, space: space,
                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
                  ),
                  let out = page.data
            else {
                layer.contents = nil
                return
            }
            page.clear(CGRect(x: 0, y: 0, width: wide, height: high))
            let dark = effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
            var (accent, back): (UInt32, UInt32) = (0, 0)
            effectiveAppearance.performAsCurrentDrawingAppearance {
                (accent, back) = (code(.controlAccentColor), code(.windowBackgroundColor))
            }
            let at = [bounds.width, bounds.height, now.full, now.inset, now.spot.x, now.spot.y, now.core, scale, shown, wave < 1 ? wave : 0].map { Float($0) }
            toSky?(at, UInt32(wide), UInt32(high), accent, back, (dark ? 1 : 0) | (smooth ? 2 : 0), out.assumingMemoryBound(to: UInt8.self))
            layer.contents = page.makeImage()
            layer.opacity = smooth ? Float(shown) : 1
        }
    }
}
