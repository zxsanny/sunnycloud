import MobileBackup

/// When an original that is only in iCloud may be downloaded to be backed up (18 section 1): only when the user
/// turned it on, on an unmetered network and while the phone charges. Asked when a run starts.
public enum ICloudDownload {
    public static func allowed(optIn: Bool, network: NetworkState, charging: Bool) -> Bool {
        optIn && network == .unmetered && charging
    }
}
