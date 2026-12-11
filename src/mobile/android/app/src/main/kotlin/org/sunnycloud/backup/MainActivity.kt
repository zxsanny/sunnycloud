package org.sunnycloud.backup

import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine

class MainActivity : FlutterActivity() {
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
            asked.names().takeIf { it.isNotEmpty() }?.let { requestPermissions(it, asked.ordinal) }
        }
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        statusChannel.unregister()
        super.cleanUpFlutterEngine(flutterEngine)
    }
}
