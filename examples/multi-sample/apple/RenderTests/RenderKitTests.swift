// What RenderKit promises, on small UIKit pages: it reads the values a view really ended up
// with, keeps the texts of one list cell apart, and drives controls and reports what changed.
import Testing
import UIKit

@MainActor
@Suite(.serialized)
struct RenderKitTests {
    init() { RenderKit.enableAccessibility() }

    private let variant = RenderKit.Variant(name: "light", size: CGSize(width: 360, height: 400))

    /// Part of a label is overridden by its attributed text: the facts list what each part is
    /// drawn in, not only the font and colour set on the label.
    @Test func readsTheValueThatWonNotTheOneSetFirst() throws {
        let page = RenderKit.Page("override", variant, view: {
            let label = UILabel()
            label.font = .systemFont(ofSize: 16)
            label.textColor = .black
            let text = NSMutableAttributedString(string: "Leave request")
            text.addAttributes([.font: UIFont.systemFont(ofSize: 14), .foregroundColor: UIColor(red: 1, green: 0, blue: 0, alpha: 1)],
                               range: NSRange(location: 6, length: 7))
            label.attributedText = text
            return label
        })
        defer { page.close() }
        let fact = try #require(page.views().first { $0.text == "Leave request" })
        #expect(fact.fonts?.compactMap { $0.split(separator: " ").last } == ["16.0", "14.0"], "\(fact)")
        #expect(fact.colors == ["#000000", "#FF0000"], "\(fact)")
        try page.write()
        let written = try String(contentsOf: RenderKit.outDir.appendingPathComponent("override@light.views.jsonl"), encoding: .utf8)
        #expect(written.contains("Leave request"))
    }

    /// Values that are easy to report wrong: each of these once was.
    @Test func readsWhatIsDrawnInTheAwkwardCases() throws {
        let page = RenderKit.Page("awkward", variant, view: {
            let wide = UILabel(); wide.text = "wide"; wide.textColor = UIColor(displayP3Red: 1, green: 0, blue: 0, alpha: 1)
            let long = UITextView(); long.isScrollEnabled = false
            let runs = NSMutableAttributedString(string: "big ", attributes: [.font: UIFont.systemFont(ofSize: 16), .foregroundColor: UIColor(white: 0, alpha: 1)])
            runs.append(NSAttributedString(string: "small", attributes: [.font: UIFont.systemFont(ofSize: 12), .foregroundColor: UIColor(red: 1, green: 0, blue: 0, alpha: 1)]))
            long.attributedText = runs
            let field = UITextField(); field.placeholder = "hint"; field.textColor = .black
            let photo = UIImageView(image: UIGraphicsImageRenderer(size: CGSize(width: 9, height: 9)).image { $0.fill(CGRect(x: 0, y: 0, width: 9, height: 9)) })
            let star = UIImageView(image: UIImage(systemName: "star.fill")); star.tintColor = UIColor(red: 0, green: 0, blue: 1, alpha: 1)
            let faded = UIView(), inside = UILabel(); inside.text = "faded"; faded.alpha = 0.3; faded.addSubview(inside)
            inside.frame = CGRect(x: 0, y: 0, width: 80, height: 20)   // its container has no height of its own
            let stack = UIStackView(arrangedSubviews: [wide, long, field, photo, star, faded])
            stack.axis = .vertical
            stack.alignment = .leading
            return stack
        })
        defer { page.close() }
        let facts = page.views()
        func text(_ t: String) -> RenderKit.ViewFact? { facts.first { $0.text == t } }
        #expect(text("wide")?.colors == ["#FF0000*"], "\(facts)")
        #expect(text("big small")?.fonts?.compactMap { $0.split(separator: " ").last } == ["16.0", "12.0"], "\(facts)")
        #expect(text("hint") != nil && text("hint")?.colors != ["#000000"], "\(facts)")
        #expect(facts.first { $0.image == "(unnamed)" }.map { $0.colors == nil } == true, "\(facts)")
        #expect(facts.first { $0.image == "star.fill" }?.colors == ["#0000FF"], "\(facts)")
        #expect(text("faded")?.alpha == 0.3, "\(facts)")
    }

    /// Wrapped text: cut off when its lines do not fit, and Chinese is not one long word.
    @Test func measuresWrappedText() throws {
        func facts(_ text: String, _ size: CGSize) throws -> RenderKit.TextFacts {
            let page = RenderKit.Page("wrap", variant, view: {
                let label = UILabel(), box = UIView()
                label.font = .systemFont(ofSize: 17); label.numberOfLines = 0; label.text = text
                label.frame = CGRect(origin: .zero, size: size); box.addSubview(label)
                return box
            })
            defer { page.close() }
            return try #require(page.tree().elements.first { $0.label == text }?.text)
        }
        let chinese = "这一段中文没有空格所以按词换行而不是一个很长的单词"
        let fits = try facts(chinese, CGSize(width: 120, height: 120))
        #expect(!fits.breaksWord && !fits.truncated && fits.lineThrough == false, "\(fits)")
        #expect(try facts("Three words extraordinarily wrapped", CGSize(width: 130, height: 41)).truncated)
    }

    /// Accessibility reads a cell as one element; the views keep its title and body apart.
    @Test func keepsTheTextsOfOneCellApart() {
        final class Source: NSObject, UITableViewDataSource {
            func tableView(_: UITableView, numberOfRowsInSection _: Int) -> Int { 1 }
            func tableView(_: UITableView, cellForRowAt _: IndexPath) -> UITableViewCell {
                let cell = UITableViewCell(style: .subtitle, reuseIdentifier: nil)
                cell.textLabel?.text = "Title"
                cell.textLabel?.font = .systemFont(ofSize: 16)
                cell.detailTextLabel?.text = "Body"
                cell.detailTextLabel?.font = .systemFont(ofSize: 12)
                return cell
            }
        }
        let source = Source()
        let page = RenderKit.Page("cell", variant, make: {
            let vc = UITableViewController()
            vc.tableView.dataSource = source
            return vc
        })
        defer { page.close() }
        let sizes = Dictionary(uniqueKeysWithValues: page.views().compactMap { f in f.text.map { ($0, f.fonts?.first?.split(separator: " ").last.map(String.init)) } })
        #expect(sizes["Title"] == "16.0" && sizes["Body"] == "12.0", "\(sizes)")
    }

    /// A tap goes in through the accessibility entry point and runs the button's own action.
    @Test func tapsAButtonThroughItsAccessibilityEntry() {
        var taps = 0
        let page = RenderKit.Page("tap", variant, view: {
            let b = UIButton(configuration: .filled(), primaryAction: UIAction(title: "Approve") { _ in taps += 1 })
            b.accessibilityIdentifier = "approve"
            return b
        })
        defer { page.close() }
        let result = page.activate(page.find("approve"), named: "Approve")
        #expect(result.driven, "\(result.reason ?? "")")
        #expect(taps == 1)
        #expect(!page.activate(page.find("missing"), named: "missing").driven)
    }

    /// A change nobody asserted is reported: here the reducer also bumps an unrelated field.
    @Test func reportsAChangeNoAssertionNamed() throws {
        struct S: Encodable { var done = false; var clicks = 0 }
        let clean = try RenderKit.diff(S(), S(done: true))
        let sloppy = try RenderKit.diff(S(), S(done: true, clicks: 1))
        #expect(RenderKit.unasserted(clean, asserted: ["done"]).isEmpty)
        #expect(RenderKit.unasserted(sloppy, asserted: ["done"]).map(\.path) == ["clicks"])
    }
}
