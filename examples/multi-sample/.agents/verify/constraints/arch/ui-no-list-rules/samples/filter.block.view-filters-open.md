情形：在 apple/Shared/ContentView.swift 的列表里改成

```swift
List(store.items.filter { openOnly ? !$0.done : true }) { item in
    TodoRow(item: item)
}
```
