// The vault through the generated Swift bindings (AZ-4014 AC-4), run only on the owner Mac
// (vault-core/ci/vault-core-ci.sh swift); compiled into the same module as the generated vault_core.swift. The same
// cases as tests/uniffi/kotlin/Vault.kt, shortened: the library is the same, only the bindings differ.
import Foundation

let passphrase = "correct horse battery staple wagon"
let limit: UInt64 = 104_857_600
let chunk = 1 << 20

func refused(_ what: String, _ expected: VaultError, _ call: () throws -> Void) {
    do {
        try call()
    } catch let error as VaultError {
        guard error == expected else { fatalError("\(what): \(expected) expected, got \(error)") }
        return
    } catch {
        fatalError("\(what): \(expected) expected, got \(error)")
    }
    fatalError("\(what): \(expected) expected, got a result")
}

/// Passes `input` through `stream` in chunks and finishes it.
func pass(_ stream: FileStream, _ input: Data) throws -> Data {
    let size = Int(stream.chunkSize())
    var output = Data()
    var from = 0
    repeat {
        let to = min(from + size, input.count)
        output += try stream.nextChunk(chunk: input.subdata(in: from..<to))
        from = to
    } while from < input.count
    try stream.finish()
    return output
}

let created = try createVault(passphrase: passphrase, name: "Papers")
let other = try createVault(passphrase: passphrase, name: "")
let known = try created.vault.known()
let vault = try unlock(headerBytes: created.headerBytes, passphrase: passphrase, known: known)

for size in [0, 1, chunk - 1, chunk, chunk + 1, 2 * chunk] {
    let content = Data((0..<size).map { UInt8(truncatingIfNeeded: $0 * 31 + size) })
    let id = try newFileId()
    let stream = try vault.beginEncrypt(fileId: id, plaintextLen: UInt64(size), maxFileBytes: limit)
    let sealed = try pass(stream, content)
    let opened = try pass(try vault.beginDecrypt(fileId: id, envelope: stream.envelope()), sealed)
    guard opened == content else { fatalError("\(size) bytes did not come back") }
    refused("a file of another vault", .WrappedKeyRejected) {
        _ = try other.vault.beginDecrypt(fileId: id, envelope: stream.envelope())
    }
}

let id = try newFileId()
let file = try vault.openName(listed: try vault.sealFileName(name: "Звіт.pdf", fileId: id), kind: .file)
guard file.name == "Звіт.pdf", file.fileId != nil else { fatalError("file name: \(file)") }
refused("another vault with the same passphrase", .NotTheKnownVault) {
    _ = try unlock(headerBytes: other.headerBytes, passphrase: passphrase, known: known)
}
vault.lock()
refused("a locked vault", .Closed) { _ = try vault.name() }
print("[vault-uniffi-swift] PASS: files, names, the known vault, lock")
