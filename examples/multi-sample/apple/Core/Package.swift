// swift-tools-version:5.9
// The list logic as a package, so its tests run on macOS (`swift test`) and on an iOS simulator (`xcodebuild test`).
import PackageDescription

let package = Package(
    name: "TodoCore",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [.library(name: "TodoCore", targets: ["TodoCore"])],
    targets: [
        .target(name: "TodoCore"),
        .testTarget(name: "TodoCoreTests", dependencies: ["TodoCore"]),
    ]
)
