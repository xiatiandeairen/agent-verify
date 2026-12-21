情形：在 apple/Shared/ContentView.swift 里加一个输入框状态，添加后清空

```swift
@State private var draft = ""

Button("Add") {
    store.add(draft)
    draft = ""
}
```
