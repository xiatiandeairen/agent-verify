情形：在 apple/Shared/ContentView.swift 里刷新计数时改成

```swift
private func refreshCount() {
    countText = "\(store.items.filter { !$0.done }.count) items"
}
```
