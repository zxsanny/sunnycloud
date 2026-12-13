import Foundation
import MobileBackup
import Security
import os

/// The four Keychain calls the store makes; tests put their own behind it.
public protocol KeychainAccess: Sendable {
    func add(_ attributes: [String: Any]) -> OSStatus
    func update(_ query: [String: Any], _ attributes: [String: Any]) -> OSStatus
    func copy(_ query: [String: Any]) -> (OSStatus, Data?)
    func delete(_ query: [String: Any]) -> OSStatus
}

public struct SystemKeychain: KeychainAccess {
    public init() {}

    public func add(_ attributes: [String: Any]) -> OSStatus {
        SecItemAdd(attributes as CFDictionary, nil)
    }

    public func update(_ query: [String: Any], _ attributes: [String: Any]) -> OSStatus {
        SecItemUpdate(query as CFDictionary, attributes as CFDictionary)
    }

    public func copy(_ query: [String: Any]) -> (OSStatus, Data?) {
        var found: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &found)
        return (status, found as? Data)
    }

    public func delete(_ query: [String: Any]) -> OSStatus {
        SecItemDelete(query as CFDictionary)
    }
}

/// The signed-in session on the iPhone (E-28/c05, AZ-3977): one Keychain item that holds the tokens with the address
/// that issued them, readable after the first unlock, on this device only and never synced, so a backup restored to
/// another phone holds no token (RESTRICT-33). `save` returns only after the Keychain has written the item. An item
/// that cannot be read now, such as before the first unlock, is an error and never "signed out".
///
/// iOS keeps Keychain items when the app is deleted, so a sign-in would outlive it, and a next owner of the phone would
/// back up into that account (D45). `installMarker` is a file in the app's own folder, which goes with the app: while
/// it is missing, the stored item is an earlier install's and is removed before anything else is done with it.
public final class KeychainSessionStore: SessionStore, @unchecked Sendable {
    public static let service = "org.sunnycloud.backup.session"

    private struct Record: Codable {
        let serverUrl: String
        let deviceLabel: String
        let access: String
        let refresh: String
    }

    private let keychain: KeychainAccess
    private let service: String
    /// `nil` once this install is known to be marked, and for a store that keeps no marker.
    private var installMarker: URL?
    private let lock = NSLock()
    private var known: StoredSession?
    private var read = false
    private let log = Logger(subsystem: "org.sunnycloud.backup", category: "session")

    public init(
        keychain: KeychainAccess = SystemKeychain(), service: String = KeychainSessionStore.service,
        installMarker: URL? = nil
    ) {
        self.keychain = keychain
        self.service = service
        self.installMarker = installMarker
    }

    private var item: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: "session",
            kSecAttrSynchronizable as String: false,
        ]
    }

    public func load() throws -> StoredSession? {
        lock.lock()
        defer { lock.unlock() }
        try forgetAnEarlierInstall()
        if read {
            return known
        }
        var query = item
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        let (status, data) = keychain.copy(query)
        switch status {
        case errSecItemNotFound:
            known = nil
        case errSecSuccess:
            known = decode(data)
        default:
            throw failed("read", status)
        }
        read = true
        return known
    }

    public func save(session: StoredSession) throws {
        guard let refresh = session.credential.refresh else {
            log.error("a phone session without a refresh token was not stored")
            throw SessionStoreError.Failed
        }
        let record = Record(
            serverUrl: session.serverUrl, deviceLabel: session.deviceLabel,
            access: session.credential.access, refresh: refresh)
        let data: Data
        do {
            data = try JSONEncoder().encode(record)
        } catch {
            log.error("could not encode the session")
            throw SessionStoreError.Failed
        }
        let attributes: [String: Any] = [
            kSecValueData as String: data,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        lock.lock()
        defer { lock.unlock() }
        try forgetAnEarlierInstall()
        // An update replaces the item in one step: a kill leaves the old pair or the new one.
        var status = keychain.update(item, attributes)
        if status == errSecItemNotFound {
            status = keychain.add(item.merging(attributes) { _, new in new })
        }
        guard status == errSecSuccess else {
            throw failed("write", status)
        }
        known = session
        read = true
    }

    public func clear() throws {
        lock.lock()
        defer { lock.unlock() }
        try forgetAnEarlierInstall()
        try remove()
        known = nil
        read = true
    }

    /// Under `lock`. The marker is written only after the item is gone, so a failure is tried again at the next call.
    private func forgetAnEarlierInstall() throws {
        guard let marker = installMarker else { return }
        if !FileManager.default.fileExists(atPath: marker.path) {
            try remove()
            do {
                try Data().write(to: marker)
            } catch {
                log.error("could not mark this install: \((error as NSError).code, privacy: .public)")
                throw SessionStoreError.Failed
            }
        }
        installMarker = nil
    }

    /// Under `lock`.
    private func remove() throws {
        let status = keychain.delete(item)
        guard status == errSecSuccess || status == errSecItemNotFound else {
            throw failed("remove", status)
        }
    }

    /// `nil` for an item that does not decode (written by another layout): the user signs in again.
    private func decode(_ data: Data?) -> StoredSession? {
        guard let data else {
            log.error("the stored session has no data; a new sign-in is needed")
            return nil
        }
        do {
            let record = try JSONDecoder().decode(Record.self, from: data)
            return StoredSession(
                serverUrl: record.serverUrl, deviceLabel: record.deviceLabel,
                credential: Credential(access: record.access, refresh: record.refresh))
        } catch {
            log.error("the stored session cannot be read; a new sign-in is needed")
            return nil
        }
    }

    /// Only the status number is logged: never a token or an address.
    private func failed(_ what: String, _ status: OSStatus) -> SessionStoreError {
        log.error("could not \(what, privacy: .public) the stored session: OSStatus \(status, privacy: .public)")
        return SessionStoreError.Failed
    }
}
