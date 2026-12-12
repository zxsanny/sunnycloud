// swift-tools-version: 5.9
// The shared Rust core for the iOS app (E-28/c03): the generated UniFFI bindings over MobileBackupFFI.xcframework,
// which scripts/ci/ios-build-native.sh builds, and the Swift host callbacks the core calls.
import PackageDescription

let package = Package(
    name: "MobileBackup",
    platforms: [.iOS(.v16)],
    products: [
        .library(name: "MobileBackup", targets: ["MobileBackup"]),
        .library(name: "BackupHost", targets: ["BackupHost"]),
    ],
    targets: [
        .binaryTarget(name: "MobileBackupFFI", path: "Frameworks/MobileBackupFFI.xcframework"),
        .target(
            name: "MobileBackup",
            dependencies: ["MobileBackupFFI"],
            linkerSettings: [.linkedFramework("Security"), .linkedFramework("CoreFoundation")]
        ),
        // The Swift side of the host callbacks (E-28): what the Rust core asks the iPhone for.
        .target(name: "BackupHost", dependencies: ["MobileBackup"]),
        .testTarget(name: "MobileBackupTests", dependencies: ["MobileBackup"]),
        .testTarget(name: "BackupHostTests", dependencies: ["BackupHost"]),
    ]
)
