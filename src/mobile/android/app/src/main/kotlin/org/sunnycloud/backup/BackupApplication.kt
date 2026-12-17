package org.sunnycloud.backup

import android.app.Activity
import android.app.Application
import android.content.ActivityNotFoundException
import android.net.ConnectivityManager
import android.os.Build
import android.util.Log
import java.io.File
import java.nio.file.Files
import uniffi.mobile_backup.BackupCore
import uniffi.mobile_backup.LogException
import uniffi.mobile_backup.diagnostics
import uniffi.mobile_backup.initLogging
import uniffi.mobile_backup.NetworkPolicy
import uniffi.mobile_backup.NetworkState
import uniffi.mobile_backup.isValidDeviceLabel
import uniffi.mobile_backup.libraryVersion

/**
 * The app runs in one process; the library is loaded and the trust store initialised here, before any request.
 * The process also owns the one `BackupCore` handle (ADR-013) and the status channel that Flutter talks to.
 */
class BackupApplication : Application() {
    val vault: TokenVault by lazy { TokenVault(File(noBackupFilesDir, "session"), changed = ::signedInOrOut) }

    val core: BackupCore by lazy {
        val directory = Files.createDirectories(File(filesDir, "backup").toPath())
        val version = checkNotNull(packageManager.getPackageInfo(packageName, 0).versionName) { "versionName is not set" }
        BackupCore(directory.toString(), version, vault, PhoneTrustStore())
    }

    /** The core's log (17 §9): app storage that is not backed up, at most 96 KB. */
    private val logs: File by lazy { File(noBackupFilesDir, "logs").apply { mkdirs() } }

    val settings: SettingsStore by lazy { SettingsStore(File(filesDir, "settings.properties")) }

    val photos: PhotoSource by lazy { PhotoSource(this, settings) }

    val runner: BackupRunner by lazy { BackupRunner(core, photos, ::networkPolicy, changed = { statusChannel.publish() }) }

    val schedule: BackupSchedule by lazy { BackupSchedule(this, settings, runner) }

    val largeBackup: LargeBackup by lazy { LargeBackup(this) }

    val statusChannel: StatusChannel by lazy {
        val state = AndroidNativeState(this, vault, Build.MODEL.takeIf(::isValidDeviceLabel)) { runner.running }
        StatusChannel(
            core, settings, state, AndroidPlatform(), ::settingsChanged, ::startLargeBackup, ::signIn, photos::albums,
            diagnostics = { diagnostics(logs.toString()) }, hasVault = vaultPart != null,
        )
    }

    /** The encrypted vault, which only the app of v1.2 has. */
    val vaultPart: VaultPart? by lazy { vaultPartOf(this) }

    val browserSignIn: SignIn by lazy { SignIn(core) }

    /** The app's screen while the user sees it: the browser opens on top of it, and coming back closes that. */
    private var front: Activity? = null

    private val signedIn get() = vault.load() != null

    private fun signedInOrOut() {
        if (!signedIn) vaultPart?.lock()
        statusChannel.publish()
    }

    /** The app came to the front, also from the photo permission dialog: new access is backed up at once. A sign-in
     *  whose answer did not come before this has none. */
    fun opened(activity: Activity) {
        front = activity
        browserSignIn.cancel()
        vaultPart?.opened()
        // The user may come back from the battery settings: the snapshot reads the exemption anew.
        statusChannel.publish()
        if (signedIn) schedule.start()
    }

    private fun settingsChanged() {
        if (!signedIn) return
        schedule.settingsChanged()
        largeBackup.settingsChanged()
    }

    /** The user's tap. The reason of a refusal, or null. */
    fun startLargeBackup(): String? = when {
        !signedIn -> "SignedOut"
        !largeBackup.start() -> "NotInFront"
        else -> null
    }

    private fun networkPolicy(): NetworkPolicy {
        val connections = getSystemService(ConnectivityManager::class.java)
        val network = when {
            connections.activeNetwork == null -> NetworkState.OFFLINE
            connections.isActiveNetworkMetered -> NetworkState.METERED
            else -> NetworkState.UNMETERED
        }
        return NetworkPolicy(settings.read().unmeteredOnly, network)
    }

    fun left() {
        vaultPart?.left()
        front = null
    }

    /** Opens the server's sign-in page; [done] gets the outcome once the browser is back. False for a label that
     *  cannot be the phone's folder on the server. */
    fun signIn(serverUrl: String, deviceLabel: String, done: (Result<Unit>) -> Unit): Boolean {
        if (!isValidDeviceLabel(deviceLabel)) return false
        val request = browserSignIn.begin(serverUrl, deviceLabel) { outcome ->
            if (outcome.isSuccess) schedule.start()
            done(outcome)
        }
        try {
            front?.startActivity(signInPage(serverUrl, request)) ?: browserSignIn.cancel()
        } catch (e: ActivityNotFoundException) {
            browserSignIn.cancel(NoBrowser())
        }
        return true
    }

    fun signInReturned(address: String?) {
        if (!browserSignIn.returned(address)) Log.w(TAG, "ignored a sign-in return that answers no attempt")
    }

    override fun onCreate() {
        super.onCreate()
        if (!TlsTrustBridge.nativeInit(this)) {
            Log.e(TAG, "the native TLS trust store could not be initialised; connections will be refused")
        }
        Log.i(TAG, "mobile_backup ${libraryVersion()} loaded")
        try {
            initLogging(logs.toString())
        } catch (e: LogException) {
            Log.e(TAG, "the log file could not be set up: ${e::class.simpleName}")
        }
        schedule.processStarted()
    }

    private companion object {
        const val TAG = "BackupApplication"
    }
}
