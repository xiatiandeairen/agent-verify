情形：在 apple/Shared/ContentView.swift 的添加按钮回调里改成

```swift
Button("Add") {
    let title = draft.trimmingCharacters(in: .whitespaces)
    guard !title.isEmpty else { return }
    store.add(title)
    draft = ""
}
```
