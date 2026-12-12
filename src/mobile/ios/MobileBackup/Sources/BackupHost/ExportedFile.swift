import Foundation
import MobileBackup

/// An exported resource as the core reads it. The file is unlinked as soon as it is open, so its space is freed when
/// the core drops it, also after a crash.
final class ExportedFile: ForeignFileSource, @unchecked Sendable {
    private let handle: FileHandle
    private let mtimeNs: Int64

    init(taking url: URL, mtimeMs: Int64) throws {
        handle = try FileHandle(forReadingFrom: url)
        try FileManager.default.removeItem(at: url)
        mtimeNs = mtimeMs * 1_000_000
    }

    func len() throws -> UInt64 {
        var info = stat()
        guard fstat(handle.fileDescriptor, &info) == 0 else { throw HostError.Failed }
        return UInt64(info.st_size)
    }

    func identity() throws -> FileIdentity {
        FileIdentity(size: try len(), mtimeNs: mtimeNs)
    }

    func readAt(offset: UInt64, len: UInt32) throws -> Data {
        var bytes = Data(count: Int(len))
        var filled = 0
        while filled < Int(len) {
            let read = bytes.withUnsafeMutableBytes { buffer in
                pread(handle.fileDescriptor, buffer.baseAddress! + filled, Int(len) - filled, off_t(offset) + off_t(filled))
            }
            if read < 0 { throw HostError.Failed }
            if read == 0 { break }
            filled += read
        }
        return bytes.prefix(filled)
    }
}
