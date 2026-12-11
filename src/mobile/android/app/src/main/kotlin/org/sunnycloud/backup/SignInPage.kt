package org.sunnycloud.backup

import android.content.Intent
import android.net.Uri
import android.os.Bundle

/**
 * Opens the server's page for the sign-in of an app (16 description, section 5) in the phone's browser. The extra asks
 * for a Custom Tab, which is the same browser in the app's own task: coming back to the app closes it. A browser that
 * does not know it opens an ordinary tab.
 */
fun signInPage(serverUrl: String, request: SignIn.Request): Intent {
    val page = Uri.parse(serverUrl).buildUpon()
        .path("app-sign-in").query(null).fragment(null)
        .appendQueryParameter("client", "android")
        .appendQueryParameter("code_challenge", request.challenge)
        .appendQueryParameter("state", request.state)
        .build()
    return Intent(Intent.ACTION_VIEW, page)
        .addCategory(Intent.CATEGORY_BROWSABLE)
        .putExtras(Bundle().apply { putBinder(CUSTOM_TAB_SESSION, null) })
}

private const val CUSTOM_TAB_SESSION = "android.support.customtabs.extra.SESSION"
