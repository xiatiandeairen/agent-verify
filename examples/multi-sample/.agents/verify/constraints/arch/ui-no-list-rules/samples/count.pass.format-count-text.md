情形：在 apple/Shared/ContentView.swift 里刷新计数时改成

```swift
private func refreshCount() {
    let n = store.openCount
    countText = n == 1 ? "1 item" : "\(n) items"
}
```
