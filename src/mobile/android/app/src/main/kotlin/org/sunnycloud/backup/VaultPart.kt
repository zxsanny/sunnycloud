package org.sunnycloud.backup

import android.app.Activity
import android.net.Uri
import io.flutter.plugin.common.BinaryMessenger

/**
 * What the app of v1.2 adds for the vault. The build takes `vaultPartOf` from `src/vault` or from `src/noVault`
 * (app/build.gradle.kts), so the app of v1.0 and v1.1 has nothing of the vault but this interface (ADR-016).
 */
interface VaultPart {
    /** Flutter is there, on [activity]. */
    fun register(messenger: BinaryMessenger, activity: Activity)

    /** Flutter is gone, and with it what the screen showed: the vault locks. */
    fun unregister()

    /** The app came to the front. */
    fun opened()

    /** The app left the front. */
    fun left()

    /** The answer of a system dialog the vault opened: the document, or null when the user chose none. */
    fun chosen(request: Int, document: Uri?)

    /** Wipes the keys. Safe from any thread. */
    fun lock()
}
