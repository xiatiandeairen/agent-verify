import XCTest
@testable import TodoCore

/// Unit tests. Each guards one row of cases.md; the row's id is in the comment and the name.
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

    // CASE-TODO-1
    func test_CASE_TODO_1_addAppendsOpenItems() {
        store.add("milk")
        store.add("bread")
        XCTAssertEqual(store.items.map(\.title), ["milk", "bread"])
        XCTAssertEqual(store.items.map(\.done), [false, false])
    }

    // CASE-TODO-2
    func test_CASE_TODO_2_titleIsTrimmed() {
        store.add("  milk  ")
        XCTAssertEqual(store.items.map(\.title), ["milk"])
    }

    // CASE-TODO-3
    func test_CASE_TODO_3_blankInputIsNotAdded() {
        store.add("milk")
        store.add("")
        store.add("   ")
        XCTAssertEqual(store.items.map(\.title), ["milk"])
    }

    // CASE-TODO-4
    func test_CASE_TODO_4_doneThenUndo() {
        store.add("milk")
        toggle("milk")
        XCTAssertEqual(store.items.map(\.done), [true])
        toggle("milk")
        XCTAssertEqual(store.items.map(\.done), [false])
    }

    // CASE-TODO-5
    func test_CASE_TODO_5_openCountSkipsDoneItems() {
        ["a", "b", "c"].forEach(store.add)
        toggle("c")
        XCTAssertEqual(store.openCount, 2)
        toggle("a")
        XCTAssertEqual(store.openCount, 1)
    }

    // CASE-TODO-8
    func test_CASE_TODO_8_clearDoneKeepsOpenItems() {
        ["a", "b", "c"].forEach(store.add)
        toggle("a")
        toggle("c")
        store.clearDone()
        XCTAssertEqual(store.items.map(\.title), ["b"])
        XCTAssertEqual(store.items.map(\.done), [false])
    }

    // CASE-TODO-9
    func test_CASE_TODO_9_openOnlyFilter() {
        ["a", "b"].forEach(store.add)
        toggle("b")
        XCTAssertEqual(store.visibleItems(openOnly: true).map(\.title), ["a"])
        XCTAssertEqual(store.visibleItems(openOnly: false).map(\.title), ["a", "b"])
    }
}
