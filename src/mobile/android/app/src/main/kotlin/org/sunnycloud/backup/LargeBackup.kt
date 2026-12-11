package org.sunnycloud.backup

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.util.Log
import androidx.annotation.RequiresApi
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import java.time.Duration
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.mobile_backup.BackupException
import uniffi.mobile_backup.Trigger

/**
 * The first backup of a whole library. Only the user's tap starts it, and it goes on with a notification until
 * everything is on the server: on Android 14 and later as a user-initiated data-transfer job, before that as work that
 * is a `dataSync` foreground service. The automatic backup never uses either.
 */
class LargeBackup(private val app: BackupApplication) {
    private val notices = app.getSystemService(NotificationManager::class.java)
    private val work get() = WorkManager.getInstance(app)
    private val byJob = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE

    /** Starts it, or starts it again under the present settings. False when Android refuses: the app is not in front. */
    fun start(): Boolean {
        if (byJob) return LargeBackupJob.schedule(app, app.settings.read())
        enqueue(ExistingWorkPolicy.REPLACE)
        return true
    }

    /** From inside the run that used up its time. */
    fun goOn() = enqueue(ExistingWorkPolicy.APPEND_OR_REPLACE)

    private fun enqueue(policy: ExistingWorkPolicy) {
        work.enqueueUniqueWork(LARGE, policy, OneTimeWorkRequestBuilder<LargeBackupWorker>().allowedBy(app.settings.read()).build())
    }

    /** A large backup that runs or waits goes on under the new conditions. */
    fun settingsChanged() {
        if (byJob) {
            if (LargeBackupJob.waitsOrRuns(app)) start()
            return
        }
        val active = work.getWorkInfosForUniqueWork(LARGE)
        active.addListener({ if (active.get().any { !it.state.isFinished }) start() }, Runnable::run)
    }

    /**
     * Shows the progress while it runs. A run of the automatic backup may have done the work, or a part of it: without a
     * time limit this asks once more and so finds out.
     */
    suspend fun run(budget: Duration?): AfterRun = coroutineScope {
        val progress = launch { showProgress() }
        try {
            var after = app.backUp(Trigger.FIRST_SYNC, budget)
            while (after == null && budget == null) after = app.backUp(Trigger.FIRST_SYNC, null)
            after ?: AfterRun.GO_ON
        } finally {
            withContext(NonCancellable) { progress.cancelAndJoin() }
            // Without the foreground service nobody else takes it away.
            notices.cancel(NOTICE)
        }
    }

    private suspend fun showProgress() {
        var shown: String? = null
        while (true) {
            try {
                val text = progress()
                if (text != shown) notices.notify(NOTICE, notice(text))
                shown = text
            } catch (e: BackupException) {
                // The run meets the same error and ends with it.
                Log.w(TAG, "no progress to show: ${e::class.simpleName}")
            }
            delay(PROGRESS_STEP)
        }
    }

    fun notice(text: String = app.getString(R.string.large_backup_preparing)): Notification {
        val channel = NotificationChannel(LARGE, app.getString(R.string.large_backup), NotificationManager.IMPORTANCE_LOW)
        notices.createNotificationChannel(channel)
        val open = PendingIntent.getActivity(app, 0, Intent(app, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(app, LARGE)
            .setSmallIcon(android.R.drawable.stat_sys_upload)
            .setContentTitle(app.getString(R.string.large_backup))
            .setContentText(text)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .build()
    }

    private fun progress(): String {
        val status = app.core.status()
        if (status.visible == 0uL) return app.getString(R.string.large_backup_preparing)
        return app.getString(R.string.large_backup_progress, (status.visible - status.pending).toLong(), status.visible.toLong())
    }

    companion object {
        const val NOTICE = 1
        private const val TAG = "LargeBackup"
        private const val LARGE = "large-backup"
        private val PROGRESS_STEP = 2.seconds
    }
}

/** Android 14 and later. Android keeps it, without a time limit, until it is finished or the user stops it. */
@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
class LargeBackupJob : JobService() {
    private val scope = CoroutineScope(Dispatchers.IO)
    private var run: Job? = null

    override fun onStartJob(parameters: JobParameters): Boolean {
        val large = (application as BackupApplication).largeBackup
        setNotification(parameters, LargeBackup.NOTICE, large.notice(), JOB_END_NOTIFICATION_POLICY_REMOVE)
        run = scope.launch { jobFinished(parameters, large.run(budget = null) != AfterRun.DONE) }
        return true
    }

    /** The conditions are gone, or the user stopped it: only the first starts it again. */
    override fun onStopJob(parameters: JobParameters): Boolean {
        run?.cancel()
        return parameters.stopReason != JobParameters.STOP_REASON_USER
    }

    companion object {
        private const val ID = 1

        /** Its own namespace: WorkManager numbers its jobs from 0 in the default one. */
        private fun jobs(context: Context) = context.getSystemService(JobScheduler::class.java).forNamespace("large-backup")

        fun waitsOrRuns(context: Context) = jobs(context).getPendingJob(ID) != null

        fun schedule(context: Context, chosen: Settings): Boolean {
            val job = JobInfo.Builder(ID, ComponentName(context, LargeBackupJob::class.java))
                .setUserInitiated(true)
                .setRequiredNetworkType(if (chosen.unmeteredOnly) JobInfo.NETWORK_TYPE_UNMETERED else JobInfo.NETWORK_TYPE_ANY)
                .setRequiresCharging(chosen.chargingOnly)
                .build()
            return jobs(context).schedule(job) == JobScheduler.RESULT_SUCCESS
        }
    }
}

/** Android 11 to 13. Without the foreground service, as after a kill in the background, it goes on in short runs. */
class LargeBackupWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    private val large = (context.applicationContext as BackupApplication).largeBackup

    override suspend fun doWork(): Result = when (large.run(if (inFront()) null else BackupWorker.BUDGET)) {
        AfterRun.DONE -> Result.success()
        AfterRun.GO_ON -> Result.success().also { large.goOn() }
        AfterRun.RETRY -> Result.retry()
    }

    override suspend fun getForegroundInfo() =
        ForegroundInfo(LargeBackup.NOTICE, large.notice(), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)

    private suspend fun inFront() = try {
        setForeground(getForegroundInfo())
        true
    } catch (e: IllegalStateException) {
        // Android 12 and later refuse a foreground service that starts while the app is in the background.
        Log.w(TAG, "no foreground service: ${e::class.simpleName}")
        false
    }

    private companion object {
        const val TAG = "LargeBackupWorker"
    }
}
