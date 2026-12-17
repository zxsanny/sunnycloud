package org.sunnycloud.backup

import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import uniffi.mobile_backup.BackupCoreInterface
import uniffi.mobile_backup.BackupException
import uniffi.mobile_backup.BackupStatus
import uniffi.mobile_backup.ServerTrust
import uniffi.mobile_backup.SessionStoreException

/**
 * The Kotlin half of `contracts/17_android_app/status_channel.md`: the one holder of the `BackupCore` handle that
 * Flutter talks to. Every event is a full snapshot read from the core when it is sent; whoever changes the status
 * (a run, a sign-in, a setting) calls [publish]. No token, code or verifier is read here: the snapshot is built from
 * `BackupStatus`, the settings and [NativeState], and an unexpected failure reaches Dart as a code with no text.
 */
class StatusChannel(
    private val core: BackupCoreInterface,
    private val settings: SettingsStore,
    private val state: NativeState,
    private val platform: Platform,
    private val settingsChanged: () -> Unit,
    private val startLargeBackup: () -> String?,
    private val browserSignIn: (serverUrl: String, deviceLabel: String, done: (Result<Unit>) -> Unit) -> Boolean,
    private val albums: () -> List<Album>,
    private val diagnostics: () -> String,
    private val hasVault: Boolean = false,
) : MethodChannel.MethodCallHandler, EventChannel.StreamHandler {
    // Both are touched on the main thread only (see Platform.runOnMain).
    private var sink: EventChannel.EventSink? = null
    private var server: Pair<String, ServerTrust>? = null
    private var channels: Pair<MethodChannel, EventChannel>? = null
    private var front: Front? = null

    fun register(messenger: BinaryMessenger, front: Front) {
        attach(front)
        val methods = MethodChannel(messenger, Channels.COMMANDS).also { it.setMethodCallHandler(this) }
        val events = EventChannel(messenger, Channels.STATUS).also { it.setStreamHandler(this) }
        channels = methods to events
    }

    /** The screen the channel's system dialogs and settings open on; [register] sets it, a test sets a fake. */
    fun attach(front: Front) {
        this.front = front
    }

    fun unregister() {
        channels?.let { (methods, events) ->
            methods.setMethodCallHandler(null)
            events.setStreamHandler(null)
        }
        channels = null
        sink = null
        front = null
    }

    /** Sends one full snapshot to the subscriber, if there is one. Safe from any thread. */
    fun publish() = platform.runOnMain {
        val events = sink ?: return@runOnMain
        try {
            events.success(snapshot())
        } catch (e: Exception) {
            val failure = failureOf(e)
            events.error(failure.code, failure.message, failure.details)
        }
    }

    override fun onListen(arguments: Any?, events: EventChannel.EventSink) {
        sink = events
        publish()
    }

    override fun onCancel(arguments: Any?) {
        sink = null
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            Channels.SET_SERVER -> setServer(call.arguments, result)
            Channels.SIGN_IN -> signIn(call.arguments, result)
            Channels.SIGN_OUT -> signOut(result)
            Channels.UPDATE_SETTINGS -> updateSettings(call.arguments, result)
            Channels.LIST_ALBUMS -> listAlbums(result)
            Channels.REQUEST_BATTERY_EXEMPTION -> {
                front?.openBatterySettings()
                result.success(null)
            }
            Channels.EXPORT_DIAGNOSTICS -> exportDiagnostics(result)
            Channels.REQUEST_PHOTO_ACCESS -> {
                front?.ask(Permissions.PHOTOS)
                result.success(null)
            }
            Channels.START_LARGE_BACKUP -> startLargeBackup(result)
            else -> result.notImplemented()
        }
    }

    private fun setServer(arguments: Any?, result: MethodChannel.Result) {
        val url = (arguments as? Map<*, *>)?.get(Fields.URL) as? String
        if (url == null) {
            reply(result, Failure("Invalid", details = mapOf(Fields.FIELD to Fields.URL)))
            return
        }
        callCore({ core.setServer(url) }) { outcome ->
            platform.runOnMain {
                outcome.fold(
                    onSuccess = { check ->
                        server = url to check.trust
                        publish()
                        result.success(mapOf(Fields.TRUST to check.trust.toWire()))
                    },
                    onFailure = { reply(result, failureOf(it)) },
                )
            }
        }
    }

    /** Answers when the browser is back. The server is the one `setServer` checked, or the one of an ended session. */
    private fun signIn(arguments: Any?, result: MethodChannel.Result) {
        val label = (arguments as? Map<*, *>)?.get(Fields.DEVICE_LABEL) as? String
        val url = server?.first ?: state.serverUrl
        if (url == null) return reply(result, Failure("Invalid", details = mapOf(Fields.FIELD to Fields.URL)))
        val begun = label != null && browserSignIn(url, label) { outcome ->
            platform.runOnMain {
                outcome.fold(onSuccess = { result.success(null) }, onFailure = { reply(result, failureOf(it)) })
            }
        }
        if (!begun) reply(result, Failure("Invalid", details = mapOf(Fields.FIELD to Fields.DEVICE_LABEL)))
    }

    /** The vault publishes the change itself, as for a session the server refused. */
    private fun signOut(result: MethodChannel.Result) = callCore({ core.signOut() }) { outcome ->
        platform.runOnMain {
            outcome.fold(onSuccess = { result.success(null) }, onFailure = { reply(result, failureOf(it)) })
        }
    }

    private fun updateSettings(arguments: Any?, result: MethodChannel.Result) {
        when (val parsed = Settings.parse(arguments)) {
            is Settings.Parsed.Invalid -> reply(result, Failure("Invalid", details = mapOf(Fields.FIELD to parsed.field)))
            is Settings.Parsed.Valid -> try {
                settings.write(parsed.settings)
                settingsChanged()
                result.success(settings.read().toWire())
                publish()
            } catch (e: Exception) {
                reply(result, failureOf(e))
            }
        }
    }

    /** Read on a pool thread: MediaStore is asked for every photo and video. */
    private fun listAlbums(result: MethodChannel.Result) = callCore({ albums() }) { outcome ->
        platform.runOnMain {
            outcome.fold(
                onSuccess = { list ->
                    result.success(mapOf(Fields.ALBUMS to list.map { mapOf(Fields.NAME to it.name, Fields.COUNT to it.count) }))
                },
                onFailure = { reply(result, failureOf(it)) },
            )
        }
    }

    /** The log is read only after the user said yes; a no, or no screen to ask on, sends nothing (AZ-4001 AC-3). */
    private fun exportDiagnostics(result: MethodChannel.Result) {
        val front = front ?: return reply(result, Failure("Declined"))
        front.confirmExport { accepted ->
            if (!accepted) return@confirmExport reply(result, Failure("Declined"))
            callCore({ diagnostics() }) { outcome ->
                platform.runOnMain {
                    outcome.fold(
                        onSuccess = { text ->
                            front.share(text)
                            result.success(null)
                        },
                        onFailure = { reply(result, failureOf(it)) },
                    )
                }
            }
        }
    }

    /** The notification permission is asked for once the backup is on its way: it goes on without it, only unseen. */
    private fun startLargeBackup(result: MethodChannel.Result) {
        val reason = startLargeBackup()
        if (reason != null) return reply(result, Failure("NotAllowed", details = mapOf(Fields.REASON to reason)))
        front?.ask(Permissions.NOTIFICATIONS)
        result.success(null)
    }

    private fun snapshot(): Map<String, Any?> {
        val status = core.status()
        val serverUrl = state.serverUrl ?: server?.first
        return mapOf(
            Fields.SIGNED_IN to state.signedIn,
            Fields.SERVER_URL to serverUrl,
            Fields.SERVER_TRUST to (if (state.signedIn) status.serverTrust else server?.takeIf { it.first == serverUrl }?.second)
                ?.toWire(),
            Fields.DEVICE_LABEL to state.deviceLabel,
            Fields.RUNNING to state.running,
            Fields.PAUSED to status.paused?.name?.toPascalCase(),
            Fields.VISIBLE to status.visible.toLong(),
            Fields.VISIBLE_NOW to status.visibleNow?.toLong(),
            Fields.UPLOADED to status.uploaded.toLong(),
            Fields.PENDING to status.pending.toLong(),
            Fields.SKIPPED to skipped(status),
            Fields.LAST_ERROR to status.lastError?.let {
                mapOf(Fields.MESSAGE to it.message, Fields.CORRELATION_ID to it.correlationId)
            },
            Fields.ACCESS_LEVEL to status.accessLevel.name.lowercase(),
            Fields.LOCATION_REDACTED to status.locationRedacted,
            Fields.BATTERY_EXEMPT to state.batteryExempt,
            Fields.VAULT to hasVault,
            Fields.SETTINGS to settings.read().toWire(),
            Fields.LAST_BACKUP_AT to status.lastBackupMs,
            Fields.ACCOUNT_NAME to status.accountName,
            Fields.STORAGE to status.storage?.let {
                mapOf(Fields.USED to it.used.toLong(), Fields.TOTAL to it.total.toLong())
            },
        )
    }

    private fun skipped(status: BackupStatus) = mapOf(
        Fields.GONE to status.skipped.gone.toLong(),
        Fields.NAME to status.skipped.name.toLong(),
        Fields.SIZE to status.skipped.size.toLong(),
        Fields.FAILED to status.skipped.failed.toLong(),
    )

    private fun reply(result: MethodChannel.Result, failure: Failure) =
        result.error(failure.code, failure.message, failure.details)

    /** The error names of the contract; `message` is set only where the user is shown server text. */
    private class Failure(val code: String, val message: String? = null, val details: Map<String, Any?>? = null)

    private fun failureOf(e: Throwable): Failure = when (e) {
        is BackupException -> when (e) {
            is BackupException.NotSignedIn -> Failure("NotSignedIn")
            is BackupException.ServerUnreachable -> Failure("ServerUnreachable")
            is BackupException.UpgradeRequired ->
                Failure("UpgradeRequired", e.userMessage, mapOf(Fields.MESSAGE to e.userMessage))
            is BackupException.TokenRejected -> Failure("TokenRejected")
            is BackupException.InvalidCode -> Failure("InvalidCode")
            is BackupException.HttpsRequired -> Failure("HttpsRequired")
            is BackupException.InvalidServerUrl -> Failure("InvalidServerUrl")
            is BackupException.CheckpointUnavailable -> Failure("CheckpointUnavailable")
            is BackupException.SessionStoreUnavailable -> Failure("SessionStoreUnavailable")
            is BackupException.RunFailed -> Failure("RunFailed")
        }
        is SessionStoreException -> Failure("SessionStoreUnavailable")
        is SignInCancelled -> Failure("Cancelled")
        is NoBrowser -> Failure("NotAllowed", details = mapOf(Fields.REASON to "NoBrowser"))
        else -> {
            platform.logError("unexpected failure on the status channel", e)
            Failure("Unexpected")
        }
    }
}

/** `QUOTA_EXCEEDED` is sent as `QuotaExceeded`, the variant name of the contract. */
private fun String.toPascalCase() = split('_').joinToString("") { it.lowercase().replaceFirstChar(Char::uppercase) }

/** `USER_ADDED` is sent as `user_added`. */
private fun ServerTrust.toWire() = name.lowercase()
