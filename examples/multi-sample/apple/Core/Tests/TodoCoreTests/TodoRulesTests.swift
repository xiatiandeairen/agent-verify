import XCTest
@testable import TodoCore

/// Unit tests for the list rules in TodoStore.
@MainActor
final class TodoRulesTests: XCTestCase {
    private var dir: URL!
    private var store: TodoStore!

    override func setUp() async throws {
        dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        store = TodoStore(directory: dir)
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: dir)
    }

    private func toggle(_ title: String) {
        store.toggle(store.items.first { $0.title == title }!)
    }

    // R1
    func test_R1_addAppendsOpenItems() {
        store.add("milk")
        store.add("bread")
        XCTAssertEqual(store.items.map(\.title), ["milk", "bread"])
        XCTAssertEqual(store.items.map(\.done), [false, false])
    }

    // R2
    func test_R2_titleIsTrimmed() {
        store.add("  milk  ")
        XCTAssertEqual(store.items.map(\.title), ["milk"])
    }

    // R3
    func test_R3_blankInputIsNotAdded() {
        store.add("milk")
        store.add("")
        store.add("   ")
        XCTAssertEqual(store.items.map(\.title), ["milk"])
    }

    // R4, R5
    func test_R4_R5_doneThenUndo() {
        store.add("milk")
        toggle("milk")
        XCTAssertEqual(store.items.map(\.done), [true])
        toggle("milk")
        XCTAssertEqual(store.items.map(\.done), [false])
    }

    // R6
    func test_R6_openCountSkipsDoneItems() {
        ["a", "b", "c"].forEach(store.add)
        toggle("c")
        XCTAssertEqual(store.openCount, 2)
        toggle("a")
        XCTAssertEqual(store.openCount, 1)
    }

    // R9
    func test_R9_clearDoneKeepsOpenItems() {
        ["a", "b", "c"].forEach(store.add)
        toggle("a")
        toggle("c")
        store.clearDone()
        XCTAssertEqual(store.items.map(\.title), ["b"])
        XCTAssertEqual(store.items.map(\.done), [false])
    }

    // R10
    func test_R10_openOnlyFilter() {
        ["a", "b"].forEach(store.add)
        toggle("b")
        XCTAssertEqual(store.visibleItems(openOnly: true).map(\.title), ["a"])
        XCTAssertEqual(store.visibleItems(openOnly: false).map(\.title), ["a", "b"])
    }
}
