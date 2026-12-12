import MobileBackup

// Printing a session or a credential must not show a token (18 section 9, AZ-3977 AC-5).
extension Credential: CustomStringConvertible, CustomDebugStringConvertible {
    public var description: String { "Credential(redacted)" }
    public var debugDescription: String { description }
}

extension StoredSession: CustomStringConvertible, CustomDebugStringConvertible {
    public var description: String { "StoredSession(redacted)" }
    public var debugDescription: String { description }
}
