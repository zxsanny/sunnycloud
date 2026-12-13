import Foundation
import MobileBackup
import XCTest

@testable import BackupHost

private final class FakeCore: BackupCoreProtocol, @unchecked Sendable {
    var calls: [String] = []
    var exchanged: (code: String, verifier: String)?

    func setServer(url: String) async throws -> ServerCheck {
        calls.append("setServer")
        if url.hasPrefix("http:") { throw BackupError.HttpsRequired }
        return ServerCheck(trust: .system)
    }

    func exchangeCode(serverUrl: String, code: String, codeVerifier: String, deviceLabel: String) async throws {
        calls.append("exchangeCode")
        exchanged = (code, codeVerifier)
    }

    func cancel() {}
    func refresh() async throws { fatalError("not used") }
    func signOut() async throws { fatalError("not used") }
    func runBackup(ctx: RunContext, source: ForeignAssetSource) async throws -> BackupOutcome {
        fatalError("not used")
    }
    func status() throws -> BackupStatus { fatalError("not used") }
}

private final class FakeBrowser: SignInBrowser, @unchecked Sendable {
    var opened: [URL] = []
    /// Builds the return address from the state of the page.
    var answer: (String) -> String = { "com.zxsanny.drive://auth?code=C1&state=\($0)" }

    func open(_ page: URL, returnScheme: String) async throws -> URL {
        opened.append(page)
        return URL(string: answer(query(page)["state"] ?? ""))!
    }

    func query(_ page: URL) -> [String: String] {
        let items = URLComponents(url: page, resolvingAgainstBaseURL: false)?.queryItems ?? []
        return Dictionary(uniqueKeysWithValues: items.map { ($0.name, $0.value ?? "") })
    }
}

final class BrowserSignInTests: XCTestCase {
    private let core = FakeCore()
    private let browser = FakeBrowser()

    private func signIn(_ address: String = "https://cloud.test:8443") async -> Error? {
        do {
            try await BrowserSignIn(core: core, browser: browser).signIn(serverURL: address, deviceLabel: "iPhone")
            return nil
        } catch {
            return error
        }
    }

    func testTheCodeIsExchangedWithTheVerifierOfTheChallengeThePageGot() async {
        // Act
        let failure = await signIn()

        // Assert
        XCTAssertNil(failure)
        let page = browser.opened[0]
        XCTAssertEqual(page.path, "/app-sign-in")
        XCTAssertEqual(page.port, 8443)
        XCTAssertEqual(browser.query(page)["client"], "ios")
        XCTAssertEqual(core.exchanged?.code, "C1")
        XCTAssertEqual(browser.query(page)["code_challenge"], BrowserSignIn.challenge(of: core.exchanged?.verifier ?? ""))
        XCTAssertNil(browser.query(page)["code_verifier"])
    }

    func testAPlainHttpAddressOpensNoPage() async {
        // Act
        let failure = await signIn("http://cloud.test")

        // Assert
        XCTAssertEqual(failure as? BackupError, .HttpsRequired)
        XCTAssertEqual(browser.opened, [])
        XCTAssertEqual(core.calls, ["setServer"])
    }

    func testAReturnThatIsNotTheAnswerToThisAttemptExchangesNothing() async {
        let cases: [(String, BrowserSignInError)] = [
            ("com.zxsanny.drive://auth?code=C1&state=other", .unexpectedReturn),
            ("com.zxsanny.drive://auth?code=C1", .unexpectedReturn),
            ("com.zxsanny.drive://other?code=C1&state=STATE", .unexpectedReturn),
            ("com.zxsanny.drive://auth?code=a%20b&state=STATE", .unexpectedReturn),
            ("com.zxsanny.drive://auth?code=C1&code=C2&state=STATE", .unexpectedReturn),
            ("com.zxsanny.drive://auth?error=access_denied&state=STATE", .cancelled),
        ]
        for (address, expected) in cases {
            browser.answer = { address.replacingOccurrences(of: "STATE", with: $0) }

            let failure = await signIn()

            XCTAssertEqual(failure as? BrowserSignInError, expected, address)
        }
        XCTAssertNil(core.exchanged)
    }
}
