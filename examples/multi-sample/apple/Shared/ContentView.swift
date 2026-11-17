import SwiftUI

struct ContentView: View {
    @StateObject private var store = TodoStore()
    @State private var draft = ""
    @State private var openOnly = false
    @State private var countText = "0 items"

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                TextField("New item", text: $draft)
                    .textFieldStyle(.roundedBorder)
                    .accessibilityIdentifier("new-item")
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
                    .accessibilityIdentifier("open-only")
                Button("Clear done") {
                    store.clearDone()
                    refreshCount()
                }
                .accessibilityIdentifier("clear-done")
            }
            List(store.visibleItems(openOnly: openOnly)) { item in
                HStack {
                    Text(item.title).strikethrough(item.done)
                    Spacer()
                    Button(item.done ? "Undo" : "Done") {
                        store.toggle(item)
                        refreshCount()
                    }
                    .accessibilityIdentifier("done-\(item.title)")
                    Button("Delete") {
                        store.remove(item)
                        refreshCount()
                    }
                    .accessibilityIdentifier("delete-\(item.title)")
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
