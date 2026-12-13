import AuthenticationServices
import CryptoKit
import Foundation
import MobileBackup
import Security

/// Shows the server's sign-in page and gives back the address it returned to the app with.
public protocol SignInBrowser: Sendable {
    func open(_ page: URL, returnScheme: String) async throws -> URL
}

public enum BrowserSignInError: Error, Equatable {
    /// The user gave up, or a provider refused.
    case cancelled
    /// The return address is not the answer to this attempt.
    case unexpectedReturn
    case browserUnavailable
}

/// The phone's half of the browser sign-in (decisions D31 and D32), as the Android app does it: the secrets of one
/// attempt, and the check of what comes back. Nothing of the attempt is kept once `signIn` returns.
public struct BrowserSignIn: Sendable {
    static let returnScheme = "com.zxsanny.drive"
    private static let returnHost = "auth"

    private let core: any BackupCoreProtocol
    private let browser: any SignInBrowser

    public init(core: any BackupCoreProtocol, browser: any SignInBrowser) {
        self.core = core
        self.browser = browser
    }

    /// Refuses an address that is not HTTPS before anything is sent (AC-54), then signs in through the browser.
    public func signIn(serverURL: String, deviceLabel: String) async throws {
        _ = try await core.setServer(url: serverURL)
        let state = try Self.secret()
        let verifier = try Self.secret()
        let page = try Self.page(serverURL, challenge: Self.challenge(of: verifier), state: state)
        let returned = try await browser.open(page, returnScheme: Self.returnScheme)
        let code = try Self.code(in: returned, state: state)
        try await core.exchangeCode(
            serverUrl: serverURL, code: code, codeVerifier: verifier, deviceLabel: deviceLabel
        )
    }

    static func page(_ serverURL: String, challenge: String, state: String) throws -> URL {
        guard var parts = URLComponents(string: serverURL), parts.scheme?.lowercased() == "https" else {
            throw BackupError.HttpsRequired
        }
        parts.path = "/app-sign-in"
        parts.fragment = nil
        parts.queryItems = [
            URLQueryItem(name: "client", value: "ios"),
            URLQueryItem(name: "code_challenge", value: challenge),
            URLQueryItem(name: "state", value: state),
        ]
        guard let url = parts.url else { throw BackupError.InvalidServerUrl }
        return url
    }

    /// Any app or page can open the return address, so only the one carrying this attempt's `state` counts.
    static func code(in address: URL, state: String) throws -> String {
        guard let parts = URLComponents(url: address, resolvingAgainstBaseURL: false),
            parts.scheme == returnScheme, parts.host == returnHost, parts.path.isEmpty
        else { throw BrowserSignInError.unexpectedReturn }
        func only(_ name: String) -> String? {
            let found = (parts.queryItems ?? []).filter { $0.name == name }
            return found.count == 1 ? found[0].value : nil
        }
        guard let returnedState = only("state"), returnedState == state else {
            throw BrowserSignInError.unexpectedReturn
        }
        if only("error") != nil && only("code") == nil { throw BrowserSignInError.cancelled }
        guard let code = only("code"), code.range(of: "^[A-Za-z0-9._~-]{1,256}$", options: .regularExpression) != nil
        else { throw BrowserSignInError.unexpectedReturn }
        return code
    }

    static func challenge(of verifier: String) -> String {
        base64URL(Data(SHA256.hash(data: Data(verifier.utf8))))
    }

    private static func secret() throws -> String {
        var bytes = [UInt8](repeating: 0, count: 32)
        guard SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes) == errSecSuccess else {
            throw BrowserSignInError.browserUnavailable
        }
        return base64URL(Data(bytes))
    }

    private static func base64URL(_ data: Data) -> String {
        data.base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }
}

/// `ASWebAuthenticationSession` as the browser. Only a device or a hosted test can check it.
@MainActor
public final class SystemBrowser: NSObject, SignInBrowser, ASWebAuthenticationPresentationContextProviding {
    private let anchor: ASPresentationAnchor
    private var session: ASWebAuthenticationSession?

    public init(anchor: ASPresentationAnchor) {
        self.anchor = anchor
    }

    public func open(_ page: URL, returnScheme: String) async throws -> URL {
        defer { session = nil }
        return try await withCheckedThrowingContinuation { continuation in
            let session = ASWebAuthenticationSession(url: page, callbackURLScheme: returnScheme) { address, error in
                if let address {
                    continuation.resume(returning: address)
                } else if (error as? ASWebAuthenticationSessionError)?.code == .canceledLogin {
                    continuation.resume(throwing: BrowserSignInError.cancelled)
                } else {
                    continuation.resume(throwing: BrowserSignInError.browserUnavailable)
                }
            }
            session.presentationContextProvider = self
            self.session = session
            if !session.start() {
                continuation.resume(throwing: BrowserSignInError.browserUnavailable)
            }
        }
    }

    public nonisolated func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        MainActor.assumeIsolated { anchor }
    }
}
