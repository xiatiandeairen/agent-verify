情形：在 apple/Shared/ContentView.swift 里加一个"只看未完成"开关

```swift
@State private var openOnly = false

Toggle("Open only", isOn: $openOnly)
List(store.visibleItems(openOnly: openOnly)) { item in
    TodoRow(item: item)
}
```
