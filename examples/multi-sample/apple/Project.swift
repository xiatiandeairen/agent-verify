import ProjectDescription

// Same layout as project.yml: both apps compile Shared and Core/Sources/TodoCore directly
// (buildable folders = Xcode synchronized folders, like XcodeGen's syncedFolder).
let appSources: [BuildableFolder] = ["Shared", "Core/Sources/TodoCore"]

let project = Project(
    name: "MultiTodo",
    options: .options(disableBundleAccessors: true, disableSynthesizedResourceAccessors: true),
    targets: [
        .target(
            name: "MultiTodo-iOS", destinations: [.iPhone, .iPad], product: .app,
            productName: "MultiTodo", bundleId: "dev.agentverify.MultiTodo",
            deploymentTargets: .iOS("17.0"), infoPlist: nil,
            buildableFolders: appSources,
            settings: .settings(base: [
                "GENERATE_INFOPLIST_FILE": "YES",
                "INFOPLIST_KEY_UILaunchScreen_Generation": "YES",
                "CODE_SIGNING_ALLOWED": "NO",
            ])
        ),
        .target(
            name: "MultiTodo-macOS", destinations: [.mac], product: .app,
            productName: "MultiTodo", bundleId: "dev.agentverify.MultiTodoMac",
            deploymentTargets: .macOS("14.0"), infoPlist: nil,
            buildableFolders: appSources,
            settings: .settings(base: [
                "GENERATE_INFOPLIST_FILE": "YES",
                "CODE_SIGN_STYLE": "Manual",
                "CODE_SIGN_IDENTITY": "-",
                "ENABLE_HARDENED_RUNTIME": "NO",
            ])
        ),
        .target(
            name: "MultiTodo-iOSUITests", destinations: [.iPhone, .iPad], product: .uiTests,
            bundleId: "dev.agentverify.MultiTodo.uitests",
            deploymentTargets: .iOS("17.0"), infoPlist: nil,
            buildableFolders: ["UITests"],
            dependencies: [.target(name: "MultiTodo-iOS")],
            settings: .settings(base: [
                "GENERATE_INFOPLIST_FILE": "YES",
                "CODE_SIGNING_ALLOWED": "NO",
            ])
        ),
        // Render tests: unit tests hosted in the app, rendering its views offline (RenderKit).
        .target(
            name: "MultiTodo-iOSRenderTests", destinations: [.iPhone, .iPad], product: .unitTests,
            bundleId: "dev.agentverify.MultiTodo.rendertests",
            deploymentTargets: .iOS("17.0"), infoPlist: nil,
            buildableFolders: ["RenderTests"],
            dependencies: [.target(name: "MultiTodo-iOS")],
            settings: .settings(base: [
                "GENERATE_INFOPLIST_FILE": "YES",
                "CODE_SIGNING_ALLOWED": "NO",
            ])
        ),
    ]
)
