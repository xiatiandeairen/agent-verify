// Render tests for the todo list (constraints ui/row-done-look and ui/row-done-intent).
// The page gets its list through ContentView(store:), over a temporary directory, so nothing
// the app saved on this simulator leaks in.
import Foundation
import Testing
import UIKit
@testable import MultiTodo

@MainActor
enum Fixture {
    /// milk (open), eggs (open), and one long title, in a fresh directory.
    static func store(milkDone: Bool = false) -> TodoStore {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("render-\(UUID().uuidString)")
        let store = TodoStore(directory: dir)
        store.add("milk")
        store.add("eggs")
        store.add("Call the plumber about the kitchen sink before Friday")
        if milkDone, let milk = store.items.first(where: { $0.title == "milk" }) { store.toggle(milk) }
        return store
    }

    /// What the page shows, as plain data: the diff of two of these is the state change.
    struct State: Encodable {
        var items: [Item]
        struct Item: Encodable { var title: String; var done: Bool }
    }

    static func state(_ store: TodoStore) -> State {
        State(items: store.items.map { .init(title: $0.title, done: $0.done) })
    }
}

@MainActor
@Suite(.serialized)
struct TodoRenderTests {
    init() { RenderKit.enableAccessibility() }

    /// R4 look, offline: the list with milk done, light and dark. Each is rendered twice from
    /// scratch; the trees must agree, or the facts can't be trusted.
    @Test func listRendersLightAndDark() throws {
        for v in RenderKit.standardVariants.prefix(2) {
            let first = RenderKit.Page("list", v, swiftUI: { ContentView(store: Fixture.store(milkDone: true)) })
            let tree = try first.write()
            first.close()
            let second = RenderKit.Page("list", v, swiftUI: { ContentView(store: Fixture.store(milkDone: true)) })
            let again = second.tree()
            second.close()
            #expect(tree.renderable, "\(v.name): \(tree.reason ?? "")")
            #expect(tree == again, "\(v.name): two renders of the same code differ")
            let milk = tree.elements.first { $0.id == "item_title" && $0.label == "milk" }
            #expect(milk?.text?.contrast != nil, "\(v.name): no measured text facts for milk")
        }
    }

    /// R4 intent: Done on an open milk marks it done, keeps it where it was, and turns the
    /// button into Undo. Exhaustive: the only state change is milk's done flag.
    @Test func doneMarksTheRowAndKeepsIt() throws {
        let store = Fixture.store()
        let page = RenderKit.Page("list", RenderKit.standardVariants[0], swiftUI: { ContentView(store: store) })
        defer { page.close() }
        let before = Fixture.state(store)
        let result = page.activate(page.find("item_toggle", rowOf: "milk"), named: "Done on milk")
        // Wait for any state change, not for the expected one: a Done wired to delete or move
        // changes the state too and must fail as a wrong interaction, not as a timeout.
        let changed = page.waitUntil { (try? RenderKit.diff(before, Fixture.state(store)))?.isEmpty == false }
        let changes = try RenderKit.diff(before, Fixture.state(store))
        let rec = try page.record("done-milk", target: "item_toggle on milk", result, changes: changes,
                                  asserted: ["items[0].done"])
        try page.write(suffix: ".after-done-milk")

        // The two markers tell check.sh these are not a broken R4: it reports them as errors.
        guard result.driven else {
            Issue.record("RENDER-NOT-DRIVEN: \(result.reason ?? "")")
            return
        }
        guard changed else {
            Issue.record("RENDER-TIMEOUT: no state change after Done on milk")
            return
        }
        #expect(store.items.map(\.title) == before.items.map(\.title), "rows moved or went away")
        #expect(store.items.first?.title == "milk" && store.items.first?.done == true)
        let toggle = page.find("item_toggle", rowOf: "milk")
        #expect(toggle?.accessibilityLabel == "Undo")
        #expect(rec.unasserted.isEmpty, "state changed beyond the asserted: \(rec.unasserted)")
    }
}
