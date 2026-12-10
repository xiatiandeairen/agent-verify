import XCTest

/// R7: the list, its order and each item's done state survive an app restart.
///
/// Elements are found by the identifiers shared with Android and the web (`new_item`, `add`,
/// `count`, `item_title`, `item_toggle`); a row is the list cell whose `item_title` has the title.
final class PersistenceUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    func testDoneItemSurvivesRestart() {
        // Fresh titles per run, so data left by earlier runs cannot make this pass.
        let tag = UUID().uuidString.prefix(8)
        let done = "r7-done-\(tag)", open = "r7-open-\(tag)"
        let app = XCUIApplication()
        app.launch()

        let field = app.textFields["new_item"]
        XCTAssertTrue(field.waitForExistence(timeout: 10))
        let openBefore = openCount(app)
        for title in [done, open] {
            field.tap()
            field.typeText(title)
            app.buttons["add"].tap()
            XCTAssertTrue(row(app, title).waitForExistence(timeout: 5), "added item \(title) not in the list")
        }
        XCTAssertEqual(openCount(app), openBefore + 2)
        let toggle = row(app, done).buttons["item_toggle"]
        XCTAssertEqual(toggle.label, "Done")
        toggle.tap()
        XCTAssertEqual(toggle.label, "Undo")
        XCTAssertEqual(row(app, open).buttons["item_toggle"].label, "Done")
        XCTAssertEqual(openCount(app), openBefore + 1)

        app.terminate()
        app.launch()

        let doneAfter = row(app, done)
        let openAfter = row(app, open)
        XCTAssertTrue(doneAfter.waitForExistence(timeout: 10), "done item gone after restart")
        XCTAssertTrue(openAfter.waitForExistence(timeout: 5), "open item gone after restart")
        XCTAssertEqual(doneAfter.buttons["item_toggle"].label, "Undo", "done item no longer done after restart")
        XCTAssertEqual(openAfter.buttons["item_toggle"].label, "Done", "open item became done after restart")
        XCTAssertLessThan(doneAfter.frame.minY, openAfter.frame.minY, "order changed after restart")
        XCTAssertEqual(openCount(app), openBefore + 1)
    }

    /// The list cell whose title element (not the input field) shows `title`.
    private func row(_ app: XCUIApplication, _ title: String) -> XCUIElement {
        app.cells.containing(NSPredicate(format: "identifier == 'item_title' AND label == %@", title)).firstMatch
    }

    /// The number in the "N items" label.
    private func openCount(_ app: XCUIApplication) -> Int {
        let label = app.staticTexts["count"].label
        guard let n = Int(label.split(separator: " ").first ?? "") else {
            XCTFail("count label is not \"N items\": \(label)")
            return -1
        }
        return n
    }
}
