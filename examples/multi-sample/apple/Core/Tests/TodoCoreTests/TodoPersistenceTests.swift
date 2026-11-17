import XCTest
@testable import TodoCore

/// Integration tests: a second store reads the same directory, as a restart would.
@MainActor
final class TodoPersistenceTests: XCTestCase {
    private var dir: URL!

    override func setUp() async throws {
        dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: dir)
    }

    // CASE-TODO-6
    func test_CASE_TODO_6_listAndDoneStateSurviveRestart() {
        let store = TodoStore(directory: dir)
        ["a", "b", "c"].forEach(store.add)
        store.toggle(store.items[1])
        let restarted = TodoStore(directory: dir)
        XCTAssertEqual(restarted.items.map(\.title), ["a", "b", "c"])
        XCTAssertEqual(restarted.items.map(\.done), [false, true, false])
    }

    // CASE-TODO-7
    func test_CASE_TODO_7_deletedItemStaysGoneAfterRestart() {
        let store = TodoStore(directory: dir)
        ["a", "b"].forEach(store.add)
        store.remove(store.items[0])
        let restarted = TodoStore(directory: dir)
        XCTAssertEqual(restarted.items.map(\.title), ["b"])
    }
}
