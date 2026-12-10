package org.sunnycloud.backup

import android.app.Activity
import android.content.Intent
import android.os.Bundle

/**
 * Where the browser comes back to after a sign-in. It shows nothing: it hands the address to [SignIn], forgets it and
 * brings the app to the front. Flutter never sees the address.
 */
class AuthReturn : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val address = intent.dataString
        intent.data = null
        (application as BackupApplication).signInReturned(address)
        startActivity(
            Intent(this, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
        )
        finish()
    }
}
