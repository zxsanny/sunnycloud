package org.sunnycloud.backup

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log

/** The tap on "Sign in" for the phone tests, until the screen exists (AZ-3999). The log names the kind of the end. */
class SignInTap : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as BackupApplication
        app.signIn(intent.getStringExtra("server")!!, "Pixel 9") { outcome ->
            Log.i("SignInTap", outcome.fold({ "signed in" }, { it.javaClass.simpleName }))
        }
    }
}
