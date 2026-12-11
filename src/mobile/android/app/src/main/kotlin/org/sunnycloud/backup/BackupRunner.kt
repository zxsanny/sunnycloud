package org.sunnycloud.backup

import java.time.Duration
import java.util.concurrent.atomic.AtomicReference
import kotlin.time.Duration.Companion.ZERO
import kotlin.time.TimeSource
import kotlin.time.toJavaDuration
import kotlin.time.toKotlinDuration
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import uniffi.mobile_backup.BackupCoreInterface
import uniffi.mobile_backup.BackupOutcome
import uniffi.mobile_backup.ForeignAssetSource
import uniffi.mobile_backup.NetworkPolicy
import uniffi.mobile_backup.RunContext
import uniffi.mobile_backup.Trigger

/**
 * The one caller of `run_backup`. An entry point only [ask]s: what is asked for during a run is run right after it, so
 * a photo added after that run listed the library does not wait for the next trigger. [changed] is called when a run
 * starts and when it ends.
 */
class BackupRunner(
    private val core: BackupCoreInterface,
    private val photos: ForeignAssetSource,
    private val network: () -> NetworkPolicy,
    private val changed: () -> Unit,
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
     * Runs until nothing more is asked for, a run does not complete, or [budget] is used up (`Partial`). The outcome
     * of the last run; null when an earlier call already did what was asked. A second call waits for the first.
     */
    suspend fun run(budget: Duration): BackupOutcome? = turn.withLock {
        val started = TimeSource.Monotonic.markNow()
        var outcome: BackupOutcome? = null
        // Asked again after `running` is false: a requester that still saw it true has left the work to this call.
        while (asked.get() != null && (outcome == null || outcome == BackupOutcome.Completed)) {
            outcome = runWhileAsked { (budget.toKotlinDuration() - started.elapsedNow()).coerceAtLeast(ZERO) }
        }
        outcome
    }

    private suspend fun runWhileAsked(left: () -> kotlin.time.Duration): BackupOutcome? {
        running = true
        changed()
        try {
            var outcome: BackupOutcome? = null
            while (outcome == null || outcome == BackupOutcome.Completed) {
                val trigger = asked.getAndSet(null) ?: break
                outcome = core.runBackup(RunContext(trigger, left().toJavaDuration(), network()), photos)
            }
            return outcome
        } finally {
            running = false
            changed()
        }
    }
}
