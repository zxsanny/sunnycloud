package org.sunnycloud.backup

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.WindowManager
import android.webkit.MimeTypeMap
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodChannel
import java.io.File
import uniffi.mobile_vault.PhoneVault
import uniffi.sync_core.ForeignDownloadSink
import uniffi.vault_core.generatePassphrase

/** The app of v1.2. */
fun vaultPartOf(app: BackupApplication): VaultPart? = AndroidVault(app)

/**
 * The vault of the app beside its one `BackupCore`: Android's dialogs for files, and the moments at which the vault
 * locks without being asked (approved 2026-12-17: the screen is closed, five minutes away from the app, a sign-out).
 */
private class AndroidVault(app: BackupApplication) : VaultPart, VaultFront {
    private val platform = AndroidPlatform()
    private val channel = VaultChannel(
        PhoneVault(app.core, File(app.noBackupFilesDir, "vault").path), platform, this, ::generatePassphrase,
    )
    private val away = AwayLock(FIVE_MINUTES, SystemClock::elapsedRealtime, MainTimer(), channel::lock)
    private var activity: Activity? = null
    private var channels: Pair<MethodChannel, EventChannel>? = null

    /** What waits for the dialog that is open, if one is. */
    private var waiting: ((Uri?) -> Unit)? = null

    override fun register(messenger: BinaryMessenger, activity: Activity) {
        this.activity = activity
        val methods = MethodChannel(messenger, VaultCommands.CHANNEL).also { it.setMethodCallHandler(channel) }
        val events = EventChannel(messenger, VaultCommands.STATUS).also { it.setStreamHandler(channel) }
        channels = methods to events
    }

    override fun unregister() {
        channel.lock()
        securesScreen(false)
        answerDialog(null)
        channels?.let { (methods, events) ->
            methods.setMethodCallHandler(null)
            events.setStreamHandler(null)
        }
        channels = null
        activity = null
    }

    override fun opened() = away.opened()

    override fun left() = away.left()

    override fun lock() = channel.lock()

    override fun chosen(request: Int, document: Uri?) {
        if (request == REQUEST) answerDialog(document)
    }

    override fun pickFile(answer: (PickedFile?) -> Unit) {
        val pick = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(ANY_TYPE)
        ask(pick) { document ->
            val resolver = activity?.contentResolver
            if (document == null || resolver == null) return@ask answer(null)
            callCore({ resolver.pickedFile(document) }) { picked -> platform.runOnMain { answer(picked.getOrThrow()) } }
        }
    }

    override fun chooseTarget(name: String, answer: (ForeignDownloadSink?) -> Unit) {
        val extension = name.substringAfterLast('.', "").lowercase()
        val type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension) ?: "application/octet-stream"
        val create = Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(type)
            .putExtra(Intent.EXTRA_TITLE, name)
        ask(create) { document -> answer(document?.let { uri -> activity?.let { DocumentTarget(it.contentResolver, uri) } }) }
    }

    override fun securesScreen(secure: Boolean) {
        val window = activity?.window ?: return
        if (secure) {
            window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
    }

    private fun ask(dialog: Intent, answer: (Uri?) -> Unit) {
        answerDialog(null)
        waiting = answer
        try {
            activity?.startActivityForResult(dialog, REQUEST) ?: answerDialog(null)
        } catch (e: ActivityNotFoundException) {
            answerDialog(null)
        }
    }

    private fun answerDialog(document: Uri?) {
        val answer = waiting ?: return
        waiting = null
        answer(document)
    }

    private class MainTimer : AwayLock.Timer {
        private val handler = Handler(Looper.getMainLooper())

        override fun start(millis: Long, then: () -> Unit) {
            stop()
            handler.postDelayed(then, millis)
        }

        override fun stop() = handler.removeCallbacksAndMessages(null)
    }

    private companion object {
        const val FIVE_MINUTES = 5 * 60 * 1000L
        const val ANY_TYPE = "*/*"

        /** Beside the ordinals of [Permissions], which are the app's other requests. */
        const val REQUEST = 100
    }
}
