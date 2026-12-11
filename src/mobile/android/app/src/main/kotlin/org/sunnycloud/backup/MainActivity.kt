package org.sunnycloud.backup

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import uniffi.mobile_backup.AccessLevel

class MainActivity : FlutterActivity() {
    /** Before the request in progress, Android wanted the photo access explained: it had been refused once. */
    private var refusedOnce = false

    private val statusChannel get() = (application as BackupApplication).statusChannel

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
        statusChannel.register(flutterEngine.dartExecutor.binaryMessenger) { asked ->
            refusedOnce = asked.names().any(::shouldShowRequestPermissionRationale)
            asked.names().takeIf { it.isNotEmpty() }?.let { requestPermissions(it, asked.ordinal) }
        }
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
        statusChannel.unregister()
        super.cleanUpFlutterEngine(flutterEngine)
    }
}
