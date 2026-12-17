package org.sunnycloud.backup

import android.app.AlertDialog
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import uniffi.mobile_backup.AccessLevel

class MainActivity : FlutterActivity(), Front {
    /** Before the request in progress, Android wanted the photo access explained: it had been refused once. */
    private var refusedOnce = false

    private val statusChannel get() = (application as BackupApplication).statusChannel

    private val vaultPart get() = (application as BackupApplication).vaultPart

    override fun onResume() {
        super.onResume()
        (application as BackupApplication).opened(this)
    }

    override fun onPause() {
        (application as BackupApplication).left()
        super.onPause()
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        statusChannel.register(flutterEngine.dartExecutor.binaryMessenger, this)
        vaultPart?.register(flutterEngine.dartExecutor.binaryMessenger, this)
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        vaultPart?.chosen(requestCode, data?.data?.takeIf { resultCode == RESULT_OK })
    }

    override fun ask(permissions: Permissions) {
        refusedOnce = permissions.names().any(::shouldShowRequestPermissionRationale)
        permissions.names().takeIf { it.isNotEmpty() }?.let { requestPermissions(it, permissions.ordinal) }
    }

    override fun openBatterySettings() {
        startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
    }

    override fun confirmExport(answer: (Boolean) -> Unit) {
        AlertDialog.Builder(this)
            .setTitle("Share diagnostics?")
            .setMessage(
                "The app's log goes to the app you choose next. It holds times, counts and error codes: no photo " +
                    "names, no photos and no passwords.",
            )
            .setPositiveButton("Share") { _, _ -> answer(true) }
            .setNegativeButton("Cancel") { _, _ -> answer(false) }
            .setOnCancelListener { answer(false) }
            .show()
    }

    override fun share(text: String) {
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_SUBJECT, "sunnycloud diagnostics")
            .putExtra(Intent.EXTRA_TEXT, text)
        startActivity(Intent.createChooser(send, "Share diagnostics"))
    }

    /** After two refusals Android answers for the user and shows no dialog any more: only the system settings can
     *  give the access then. */
    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode != Permissions.PHOTOS.ordinal || grantResults.isEmpty()) return
        val refusedNow = permissions.any(::shouldShowRequestPermissionRationale)
        if (PhotoAccess(this).level() != AccessLevel.DENIED || refusedOnce || refusedNow) return
        startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        vaultPart?.unregister()
        statusChannel.unregister()
        super.cleanUpFlutterEngine(flutterEngine)
    }
}
