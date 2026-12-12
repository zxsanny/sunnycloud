package org.sunnycloud.backup

import android.os.Bundle
import android.os.Process
import android.os.SystemClock
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.work.WorkManager
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.mobile_backup.AssetSourceException
import uniffi.mobile_backup.BackupCore
import uniffi.mobile_backup.NetworkPolicy
import uniffi.mobile_backup.NetworkState
import uniffi.mobile_backup.RunContext
import uniffi.mobile_backup.SessionStore
import uniffi.mobile_backup.StoredSession
import uniffi.mobile_backup.Trigger

/**
 * One step of a phone test per app process, chosen with `-e step` by tests/consumer/android/session.py, over the app's
 * own core, vault and photo source. Each step reports its outcome, the status and the stored tokens.
 */
@RunWith(AndroidJUnit4::class)
class AppSteps {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val app = instrumentation.targetContext.applicationContext as BackupApplication

    @Test
    fun step() {
        val step = arguments.getString("step")
        assumeTrue("no step argument", step != null)
        arguments.getString("albums")?.let { app.settings.write(Settings(buckets = it.split(","))) }
        when (step) {
            "sign-in" -> signIn()
            "run" -> outcomeOf { app.core.runBackup(anyNetwork(), app.photos) }
            "manual" -> {
                // The backup last: the start of this process may still ask for one while the trigger is armed.
                cancelled("new-photos", "catch-up", "backup")
                report("outcome" to "manual")
            }
            "no-photo-trigger" -> {
                cancelled("new-photos")
                backupEndsOrWaits()
                report("outcome" to "ok")
            }
            "settings" -> {
                fun chosen(name: String) = arguments.getString(name).toBoolean()
                app.settings.write(Settings(unmeteredOnly = chosen("wifi"), chargingOnly = chosen("charging")))
                app.schedule.settingsChanged()
                backupEndsOrWaits()
                report("outcome" to "ok")
            }
            "open" -> report("outcome" to arguments.getString("photos")!!.split(",").joinToString(",") { opened(it.toLong()) })
            "refresh" -> outcomeOf { app.core.refresh() }
            "refresh-killed-before-the-store" -> outcomeOf { coreOver(KilledBeforeSave(app.vault)).refresh() }
            "sign-out" -> outcomeOf { app.core.signOut() }
            "state" -> report("outcome" to "read")
            else -> error("unknown step $step")
        }
    }

    /** Waits for the browser's return, which the test sends to [AuthReturn] as the system would. */
    private fun signIn() {
        val server = arguments.getString("serverUrl")!!
        val request = app.browserSignIn.begin(server, "Pixel 9") { if (it.isSuccess) app.schedule.start() }
        instrumentation.sendStatus(1, bundle("state" to request.state, "challenge" to request.challenge))
        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(60)
        while (app.vault.load() == null) {
            check(System.nanoTime() < deadline) { "not signed in within 60 s" }
            Thread.sleep(50)
        }
        report("outcome" to "signed in")
    }

    /**
     * Keeps the process for a while, as the open app in which the user changes a setting: it ends right after the step,
     * and a backup in progress with it, which Android would start again later. One that waits for its conditions goes on
     * waiting after that.
     */
    private fun backupEndsOrWaits() {
        val works = WorkManager.getInstance(app)
        val deadline = SystemClock.elapsedRealtime() + 15_000
        while (works.getWorkInfosForUniqueWork("backup").get(10, TimeUnit.SECONDS).any { !it.state.isFinished } &&
            SystemClock.elapsedRealtime() < deadline
        ) {
            SystemClock.sleep(100)
        }
    }

    /** Waits until WorkManager stored it: the process ends right after the step. */
    private fun cancelled(vararg works: String) =
        works.forEach { WorkManager.getInstance(app).cancelUniqueWork(it).result.get(10, TimeUnit.SECONDS) }

    private fun opened(photo: Long) = try {
        app.photos.openRead(photo)
        "opened"
    } catch (e: AssetSourceException) {
        e::class.simpleName!!
    }

    private fun <T> outcomeOf(call: suspend () -> T) {
        val done = CompletableFuture<Result<T>>()
        callCore(call, done::complete)
        val outcome = done.get(60, TimeUnit.SECONDS)
        report("outcome" to outcome.fold({ if (it == Unit) "ok" else it!!::class.simpleName!! }, { it::class.simpleName!! }))
    }

    private fun report(outcome: Pair<String, String>) {
        val session = app.vault.load()
        val status = app.core.status()
        instrumentation.sendStatus(
            1,
            bundle(
                outcome,
                "visible" to "${status.visible}",
                "visible_now" to "${status.visibleNow}",
                "uploaded" to "${status.uploaded}",
                "level" to status.accessLevel.name,
                "redacted" to "${status.locationRedacted}",
                "access" to (session?.credential?.access ?: "none"),
                "refresh" to (session?.credential?.refresh ?: "none"),
            ),
        )
    }

    private fun bundle(vararg values: Pair<String, String>) = Bundle().apply { values.forEach { putString(it.first, it.second) } }

    private fun coreOver(store: SessionStore) = BackupCore(app.filesDir.resolve("backup").path, "1.0.0", store, PhoneTrustStore())

    private fun anyNetwork() = RunContext(Trigger.CATCH_UP, null, NetworkPolicy(wifiOnly = false, network = NetworkState.UNMETERED))

    /** The app dies after the server rotated the tokens and before the vault has the new ones. */
    private class KilledBeforeSave(private val vault: TokenVault) : SessionStore by vault {
        override fun save(session: StoredSession) = Process.killProcess(Process.myPid())
    }
}
