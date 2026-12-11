package org.sunnycloud.backup

import android.content.Context
import android.provider.MediaStore
import android.util.Log
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequest
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkRequest
import androidx.work.Worker
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import java.time.Duration
import uniffi.mobile_backup.BackupException
import uniffi.mobile_backup.BackupOutcome
import uniffi.mobile_backup.PauseReason
import uniffi.mobile_backup.Trigger

/**
 * When the backup runs. All of it is one unique work, `backup`, which waits for the network and the charger as the
 * settings say; a new photo, the catch-up and the open app only ask for it. Android keeps the schedule over a restart
 * of the phone. A run that failed, for example because the server did not answer, is tried again after 10 seconds, then
 * after longer and longer waits; the next photo or catch-up ends such a wait.
 */
class BackupSchedule(context: Context, private val settings: SettingsStore, private val runner: BackupRunner) {
    private val work = WorkManager.getInstance(context)

    /** For a signed-in user who has the app in front: everything is armed, and a run is asked for. */
    fun start() {
        work.enqueueUniqueWork(PHOTOS, ExistingWorkPolicy.KEEP, photoWatch())
        val catchUp = PeriodicWorkRequestBuilder<CatchUpWorker>(CATCH_UP_INTERVAL).build()
        work.enqueueUniquePeriodicWork(CATCH_UP, ExistingPeriodicWorkPolicy.KEEP, catchUp)
        request(Trigger.APP_OPEN)
    }

    /**
     * A run in progress stays the only one; the runner answers the request after it. Work that only waits is replaced:
     * after Android ended the app during a run, WorkManager holds the work back, longer each time and at last for hours.
     */
    fun request(trigger: Trigger) {
        // Before `running` is read: a run that ends in between then still sees the request.
        runner.ask(trigger)
        val policy = if (runner.running) ExistingWorkPolicy.KEEP else ExistingWorkPolicy.REPLACE
        work.enqueueUniqueWork(BACKUP, policy, backup(trigger))
    }

    /**
     * Every start of the app's process asks for a backup while the photo trigger is armed. After the user ended the app,
     * for example by swiping it away, WorkManager registers all jobs anew at the next start. When a new photo caused that
     * start, its job is cancelled by this before it ran, and the new one waits for another photo. Waiting work is kept:
     * a run that ends the process each time must not start at once again.
     */
    fun processStarted() {
        val watch = work.getWorkInfosForUniqueWork(PHOTOS)
        watch.addListener({
            if (watch.get().any { !it.state.isFinished }) {
                runner.ask(Trigger.MEDIA_CHANGE)
                work.enqueueUniqueWork(BACKUP, ExistingWorkPolicy.KEEP, backup(Trigger.MEDIA_CHANGE))
            }
        }, Runnable::run)
    }

    /** A run in progress ends and starts again under the new settings; a waiting one waits for the new conditions. */
    fun settingsChanged() {
        work.enqueueUniqueWork(BACKUP, ExistingWorkPolicy.REPLACE, backup(Trigger.APP_OPEN))
    }

    /** From inside the run that used up its time. */
    fun goOn(trigger: Trigger) {
        work.enqueueUniqueWork(BACKUP, ExistingWorkPolicy.APPEND_OR_REPLACE, backup(trigger))
    }

    /** From inside the work that a new photo started: such a trigger fires once. */
    fun watchAgain() {
        work.enqueueUniqueWork(PHOTOS, ExistingWorkPolicy.APPEND_OR_REPLACE, photoWatch())
    }

    /** Nobody is signed in: the phone is not woken any more. */
    fun stop() {
        work.cancelUniqueWork(PHOTOS)
        work.cancelUniqueWork(CATCH_UP)
    }

    private fun backup(trigger: Trigger) = OneTimeWorkRequestBuilder<BackupWorker>()
        .setInputData(workDataOf(BackupWorker.TRIGGER to trigger.name))
        .allowedBy(settings.read())
        .build()

    private fun photoWatch() = OneTimeWorkRequestBuilder<MediaTriggerWorker>()
        .setConstraints(
            Constraints.Builder()
                .addContentUriTrigger(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, true)
                .addContentUriTrigger(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, true)
                .setTriggerContentUpdateDelay(SETTLE)
                .setTriggerContentMaxDelay(SETTLE_AT_MOST)
                .build(),
        )
        .build()

    private companion object {
        const val BACKUP = "backup"
        const val PHOTOS = "new-photos"
        const val CATCH_UP = "catch-up"

        /** `android.catchup_interval`: its default and the shortest period WorkManager has. A phone has no file to set it. */
        val CATCH_UP_INTERVAL: Duration = Duration.ofMinutes(15)

        /** Photos of one burst start one run, and the first byte still leaves within 10 s (AC-52). */
        val SETTLE: Duration = Duration.ofSeconds(1)
        val SETTLE_AT_MOST: Duration = Duration.ofSeconds(5)
    }
}

private val FIRST_RETRY: Duration = Duration.ofMillis(WorkRequest.MIN_BACKOFF_MILLIS)

/** Work that uploads waits for the network and the charger of the settings, and longer after each failure. */
fun OneTimeWorkRequest.Builder.allowedBy(chosen: Settings) = setBackoffCriteria(BackoffPolicy.EXPONENTIAL, FIRST_RETRY)
    .setConstraints(
        Constraints.Builder()
            .setRequiredNetworkType(if (chosen.unmeteredOnly) NetworkType.UNMETERED else NetworkType.CONNECTED)
            .setRequiresCharging(chosen.chargingOnly)
            .build(),
    )

/** What an entry point does after a run. */
enum class AfterRun { DONE, GO_ON, RETRY }

/**
 * One run for an entry point. Asked again here, because the process that asked may be gone. Null when a run of another
 * entry point did it, or still goes on.
 */
suspend fun BackupApplication.backUp(trigger: Trigger, budget: Duration?): AfterRun? {
    runner.ask(trigger)
    return try {
        val outcome = runner.run(budget)
        Log.i(TAG, "the backup ended: $outcome")
        when (outcome) {
            null -> null
            is BackupOutcome.Partial -> AfterRun.GO_ON
            // The connection changed after the work had started under the right one.
            BackupOutcome.Paused(PauseReason.NO_NETWORK), BackupOutcome.Paused(PauseReason.METERED_NETWORK) -> AfterRun.RETRY
            else -> AfterRun.DONE
        }
    } catch (e: BackupException) {
        Log.w(TAG, "the backup ended: ${e::class.simpleName}")
        when (e) {
            is BackupException.NotSignedIn, is BackupException.TokenRejected -> {
                schedule.stop()
                AfterRun.DONE
            }
            is BackupException.UpgradeRequired -> AfterRun.DONE
            else -> AfterRun.RETRY
        }
    }
}

private const val TAG = "BackupWorker"

private val Worker.schedule get() = (applicationContext as BackupApplication).schedule

class MediaTriggerWorker(context: Context, parameters: WorkerParameters) : Worker(context, parameters) {
    override fun doWork(): Result {
        schedule.watchAgain()
        schedule.request(Trigger.MEDIA_CHANGE)
        return Result.success()
    }
}

/** Finds what a missed trigger left behind. */
class CatchUpWorker(context: Context, parameters: WorkerParameters) : Worker(context, parameters) {
    override fun doWork(): Result {
        schedule.request(Trigger.CATCH_UP)
        return Result.success()
    }
}

class BackupWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        val app = applicationContext as BackupApplication
        val trigger = Trigger.valueOf(checkNotNull(inputData.getString(TRIGGER)) { "a backup without a trigger" })
        return when (app.backUp(trigger, BUDGET)) {
            AfterRun.RETRY -> Result.retry()
            AfterRun.GO_ON -> Result.success().also { app.schedule.goOn(trigger) }
            AfterRun.DONE, null -> Result.success()
        }
    }

    companion object {
        const val TRIGGER = "trigger"

        /** Android ends a worker after 10 minutes; the run ends itself before that and goes on in the next one. */
        val BUDGET: Duration = Duration.ofMinutes(9)
    }
}
