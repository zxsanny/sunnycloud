package org.sunnycloud.backup

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.util.Log

/** What the status channel needs from Android that a JVM test cannot have. */
interface Platform {
    /** Runs `block` on the main thread, at once when already there; Flutter's channels are main-thread only. */
    fun runOnMain(block: () -> Unit)

    fun logError(message: String, cause: Throwable)
}

/**
 * The native state that is not in the checkpoint: the token vault answers the first three, [BackupRunner]
 * `running`. It never carries a token.
 */
interface NativeState {
    val signedIn: Boolean

    /** The phone's folder on the server; while signed out the name a sign-in would give it, or null without one. */
    val deviceLabel: String?

    /** The server of the session; null when signed out. */
    val serverUrl: String?
    val running: Boolean
    val batteryExempt: Boolean
}

class AndroidPlatform : Platform {
    private val main = Handler(Looper.getMainLooper())

    override fun runOnMain(block: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) block() else main.post(block)
    }

    override fun logError(message: String, cause: Throwable) {
        Log.e(TAG, message, cause)
    }

    private companion object {
        const val TAG = "StatusChannel"
    }
}

class AndroidNativeState(
    context: Context,
    private val vault: TokenVault,
    private val suggestedLabel: String?,
    private val isRunning: () -> Boolean,
) : NativeState {
    private val power = context.getSystemService(PowerManager::class.java)
    private val packageName = context.packageName

    override val signedIn get() = vault.load() != null
    override val deviceLabel get() = vault.load()?.deviceLabel ?: suggestedLabel
    override val serverUrl get() = vault.load()?.serverUrl
    override val running get() = isRunning()
    override val batteryExempt get() = power.isIgnoringBatteryOptimizations(packageName)
}
