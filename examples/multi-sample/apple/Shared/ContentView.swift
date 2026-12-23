import SwiftUI

struct ContentView: View {
    @StateObject private var store: TodoStore
    @State private var draft = ""
    @State private var openOnly = false
    @State private var countText = "0 items"

    /// The app passes nothing and gets the live store; render tests pass one over a temporary directory.
    @MainActor
    init(store: @autoclosure @escaping @MainActor () -> TodoStore = TodoStore()) {
        _store = StateObject(wrappedValue: store())
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                TextField("New item", text: $draft)
                    .textFieldStyle(.roundedBorder)
                    .accessibilityIdentifier("new_item")
                Button("Add") {
                    store.add(draft)
                    draft = ""
                    refreshCount()
                }
                .accessibilityIdentifier("add")
            }
            HStack {
                Text(countText)
                    .accessibilityIdentifier("count")
                Spacer()
                Toggle("Open only", isOn: $openOnly)
                    .accessibilityIdentifier("open_only")
                Button("Clear done") {
                    store.clearDone()
                    refreshCount()
                }
                .accessibilityIdentifier("clear_done")
            }
            List(store.visibleItems(openOnly: openOnly)) { item in
                HStack {
                    Text(item.title).strikethrough(item.done)
                        .accessibilityIdentifier("item_title")
                    Spacer()
                    Button(item.done ? "Undo" : "Done") {
                        store.toggle(item)
                        refreshCount()
                    }
                    .accessibilityIdentifier("item_toggle")
                    Button("Delete") {
                        store.remove(item)
                        refreshCount()
                    }
                    .accessibilityIdentifier("item_delete")
                }
                .buttonStyle(.borderless)
            }
        }
        .padding()
        .frame(minWidth: 360, minHeight: 400)
        .onAppear { refreshCount() }
    }

    private func refreshCount() {
        countText = "\(store.openCount) items"
    }
}
