package org.sunnycloud.backup

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/** The tap on "Start large backup" for the phone tests: a test step would end the app, and with it the backup. */
class LargeBackupTap : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        resultData = (context.applicationContext as BackupApplication).startLargeBackup() ?: "started"
    }
}
