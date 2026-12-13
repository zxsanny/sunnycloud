import BackupHost
import MobileBackup
import XCTest

final class ICloudDownloadTests: XCTestCase {
    func testOnlyOptInWifiAndChargingTogetherAllowADownload() {
        for optIn in [false, true] {
            for network in [NetworkState.offline, .metered, .unmetered] {
                for charging in [false, true] {
                    // Act
                    let allowed = ICloudDownload.allowed(optIn: optIn, network: network, charging: charging)

                    // Assert
                    XCTAssertEqual(
                        allowed, optIn && network == .unmetered && charging, "\(optIn) \(network) \(charging)")
                }
            }
        }
    }
}
