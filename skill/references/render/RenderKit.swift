// RenderKit — agent-verify render template, version 1.
// Source: agent-verify skill/references/render/RenderKit.swift. Copy it into a unit-test
// target, hosted by an app or not (an SPM package's test target); keep this header. When the
// template changes, diff your copy against it.
//
// What it does, and nothing more: host a page (UIView, UIViewController or SwiftUI View) in a
// window of the test process under a variant (light/dark, text size, layout direction, size),
// write a PNG, a render tree (output.md, version 1) with measured facts per element, and what
// every UIKit view was really given (font, colour, image),
// drive controls through their accessibility entry points, and diff state snapshots. It does
// not judge: whether a fact is right is decided by the test's assertions or by the model
// reading the facts against the input.
import SwiftUI
import UIKit

@MainActor
enum RenderKit {
    nonisolated static let formatVersion = 1

    // MARK: Variants

    struct Variant {
        var name: String
        var size = CGSize(width: 390, height: 844)
        var style: UIUserInterfaceStyle = .light
        var contentSize: UIContentSizeCategory = .large
        var rtl = false
        /// What the real host paints behind the page. `nil` keeps the page's own background;
        /// a transparent page then renders on nothing, and the text facts say so.
        var background: UIColor?
        var scale: CGFloat = 3
    }

    /// Light and dark, at the default text size and the largest accessibility size.
    static let standardVariants: [Variant] = [
        Variant(name: "light", style: .light),
        Variant(name: "dark", style: .dark),
        Variant(name: "light-ax5", style: .light, contentSize: .accessibilityExtraExtraExtraLarge),
        Variant(name: "dark-ax5", style: .dark, contentSize: .accessibilityExtraExtraExtraLarge),
    ]

    /// Where PNGs, trees and interaction records go: $RENDERKIT_OUT (pass it to xcodebuild as
    /// TEST_RUNNER_RENDERKIT_OUT), else a temporary directory.
    static var outDir: URL {
        let path = ProcessInfo.processInfo.environment["RENDERKIT_OUT"] ?? NSTemporaryDirectory() + "renderkit"
        let url = URL(fileURLWithPath: path)
        try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }

    /// The test runs inside an app (a hosted test target). Without one (an SPM package's test
    /// target) there is no UIApplication: drawHierarchy draws nothing and no app loads the
    /// accessibility runtime, so the template captures with layer.render and loads it itself.
    static var hosted: Bool { application != nil }

    /// `UIApplication.shared` is nil without an app host; Swift's non-optional getter would crash.
    static var application: UIApplication? {
        (UIApplication.self as AnyObject).value(forKey: "sharedApplication") as? UIApplication
    }

    /// Turns on the accessibility runtime the way UI automation does, so UIKit and SwiftUI build
    /// their accessibility elements (ids, labels, activation, custom actions). Call once before
    /// hosting a page. In a hosted target the app loads the runtime when automation is switched
    /// on; without a host nobody answers that switch, so the runtime is loaded here in the order
    /// UIKit loads it at app launch (private entry points, test code only).
    @discardableResult
    static func enableAccessibility() -> Bool {
        guard let h = dlopen("/usr/lib/libAccessibility.dylib", RTLD_NOW),
              let get = dlsym(h, "_AXSAutomationEnabled"),
              let set = dlsym(h, "_AXSSetAutomationEnabled") else { return false }
        typealias Get = @convention(c) () -> Int32
        typealias Set = @convention(c) (Int32) -> Void
        if unsafeBitCast(get, to: Get.self)() == 0 { unsafeBitCast(set, to: Set.self)(1) }
        guard unsafeBitCast(get, to: Get.self)() != 0 else { return false }
        return hosted || loadAccessibilityRuntime()
    }

    private static var runtimeLoaded = false
    /// Without an app host: the step that failed to load the accessibility runtime, if one did.
    /// The render tree's `reason` quotes it.
    private(set) static var accessibilityFailure: String?

    private static func loadAccessibilityRuntime() -> Bool {
        if runtimeLoaded { return true }
        if accessibilityFailure != nil { return false }   // failed once: the same steps fail again
        func fail(_ step: String) -> Bool { accessibilityFailure = "accessibility runtime not loaded without an app host: \(step)"; return false }
        let root = ProcessInfo.processInfo.environment["IPHONE_SIMULATOR_ROOT"] ?? ""
        guard dlopen(root + "/System/Library/PrivateFrameworks/UIAccessibility.framework/UIAccessibility", RTLD_NOW) != nil
        else { return fail("dlopen UIAccessibility.framework failed") }
        guard let loader = NSClassFromString("UIAccessibilityLoader") as AnyObject? else { return fail("no UIAccessibilityLoader class") }
        for selector in ["_accessibilityInitializeRuntimeOverrides", "_accessibilityStartMiniServer"] {
            let sel = NSSelectorFromString(selector)
            guard loader.responds(to: sel) else { return fail("UIAccessibilityLoader has no +\(selector)") }
            _ = loader.perform(sel)
        }
        guard let bundle = Bundle(path: root + "/System/Library/AccessibilityBundles/UIKit.axbundle"),
              (try? bundle.loadAndReturnError()) != nil,
              let glue = bundle.principalClass as AnyObject? else { return fail("UIKit.axbundle did not load") }
        let overrides = NSSelectorFromString("_accessibilityInitializeSubclassRuntimeOverrides")
        guard glue.responds(to: overrides) else { return fail("UIKit.axbundle's principal class has no +_accessibilityInitializeSubclassRuntimeOverrides") }
        _ = glue.perform(overrides)
        spin(0.2)
        let probe = UILabel()
        probe.text = "probe"   // a label without text is not an element even with the runtime on
        guard probe.isAccessibilityElement else { return fail("all steps ran but a UILabel is still not an accessibility element") }
        runtimeLoaded = true
        return true
    }

    // MARK: Render tree (output.md)

    struct Tree: Codable, Equatable {
        var version = RenderKit.formatVersion
        var page: String
        var variant: VariantInfo
        /// false: the test target has no app host (see `RenderKit.hosted`).
        var hosted: Bool
        /// How the PNG was made: `drawHierarchy` (what the screen shows) or `layer.render`
        /// (without an app host; effects the render server composites, such as blur, may be
        /// missing). Absent when nothing was drawn.
        var capture: String?
        var renderable: Bool
        var reason: String?
        var size: [Double]
        /// Frames of the list rows, by `row`.
        var rows: [[Double]]
        var elements: [Element]
    }

    struct VariantInfo: Codable, Equatable {
        var name: String
        var style: String
        var contentSize: String
        var rtl: Bool
        var background: String?
    }

    struct Element: Codable, Equatable {
        var id: String?
        var label: String?
        var value: String?
        var traits: [String]
        var frame: [Double]
        /// Index of the list row (table or collection cell) the element sits in, top to bottom.
        var row: Int?
        var text: TextFacts?
    }

    struct TextFacts: Codable, Equatable {
        /// Width the label needs on one line in `font`, against the element's width.
        var neededWidth: Double
        var font: String
        /// Lines the element's height holds in `font`.
        var lines: Int
        /// The text needs more room than its lines give (cut off or ellipsized).
        var truncated: Bool
        /// Its longest word is wider than the element: the word is broken across lines.
        var breaksWord: Bool
        /// Measured from the pixels inside the element's frame.
        var foreground: String?
        var background: String?
        /// false: nothing opaque behind the text (a transparent page without its host).
        var backgroundDrawn: Bool
        var contrast: Double?
        /// The whole text is struck through. Absent when it can't be told: nothing measured, or
        /// more lines than the pixels are searched for.
        var lineThrough: Bool?
    }

    // MARK: View facts (output.md)

    /// What one visible UIKit view was really given. The accessibility tree merges a list cell
    /// into one element and knows no fonts; here its title, body and buttons stay apart, and a
    /// value the code sets and then overrides shows as drawn. SwiftUI text is not in views.
    struct ViewFact: Codable, Equatable {
        var kind: String
        var text: String?
        var image: String?
        /// Every font and colour the text is drawn in, in order; more than one when runs differ.
        var fonts: [String]?
        var colors: [String]?
        var lineHeight: Double?
        var background: String?
        var radius: Double?
        var border: String?
        /// How opaque the view and its ancestors leave it, when less than 1.
        var alpha: Double?
        var frame: [Double]
    }

    static func viewFacts(_ window: UIView) -> [ViewFact] {
        var out: [ViewFact] = []
        /// `clip` is what the ancestors leave visible, `alpha` how much they fade it.
        func visit(_ v: UIView, _ clip: CGRect, _ alpha: CGFloat) {
            let alpha = alpha * v.alpha
            guard !v.isHidden, alpha > 0.01 else { return }
            let f = v.convert(v.bounds, to: window)
            if f.width > 0, f.height > 0, f.intersects(clip), var x = fact(v) {
                x.frame = [f.minX, f.minY, f.width, f.height].map(r)
                x.alpha = alpha < 1 ? r(alpha) : nil
                out.append(x)
            }
            // A view without a size still shows its subviews unless it clips them.
            let inner = v.clipsToBounds ? clip.intersection(f) : clip
            guard !inner.isEmpty else { return }
            v.subviews.forEach { visit($0, inner, alpha) }
        }
        visit(window, window.bounds, 1)
        return out
    }

    /// `nil` when the view draws nothing of its own.
    private static func fact(_ v: UIView) -> ViewFact? {
        func color(_ c: UIColor?) -> String? {
            guard let c = c?.resolvedColor(with: v.traitCollection), c.cgColor.alpha > 0 else { return nil }
            return hex(c)
        }
        var x = ViewFact(kind: String(describing: type(of: v)), background: color(v.backgroundColor), frame: [])
        /// Every font and colour in the text; `font` and `textColor` fill in for runs that name none.
        func text(_ text: NSAttributedString?, _ font: UIFont?, _ textColor: UIColor?) {
            guard let text, text.length > 0 else { return }
            var fonts: [String] = [], colors: [String] = []
            text.enumerateAttributes(in: NSRange(location: 0, length: text.length)) { at, _, _ in
                if let f = at[.font] as? UIFont ?? font {
                    let s = "\(f.fontName) \(r(f.pointSize))"
                    if !fonts.contains(s) { fonts.append(s) }
                }
                if let s = color(at[.foregroundColor] as? UIColor ?? textColor), !colors.contains(s) { colors.append(s) }
                if let p = at[.paragraphStyle] as? NSParagraphStyle, p.minimumLineHeight > 0 { x.lineHeight = r(p.minimumLineHeight) }
            }
            x.text = text.string
            x.fonts = fonts
            x.colors = colors
        }
        if let l = v as? UILabel {
            text(l.attributedText ?? l.text.map { NSAttributedString(string: $0) }, l.font, l.textColor)
        } else if let t = v as? UITextField {
            // The placeholder of an empty field is a label among its subviews, read like any other.
            if t.text?.isEmpty == false { text(t.attributedText, t.font, t.textColor) }
        } else if let t = v as? UITextView {
            text(t.attributedText, t.font, t.textColor)
        } else if let i = v as? UIImageView, let image = i.image {
            // Only the description says which asset or symbol an image came from.
            let d = image.description
            x.image = ["named(", "symbol(system: "].lazy.compactMap { mark in
                d.range(of: mark).map { String(d[$0.upperBound...].prefix { $0 != ")" && $0 != "," }) }
            }.first ?? "(unnamed)"
            // A tint is drawn only in images that take one.
            if image.renderingMode == .alwaysTemplate || image.isSymbolImage && image.renderingMode != .alwaysOriginal {
                x.colors = color(i.tintColor).map { [$0] }
            }
        }
        if v.layer.cornerRadius > 0 { x.radius = r(v.layer.cornerRadius) }
        if v.layer.borderWidth > 0 {
            x.border = "\(r(v.layer.borderWidth)) \(color(v.layer.borderColor.map(UIColor.init(cgColor:))) ?? "clear")"
        }
        return x.text != nil || x.image != nil || x.background != nil || x.border != nil ? x : nil
    }

    // MARK: Interaction record (output.md)

    struct Interaction: Codable {
        var version = RenderKit.formatVersion
        var page: String
        var action: String
        var target: String
        var hosted: Bool
        var driven: Bool
        var via: String?
        var reason: String?
        var stateChanges: [Change]
        var unasserted: [Change]
    }

    struct Change: Codable, Equatable, CustomStringConvertible {
        var path: String
        var before: String?
        var after: String?
        var description: String { "\(path): \(before ?? "∅") → \(after ?? "∅")" }
    }

    // MARK: Hosting

    @MainActor
    final class Page {
        let name: String
        let variant: Variant
        let window: UIWindow
        let controller: UIViewController

        init(_ name: String, _ variant: Variant, make: () -> UIViewController) {
            self.name = name
            self.variant = variant
            let scene = RenderKit.application?.connectedScenes.compactMap { $0 as? UIWindowScene }.first
            window = scene.map { UIWindow(windowScene: $0) } ?? UIWindow()
            window.frame = CGRect(origin: .zero, size: variant.size)
            window.overrideUserInterfaceStyle = variant.style
            window.traitOverrides.preferredContentSizeCategory = variant.contentSize
            window.traitOverrides.layoutDirection = variant.rtl ? .rightToLeft : .leftToRight
            window.semanticContentAttribute = variant.rtl ? .forceRightToLeft : .forceLeftToRight
            window.backgroundColor = variant.background
            controller = make()
            window.rootViewController = controller
            window.isHidden = false
            window.layoutIfNeeded()
            settle()
        }

        convenience init<V: View>(_ name: String, _ variant: Variant, swiftUI: () -> V) {
            self.init(name, variant) { UIHostingController(rootView: swiftUI()) }
        }

        convenience init(_ name: String, _ variant: Variant, view: @escaping () -> UIView) {
            self.init(name, variant) {
                let vc = UIViewController()
                let v = view()
                v.translatesAutoresizingMaskIntoConstraints = false
                vc.view.addSubview(v)
                // Fills the page unless it has a height of its own: a table or scroll view has none.
                let bottom = v.bottomAnchor.constraint(equalTo: vc.view.bottomAnchor)
                bottom.priority = UILayoutPriority(1)
                NSLayoutConstraint.activate([
                    bottom,
                    v.topAnchor.constraint(equalTo: vc.view.topAnchor),
                    v.leadingAnchor.constraint(equalTo: vc.view.leadingAnchor),
                    v.trailingAnchor.constraint(equalTo: vc.view.trailingAnchor),
                ])
                vc.view.backgroundColor = .clear
                return vc
            }
        }

        func close() { window.isHidden = true }

        /// Runs the main loop until two walks of the accessibility tree agree (or `timeout`).
        @discardableResult
        func settle(timeout: TimeInterval = 3) -> Bool {
            let end = Date().addingTimeInterval(timeout)
            var last = RenderKit.walk(window).map(\.element)
            while Date() < end {
                RenderKit.spin(0.1)
                let now = RenderKit.walk(window).map(\.element)
                if now == last, !now.isEmpty { return true }
                last = now
            }
            return false
        }

        /// Spins until `condition` holds; false on timeout (an asynchronous action that never
        /// lands is a check error, not a block).
        func waitUntil(timeout: TimeInterval = 3, _ condition: () -> Bool) -> Bool {
            let end = Date().addingTimeInterval(timeout)
            while !condition() {
                if Date() >= end { return false }
                RenderKit.spin(0.05)
            }
            settle()
            return true
        }

        /// The render tree with measured facts. `fonts` names the text style an element id is
        /// set in (SwiftUI text exposes no font); unnamed ids are measured in `.body`.
        func tree(fonts: [String: UIFont.TextStyle] = [:]) -> Tree {
            let (image, capture) = RenderKit.image(of: window, scale: variant.scale)
            let drawn = capture != nil
            let pixels = Pixels(image)
            let found = RenderKit.walk(window)
            let rows = RenderKit.rowFrames(window)
            let elements = found.map { item -> Element in
                var e = item.element
                if let label = e.label, !label.isEmpty, !e.traits.contains("textField") {
                    e.text = RenderKit.textFacts(label, item.object, e.frame, fonts[e.id ?? ""] ?? .body,
                                                 window.traitCollection, pixels, variant.scale)
                }
                return e
            }
            let reason = !drawn
                ? "drawHierarchy returned false, the image is blank: the window is not rendered"
                : !elements.isEmpty ? nil
                : RenderKit.accessibilityFailure ?? "no accessibility elements: call RenderKit.enableAccessibility(), or the page drew nothing"
            return Tree(page: name,
                        variant: VariantInfo(name: variant.name, style: variant.style == .dark ? "dark" : "light",
                                             contentSize: variant.contentSize.rawValue, rtl: variant.rtl,
                                             background: variant.background.map { RenderKit.hex($0.resolvedColor(with: window.traitCollection)) }),
                        hosted: RenderKit.hosted, capture: capture,
                        renderable: drawn && !elements.isEmpty, reason: reason,
                        size: [Double(variant.size.width), Double(variant.size.height)],
                        rows: rows.map { [$0.minX, $0.minY, $0.width, $0.height].map(RenderKit.r) }, elements: elements)
        }

        /// Writes `<name>@<variant>.png` and `.json` into `outDir`; returns the tree.
        @discardableResult
        func write(fonts: [String: UIFont.TextStyle] = [:], suffix: String = "") throws -> Tree {
            let t = tree(fonts: fonts)
            let base = "\(name)@\(variant.name)\(suffix)"
            let png = RenderKit.image(of: window, scale: variant.scale).image.pngData()
            try png?.write(to: RenderKit.outDir.appendingPathComponent(base + ".png"))
            try RenderKit.encode(t).write(to: RenderKit.outDir.appendingPathComponent(base + ".json"))
            let lines = try views().map { String(decoding: try RenderKit.line($0), as: UTF8.self) }
            try Data(lines.joined(separator: "\n").utf8).write(to: RenderKit.outDir.appendingPathComponent(base + ".views.jsonl"))
            return t
        }

        /// What each visible UIKit view was really given, read from the views themselves.
        func views() -> [ViewFact] { RenderKit.viewFacts(window) }

        /// The element with `id` (and `label`, when given) on the row whose element `rowOf`
        /// has that label: `find("item_toggle", rowOf: "milk")`.
        func find(_ id: String, label: String? = nil, rowOf: String? = nil) -> NSObject? {
            let all = RenderKit.walk(window)
            var rowIndex: Int?
            if let rowOf {
                guard let anchor = all.first(where: { $0.element.label == rowOf }) else { return nil }
                rowIndex = anchor.element.row
                if rowIndex == nil { // not in a list: same horizontal band
                    let a = anchor.element.frame
                    return all.first { o in
                        o.element.id == id && (label == nil || o.element.label == label)
                            && o.element.frame[1] < a[1] + a[3] && a[1] < o.element.frame[1] + o.element.frame[3]
                    }?.object
                }
            }
            return all.first { o in
                o.element.id == id && (label == nil || o.element.label == label) && (rowIndex == nil || o.element.row == rowIndex)
            }?.object
        }

        /// Activates a control through its accessibility entry point, as VoiceOver and UI
        /// automation do; UIKit controls that don't implement activation get their primary
        /// action sent. Returns how it was driven; `driven: false` means hand it to device-flow.
        func activate(_ target: NSObject?, named: String) -> (driven: Bool, via: String?, reason: String?) {
            guard let target else { return (false, nil, "element \(named) not found") }
            if target.accessibilityActivate() {
                settle()
                return (true, "accessibilityActivate", nil)
            }
            if let control = target as? UIControl, control.isEnabled {
                control.sendActions(for: control is UIButton ? .touchUpInside : .primaryActionTriggered)
                settle()
                return (true, "sendActions", nil)
            }
            return (false, nil, "\(named) does not handle accessibilityActivate and is not a UIControl (custom gesture?)")
        }

        /// Runs the custom accessibility action `actionName` on `target` (swipe actions of a
        /// table row are offered this way). When the element itself offers none, the row's cell
        /// is asked for the list UIKit's accessibility layer builds from the swipe configuration
        /// (`_privateAccessibilityCustomActions`); `via` says which.
        func perform(_ actionName: String, on target: NSObject?) -> (driven: Bool, via: String?, reason: String?) {
            guard let target else { return (false, nil, "element not found") }
            let own = target.accessibilityCustomActions ?? []
            let cellActions = own.contains(where: { $0.name == actionName }) ? [] : rowActions(of: target)
            let via = own.contains(where: { $0.name == actionName }) ? "accessibilityCustomAction" : "cellPrivateAccessibilityCustomAction"
            guard let action = (own + cellActions).first(where: { $0.name == actionName }) else {
                return (false, nil, "no custom action \(actionName); offered: \((own + cellActions).map(\.name))")
            }
            let done: Bool
            if let handler = action.actionHandler { done = handler(action) }
            else if let t = action.target as? NSObject { done = t.perform(action.selector, with: action) != nil }
            else { done = false }
            settle()
            return done ? (true, via, nil) : (false, nil, "custom action \(actionName) returned false")
        }

        /// The custom actions UIKit's accessibility layer offers for the list cell `target` is in:
        /// the cell the accessibility walk reached it through, not one found by position.
        private func rowActions(of target: NSObject) -> [UIAccessibilityCustomAction] {
            let sel = NSSelectorFromString("_privateAccessibilityCustomActions")
            guard let row = RenderKit.walk(window).first(where: { $0.object === target })?.element.row else { return [] }
            let cells = RenderKit.cells(window)
            guard row < cells.count else { return [] }
            let cell = cells[row]
            guard cell.responds(to: sel) else { return [] }
            return cell.perform(sel)?.takeUnretainedValue() as? [UIAccessibilityCustomAction] ?? []
        }

        /// Writes `<name>.<action>.interaction.json` and returns the record.
        @discardableResult
        func record(_ action: String, target: String, _ result: (driven: Bool, via: String?, reason: String?),
                    changes: [Change], asserted: Set<String>) throws -> Interaction {
            let rec = Interaction(page: name, action: action, target: target, hosted: RenderKit.hosted,
                                  driven: result.driven, via: result.via,
                                  reason: result.reason, stateChanges: changes,
                                  unasserted: RenderKit.unasserted(changes, asserted: asserted))
            let file = "\(name)@\(variant.name).\(action).interaction.json"
            try RenderKit.encode(rec).write(to: RenderKit.outDir.appendingPathComponent(file))
            return rec
        }
    }

    // MARK: State snapshots

    /// Every leaf that differs between two snapshots of the page's state (any Encodable).
    nonisolated static func diff<S: Encodable>(_ before: S, _ after: S) throws -> [Change] {
        func flat(_ v: Any, _ path: String, _ out: inout [String: String]) {
            if let d = v as? [String: Any] {
                for (k, x) in d { flat(x, path.isEmpty ? k : "\(path).\(k)", &out) }
            } else if let a = v as? [Any] {
                for (i, x) in a.enumerated() { flat(x, "\(path)[\(i)]", &out) }
            } else if let n = v as? NSNumber, CFGetTypeID(n) == CFBooleanGetTypeID() {
                out[path] = n.boolValue ? "true" : "false"  // not "1"/"0", which reads like a count
            } else {
                out[path] = "\(v)"
            }
        }
        let enc = JSONEncoder()
        var a: [String: String] = [:], b: [String: String] = [:]
        flat(try JSONSerialization.jsonObject(with: enc.encode([before]), options: []), "", &a)
        flat(try JSONSerialization.jsonObject(with: enc.encode([after]), options: []), "", &b)
        return Set(a.keys).union(b.keys).sorted().compactMap { k in
            a[k] == b[k] ? nil : Change(path: k == "[0]" ? "" : String(k.dropFirst(k.hasPrefix("[0].") ? 4 : 3)),
                                       before: a[k], after: b[k])
        }
    }

    /// Changes no assertion named: for an exhaustive check, this must be empty.
    nonisolated static func unasserted(_ changes: [Change], asserted: Set<String>) -> [Change] {
        changes.filter { !asserted.contains($0.path) }
    }

    // MARK: Internals

    nonisolated static func spin(_ seconds: TimeInterval) { RunLoop.main.run(until: Date().addingTimeInterval(seconds)) }

    nonisolated static func encode<T: Encodable>(_ v: T) throws -> Data {
        let e = JSONEncoder()
        e.outputFormatting = [.prettyPrinted, .sortedKeys]
        e.keyEncodingStrategy = .convertToSnakeCase
        return try e.encode(v)
    }

    /// The same on one line, for files read with grep.
    nonisolated static func line<T: Encodable>(_ v: T) throws -> Data {
        let e = JSONEncoder()
        e.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        e.keyEncodingStrategy = .convertToSnakeCase
        return try e.encode(v)
    }

    /// The window as the screen shows it (drawHierarchy). Without an app host drawHierarchy
    /// draws nothing, so the layer tree is rendered instead; `capture` says which, and is nil
    /// when a hosted window was not drawn (the image is then blank).
    static func image(of window: UIWindow, scale: CGFloat) -> (image: UIImage, capture: String?) {
        let format = UIGraphicsImageRendererFormat()
        format.scale = scale
        format.opaque = false
        format.preferredRange = .standard
        let renderer = UIGraphicsImageRenderer(bounds: window.bounds, format: format)
        var drawn = false
        let image = renderer.image { _ in drawn = window.drawHierarchy(in: window.bounds, afterScreenUpdates: true) }
        if drawn { return (image, "drawHierarchy") }
        if hosted { return (image, nil) }
        return (renderer.image { ctx in window.layer.render(in: ctx.cgContext) }, "layer.render")
    }

    struct Found { var element: Element; var object: NSObject }

    /// Accessibility elements in reading order, as an assistive technology sees them. `row`
    /// numbers the list cells (table or collection) top to bottom. A table hands out its rows'
    /// elements itself, not through the cell views: an element reached through a list that is
    /// not inside a cell view gets the visible cell of that list whose frame holds it.
    static func walk(_ window: UIWindow) -> [Found] {
        var out: [Found] = []
        var cells: [CGRect] = []   // by encounter order
        func cellFrames(of list: UIView) -> [CGRect] {
            var found: [CGRect] = []
            func scan(_ v: UIView) {
                if v.isHidden || v.alpha <= 0.01 { return }
                if v is UITableViewCell || v is UICollectionViewCell { found.append(v.convert(v.bounds, to: window)); return }
                v.subviews.forEach(scan)
            }
            list.subviews.forEach(scan)
            return found
        }
        func walk(_ o: NSObject, _ depth: Int, _ cell: Int?, _ list: [CGRect]? = nil) {
            guard depth < 80 else { return }
            if let v = o as? UIView, v.isHidden || v.alpha <= 0.01 { return }
            if o.accessibilityElementsHidden { return }
            var cell = cell
            var list = list
            if let v = o as? UIView, v is UITableView || v is UICollectionView { list = cellFrames(of: v) }
            if let v = o as? UIView, v is UITableViewCell || v is UICollectionViewCell {
                cell = cells.count
                cells.append(v.convert(v.bounds, to: window))
            } else if cell == nil, !(o is UIView), let list {
                let f = window.convert(o.accessibilityFrame, from: window.screen.coordinateSpace)
                let holders = list.filter { $0.insetBy(dx: -0.5, dy: -0.5).contains(f) && !f.isEmpty }
                if holders.count == 1 {
                    cell = cells.firstIndex(of: holders[0]) ?? cells.count
                    if cell == cells.count { cells.append(holders[0]) }
                }
            }
            if o.isAccessibilityElement {
                out.append(Found(element: element(o, window, cell), object: o))
                return
            }
            if let els = o.accessibilityElements as? [NSObject], !els.isEmpty {
                els.forEach { walk($0, depth + 1, cell, list) }
                return
            }
            let n = o.accessibilityElementCount()
            if n != NSNotFound, n > 0 {
                for i in 0..<n { if let e = o.accessibilityElement(at: i) as? NSObject { walk(e, depth + 1, cell, list) } }
                return
            }
            if let v = o as? UIView { v.subviews.forEach { walk($0, depth + 1, cell, list) } }
        }
        walk(window, 0, nil)
        let rows = rowFrames(window)
        for i in out.indices { out[i].element.row = out[i].element.row.flatMap { rows.firstIndex(of: cells[$0]) } }
        return out
    }

    /// Frames of visible list cells, top to bottom: what `Element.row` indexes.
    static func rowFrames(_ window: UIWindow) -> [CGRect] { cells(window).map { $0.convert($0.bounds, to: window) } }

    /// Visible list cells, top to bottom, in `rowFrames` order.
    static func cells(_ window: UIWindow) -> [UIView] {
        var out: [UIView] = []
        func walk(_ v: UIView) {
            if v.isHidden || v.alpha <= 0.01 { return }
            if v is UITableViewCell || v is UICollectionViewCell { out.append(v) }
            v.subviews.forEach(walk)
        }
        walk(window)
        let frames = out.map { $0.convert($0.bounds, to: window) }
        return out.indices.sorted { (frames[$0].minY, $0) < (frames[$1].minY, $1) }.map { out[$0] }
    }

    private static func element(_ o: NSObject, _ window: UIWindow, _ cell: Int?) -> Element {
        let f = window.convert(o.accessibilityFrame, from: window.screen.coordinateSpace)
        let id = (o as? UIAccessibilityIdentification)?.accessibilityIdentifier
            ?? (o.responds(to: NSSelectorFromString("accessibilityIdentifier")) ? o.value(forKey: "accessibilityIdentifier") as? String : nil)
        return Element(id: id, label: o.accessibilityLabel, value: o.accessibilityValue,
                       traits: traitNames(o.accessibilityTraits),
                       frame: [f.minX, f.minY, f.width, f.height].map(r), row: cell, text: nil)
    }

    private static func traitNames(_ t: UIAccessibilityTraits) -> [String] {
        let known: [(UIAccessibilityTraits, String)] = [
            (.button, "button"), (.link, "link"), (.header, "header"), (.searchField, "searchField"),
            (.image, "image"), (.selected, "selected"), (.staticText, "staticText"), (.notEnabled, "notEnabled"),
            (.adjustable, "adjustable"), (.updatesFrequently, "updatesFrequently"), (.tabBar, "tabBar"),
            (UIAccessibilityTraits(rawValue: 1 << 18), "textField"), (UIAccessibilityTraits(rawValue: 1 << 53), "toggle"),
        ]
        return known.filter { t.contains($0.0) }.map(\.1)
    }

    private static func textFacts(_ text: String, _ object: NSObject, _ frame: [Double], _ style: UIFont.TextStyle,
                                  _ traits: UITraitCollection, _ px: Pixels, _ scale: CGFloat) -> TextFacts {
        let font: UIFont
        let needed: CGFloat
        var struck: Bool?
        let width = CGFloat(frame[2])
        if let label = object as? UILabel {
            font = label.font
            needed = label.sizeThatFits(CGSize(width: .greatestFiniteMagnitude, height: CGFloat(frame[3]))).width
            struck = label.attributedText.map { t in
                var all = t.length > 0
                t.enumerateAttribute(.strikethroughStyle, in: NSRange(location: 0, length: t.length)) { v, _, _ in all = all && (v as? Int ?? 0) != 0 }
                return all
            }
        } else {
            font = UIFont.preferredFont(forTextStyle: style, compatibleWith: traits)
            needed = (text as NSString).size(withAttributes: [.font: font]).width
        }
        let ink = px.ink(in: CGRect(x: frame[0], y: frame[1], width: frame[2], height: frame[3]), scale: scale)
        let lines = max(1, Int((CGFloat(frame[3]) / font.lineHeight).rounded()))
        // Words as the language breaks them: a line of Chinese has no spaces and is not one word.
        var longestWord: CGFloat = 0
        text.enumerateSubstrings(in: text.startIndex..., options: .byWords) { word, _, _, _ in
            longestWord = max(longestWord, ((word ?? "") as NSString).size(withAttributes: [.font: font]).width)
        }
        // Laid out in this width, whole words per line: wrapped text needs more than its length says.
        let height = (text as NSString).boundingRect(with: CGSize(width: width + 1, height: .greatestFiniteMagnitude),
                                                     options: .usesLineFragmentOrigin, attributes: [.font: font], context: nil).height
        return TextFacts(neededWidth: r(needed), font: object is UILabel ? font.fontName : "\(style.rawValue) \(r(font.pointSize))pt",
                         lines: lines, truncated: height > CGFloat(frame[3]) + font.lineHeight / 2, breaksWord: longestWord > width + 1, foreground: ink.fg.map(hex), background: ink.bg.map(hex),
                         backgroundDrawn: ink.bg != nil, contrast: ink.contrast.map(r),
                         lineThrough: struck ?? (ink.fg == nil || lines > 3 ? nil : ink.lineThrough))
    }

    /// Pixels of a rendered window, sRGB RGBA8.
    struct Pixels {
        let data: [UInt8]
        let w: Int, h: Int

        init(_ image: UIImage) {
            let cg = image.cgImage!
            w = cg.width; h = cg.height
            var buf = [UInt8](repeating: 0, count: w * h * 4)
            let ctx = CGContext(data: &buf, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                                space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
            ctx.draw(cg, in: CGRect(x: 0, y: 0, width: w, height: h))
            data = buf
        }

        /// Background = the most common color in the frame; foreground = among colors covering
        /// at least 2% of it, the one farthest from the background in contrast.
        func ink(in rect: CGRect, scale: CGFloat) -> (fg: UIColor?, bg: UIColor?, contrast: CGFloat?, lineThrough: Bool) {
            let x0 = max(0, Int(rect.minX * scale)), x1 = min(w, Int(rect.maxX * scale))
            let y0 = max(0, Int(rect.minY * scale)), y1 = min(h, Int(rect.maxY * scale))
            guard x1 > x0, y1 > y0 else { return (nil, nil, nil, false) }
            var counts: [UInt32: Int] = [:]
            for y in y0..<y1 { for x in x0..<x1 { counts[key(x, y), default: 0] += 1 } }
            let total = (x1 - x0) * (y1 - y0)
            guard let bgKey = counts.max(by: { $0.value < $1.value || ($0.value == $1.value && $0.key > $1.key) })?.key else { return (nil, nil, nil, false) }
            if alpha(bgKey) < 128 { return (nil, nil, nil, false) }
            let bg = color(bgKey)
            let candidates = counts.filter { $0.key != bgKey && $0.value * 50 >= total }.map(\.key).sorted()
            let fgKey = candidates.max { contrast(color($0), bg) < contrast(color($1), bg) }
            guard let fgKey else { return (nil, bg, nil, false) }
            let fg = color(fgKey)
            // Ink: pixels clearly off the background. A strikethrough is a row in the middle
            // band where ink runs unbroken across the whole inked width.
            func isInk(_ x: Int, _ y: Int) -> Bool { contrast(color(key(x, y)), bg) > 1.5 }
            var minX = x1, maxX = x0
            for y in y0..<y1 { for x in x0..<x1 where isInk(x, y) { minX = min(minX, x); maxX = max(maxX, x) } }
            var line = false
            if maxX > minX {
                let span = maxX - minX + 1
                let mid0 = y0 + (y1 - y0) * 3 / 10, mid1 = y0 + (y1 - y0) * 7 / 10
                for y in mid0..<mid1 {
                    var run = 0, best = 0
                    for x in minX...maxX { run = isInk(x, y) ? run + 1 : 0; best = max(best, run) }
                    if best * 10 >= span * 9 { line = true; break }
                }
            }
            return (fg, bg, contrast(fg, bg), line)
        }

        private func key(_ x: Int, _ y: Int) -> UInt32 {
            let i = (y * w + x) * 4
            return UInt32(data[i]) << 24 | UInt32(data[i + 1]) << 16 | UInt32(data[i + 2]) << 8 | UInt32(data[i + 3])
        }
        private func alpha(_ k: UInt32) -> Int { Int(k & 0xFF) }
        private func color(_ k: UInt32) -> UIColor {
            let a = CGFloat(k & 0xFF) / 255
            guard a > 0 else { return .clear }
            // Premultiplied: undo it, so the color is what was drawn.
            return UIColor(red: CGFloat(k >> 24 & 0xFF) / 255 / a, green: CGFloat(k >> 16 & 0xFF) / 255 / a,
                           blue: CGFloat(k >> 8 & 0xFF) / 255 / a, alpha: a)
        }
        private func contrast(_ a: UIColor, _ b: UIColor) -> CGFloat { RenderKit.contrast(a, b) }
    }

    /// WCAG 2.1 contrast ratio.
    nonisolated static func contrast(_ a: UIColor, _ b: UIColor) -> CGFloat {
        func lum(_ c: UIColor) -> CGFloat {
            var red: CGFloat = 0, green: CGFloat = 0, blue: CGFloat = 0, alpha: CGFloat = 0
            c.getRed(&red, green: &green, blue: &blue, alpha: &alpha)
            let lin = [red, green, blue].map { $0 <= 0.04045 ? $0 / 12.92 : pow(($0 + 0.055) / 1.055, 2.4) }
            return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]
        }
        let (l1, l2) = (lum(a), lum(b))
        return (max(l1, l2) + 0.05) / (min(l1, l2) + 0.05)
    }

    nonisolated static func r(_ x: CGFloat) -> Double { (Double(x) * 100).rounded() / 100 }
    nonisolated static func r(_ x: Double) -> Double { (x * 100).rounded() / 100 }

    nonisolated static func hex(_ c: UIColor) -> String {
        var red: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        c.getRed(&red, green: &g, blue: &b, alpha: &a)
        // A wide-gamut colour has parts outside 0...1: the nearest sRGB value, marked with *.
        let parts = [red, g, b], wide = parts.contains { $0 < -0.002 || $0 > 1.002 }
        let s = "#" + parts.map { String(format: "%02X", Int((min(max($0, 0), 1) * 255).rounded())) }.joined() + (wide ? "*" : "")
        return a < 1 ? "\(s)@\(r(a))" : s
    }
}
