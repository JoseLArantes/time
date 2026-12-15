// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "TimeApp",
    platforms: [
        .macOS(.v13)
    ],
    products: [
        .executable(name: "TimeApp", targets: ["TimeApp"])
    ],
    targets: [
        .executableTarget(
            name: "TimeApp",
            path: "Sources/TimeApp",
            linkerSettings: [
                .linkedFramework("WebKit")
            ]
        )
    ]
)
