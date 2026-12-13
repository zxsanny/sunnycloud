import Foundation
import MobileBackup
import Security

/// The iPhone's verdict on a server's certificate. iOS does not tell an app whether the authority was added by the
/// user, so every accepted chain counts as `system` and the "certificate added on this phone" warning never shows.
public final class SystemTrustStore: TrustStore {
    public init() {}

    public func trustOf(host: String, chain: [Data]) throws -> ServerTrust {
        let certificates = chain.compactMap { SecCertificateCreateWithData(nil, $0 as CFData) }
        var trust: SecTrust?
        guard !certificates.isEmpty, certificates.count == chain.count,
            SecTrustCreateWithCertificates(
                certificates as CFArray, SecPolicyCreateSSL(true, host as CFString), &trust) == errSecSuccess,
            let trust, SecTrustEvaluateWithError(trust, nil)
        else { throw TrustError.NotTrusted }
        return .system
    }
}
