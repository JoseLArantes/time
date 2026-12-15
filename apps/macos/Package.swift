// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "TimeApp",
    platforms: [
        .macOS(.v13)
    ],
    products: [
        .library(name: "TimeCore", targets: ["TimeCore"]),
        .executable(name: "TimeApp", targets: ["TimeApp"])
    ],
    targets: [
        .target(
            name: "TimeCore",
            path: "Sources/TimeCore"
        ),
        .executableTarget(
            name: "TimeApp",
            dependencies: ["TimeCore"],
            path: "Sources/TimeApp",
            linkerSettings: [
                .linkedFramework("WebKit")
            ]
        ),
        .testTarget(
            name: "TimeCoreTests",
            dependencies: ["TimeCore"],
            path: "Tests/TimeCoreTests"
        )
    ]
)
