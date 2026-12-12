// swift-tools-version: 5.9
// The shared Rust core for the iOS app (E-28/c03): the generated UniFFI bindings over MobileBackupFFI.xcframework,
// which scripts/ci/ios-build-native.sh builds.
import PackageDescription

let package = Package(
    name: "MobileBackup",
    platforms: [.iOS(.v16)],
    products: [.library(name: "MobileBackup", targets: ["MobileBackup"])],
    targets: [
        .binaryTarget(name: "MobileBackupFFI", path: "Frameworks/MobileBackupFFI.xcframework"),
        .target(
            name: "MobileBackup",
            dependencies: ["MobileBackupFFI"],
            linkerSettings: [.linkedFramework("Security"), .linkedFramework("CoreFoundation")]
        ),
        .testTarget(name: "MobileBackupTests", dependencies: ["MobileBackup"]),
    ]
)
