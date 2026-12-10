package org.sunnycloud.backup

import android.os.Bundle
import android.os.Process
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.mobile_backup.AccessLevel
import uniffi.mobile_backup.AssetDescriptor
import uniffi.mobile_backup.AssetSourceException
import uniffi.mobile_backup.BackupCore
import uniffi.mobile_backup.ChangeToken
import uniffi.mobile_backup.ForeignAssetSource
import uniffi.mobile_backup.NetworkPolicy
import uniffi.mobile_backup.NetworkState
import uniffi.mobile_backup.RunContext
import uniffi.mobile_backup.SessionStore
import uniffi.mobile_backup.StoredSession
import uniffi.mobile_backup.Trigger

/**
 * One step of a session test per app process, chosen with `-e step` by tests/consumer/android/test_session.py, over the
 * app's own core and vault. Each step reports its outcome and the stored tokens, which the test looks for elsewhere.
 */
@RunWith(AndroidJUnit4::class)
class SessionSteps {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as BackupApplication

    @Test
    fun step() {
        val step = InstrumentationRegistry.getArguments().getString("step")
        assumeTrue("no step argument", step != null)
        when (step) {
            "sign-in" -> signIn()
            "run" -> outcomeOf { app.core.runBackup(anyNetwork(), NoPhotos) }
            "refresh" -> outcomeOf { app.core.refresh() }
            "refresh-killed-before-the-store" -> outcomeOf { coreOver(KilledBeforeSave(app.vault)).refresh() }
            "sign-out" -> outcomeOf { app.core.signOut() }
            "state" -> report("outcome" to "read")
            else -> error("unknown step $step")
        }
    }

    /** Waits for the browser's return, which the test sends to [AuthReturn] as the system would. */
    private fun signIn() {
        val server = InstrumentationRegistry.getArguments().getString("serverUrl")!!
        val request = app.signIn.begin(server, "Pixel 9")
        instrumentation.sendStatus(1, bundle("state" to request.state, "challenge" to request.challenge))
        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(60)
        while (app.vault.load() == null) {
            check(System.nanoTime() < deadline) { "not signed in within 60 s" }
            Thread.sleep(50)
        }
        report("outcome" to "signed in")
    }

    private fun <T> outcomeOf(call: suspend () -> T) {
        val done = CompletableFuture<Result<T>>()
        callCore(call, done::complete)
        val outcome = done.get(60, TimeUnit.SECONDS)
        report("outcome" to outcome.fold({ if (it == Unit) "ok" else it!!::class.simpleName!! }, { it::class.simpleName!! }))
    }

    private fun report(outcome: Pair<String, String>) {
        val session = app.vault.load()
        instrumentation.sendStatus(
            1,
            bundle(
                outcome,
                "access" to (session?.credential?.access ?: "none"),
                "refresh" to (session?.credential?.refresh ?: "none"),
            ),
        )
    }

    private fun bundle(vararg values: Pair<String, String>) = Bundle().apply { values.forEach { putString(it.first, it.second) } }

    private fun coreOver(store: SessionStore) = BackupCore(app.filesDir.resolve("backup").path, "1.0.0", store)

    private fun anyNetwork() = RunContext(Trigger.CATCH_UP, null, NetworkPolicy(wifiOnly = false, network = NetworkState.UNMETERED))

    /** The app dies after the server rotated the tokens and before the vault has the new ones. */
    private class KilledBeforeSave(private val vault: TokenVault) : SessionStore by vault {
        override fun save(session: StoredSession) = Process.killProcess(Process.myPid())
    }

    private object NoPhotos : ForeignAssetSource {
        override fun assetsAfter(token: ChangeToken, limit: UInt) = emptyList<AssetDescriptor>()
        override fun currentToken() = byteArrayOf(1)
        override fun listVisibleIds(page: UInt) = emptyList<Long>()
        override fun visibleCount() = 0UL
        override fun describe(assetIds: List<Long>) = emptyList<AssetDescriptor>()
        override fun openRead(assetId: Long) = throw AssetSourceException.NotFound()
        override fun accessLevel() = AccessLevel.FULL
    }
}
