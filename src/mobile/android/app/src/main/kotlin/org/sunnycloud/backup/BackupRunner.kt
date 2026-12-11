package org.sunnycloud.backup

import java.time.Duration
import java.util.concurrent.atomic.AtomicReference
import kotlin.time.Duration.Companion.ZERO
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource
import kotlin.time.toJavaDuration
import kotlin.time.toKotlinDuration
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withTimeoutOrNull
import uniffi.mobile_backup.BackupCoreInterface
import uniffi.mobile_backup.BackupOutcome
import uniffi.mobile_backup.ForeignAssetSource
import uniffi.mobile_backup.NetworkPolicy
import uniffi.mobile_backup.RunContext
import uniffi.mobile_backup.Trigger

/**
 * The one caller of `run_backup`. An entry point only [ask]s: what is asked for during a run is run right after it, so
 * a photo added after that run listed the library does not wait for the next trigger. [changed] is called when a run
 * starts, at every [step] of it, because its counts move all the time, and when it ends.
 */
class BackupRunner(
    private val core: BackupCoreInterface,
    private val photos: ForeignAssetSource,
    private val network: () -> NetworkPolicy,
    private val changed: () -> Unit,
    private val step: kotlin.time.Duration = 2.seconds,
) {
    private val asked = AtomicReference<Trigger?>()
    private val turn = Mutex()

    @Volatile
    var running = false
        private set

    /** A catch-up is never replaced by a lesser request: only it compares the whole library. */
    fun ask(trigger: Trigger) {
        asked.updateAndGet { waiting -> if (waiting == Trigger.CATCH_UP) waiting else trigger }
    }

    /**
     * Runs until nothing more is asked for, a run does not complete, or [budget] is used up (`Partial`); without a
     * budget it has no time limit. The outcome of the last run. A second call waits for the first; null when the first
     * did what was asked, or when it still goes on after the budget: it then runs the request itself.
     */
    suspend fun run(budget: Duration?): BackupOutcome? {
        val started = TimeSource.Monotonic.markNow()
        if (!turn.lockWithin(budget)) return null
        try {
            var outcome: BackupOutcome? = null
            // Asked again after `running` is false: a requester that still saw it true has left the work to this call.
            while (asked.get() != null && (outcome == null || outcome == BackupOutcome.Completed)) {
                outcome = runWhileAsked { budget?.let { (it.toKotlinDuration() - started.elapsedNow()).coerceAtLeast(ZERO) } }
            }
            return outcome
        } finally {
            turn.unlock()
        }
    }

    private suspend fun Mutex.lockWithin(budget: Duration?): Boolean {
        if (budget == null) {
            lock()
            return true
        }
        var locked = false
        try {
            withTimeoutOrNull(budget.toKotlinDuration()) {
                lock()
                locked = true
            }
        } catch (e: CancellationException) {
            // Android can stop the work after the lock is taken and before this returns; nobody else would give it back.
            if (locked) unlock()
            throw e
        }
        return locked
    }

    private suspend fun runWhileAsked(left: () -> kotlin.time.Duration?): BackupOutcome? = coroutineScope {
        running = true
        changed()
        val progress = launch {
            while (true) {
                delay(step)
                changed()
            }
        }
        try {
            var outcome: BackupOutcome? = null
            while (outcome == null || outcome == BackupOutcome.Completed) {
                val trigger = asked.getAndSet(null) ?: break
                outcome = core.runBackup(RunContext(trigger, left()?.toJavaDuration(), network()), photos)
            }
            outcome
        } finally {
            progress.cancel()
            running = false
            changed()
        }
    }
}
