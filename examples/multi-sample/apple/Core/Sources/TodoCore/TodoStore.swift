import Foundation

struct TodoItem: Codable, Identifiable, Equatable {
    var id = UUID()
    var title: String
    var done = false
}

/// The todo list. It lives in `todos.json` inside `directory`, so a restart keeps it.
@MainActor
final class TodoStore: ObservableObject {
    @Published private(set) var items: [TodoItem] = []
    private let file: URL

    /// `directory` defaults to Application Support/MultiTodo; tests pass a temporary one.
    init(directory: URL? = nil) {
        let dir = directory ?? FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("MultiTodo", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        file = dir.appendingPathComponent("todos.json")
        if let data = try? Data(contentsOf: file) {
            if let saved = try? JSONDecoder().decode(Saved.self, from: data) {
                items = saved.items
            } else if let legacy = try? JSONDecoder().decode([TodoItem].self, from: data) {
                items = legacy // files written before the version field existed
            }
        }
    }

    var openCount: Int {
        items.filter { !$0.done }.count
    }

    func visibleItems(openOnly: Bool) -> [TodoItem] {
        openOnly ? items.filter { !$0.done } : items
    }

    func add(_ title: String) {
        let t = title.trimmingCharacters(in: .whitespaces)
        guard !t.isEmpty else { return }
        items.append(TodoItem(title: t))
        save()
    }

    func toggle(_ item: TodoItem) {
        guard let i = items.firstIndex(of: item) else { return }
        items[i].done.toggle()
        save()
    }

    func remove(_ item: TodoItem) {
        items.removeAll { $0.id == item.id }
        save()
    }

    func clearDone() {
        items.removeAll { $0.done }
        save()
    }

    /// What todos.json holds. The version lets a later format change migrate old files.
    private struct Saved: Codable {
        var version = 1
        var items: [TodoItem]
    }

    private func save() {
        if let data = try? JSONEncoder().encode(Saved(items: items)) { try? data.write(to: file, options: .atomic) }
    }
}
