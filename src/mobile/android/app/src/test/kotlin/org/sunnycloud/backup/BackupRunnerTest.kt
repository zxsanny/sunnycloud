package org.sunnycloud.backup

import java.lang.reflect.Proxy
import java.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.mobile_backup.BackupOutcome
import uniffi.mobile_backup.ForeignAssetSource
import uniffi.mobile_backup.NetworkPolicy
import uniffi.mobile_backup.NetworkState
import uniffi.mobile_backup.PauseReason
import uniffi.mobile_backup.RunContext
import uniffi.mobile_backup.Trigger

/** What is asked for while a run is going on is neither lost nor run beside it (AZ-3994 AC-1). */
class BackupRunnerTest {
    private val runs = mutableListOf<RunContext>()
    private val core = FakeCore()
    private val noPhotos =
        Proxy.newProxyInstance(javaClass.classLoader, arrayOf(ForeignAssetSource::class.java)) { _, _, _ -> null } as ForeignAssetSource
    private val states = mutableListOf<Boolean>()
    private val runner: BackupRunner =
        BackupRunner(core, noPhotos, { NetworkPolicy(true, NetworkState.UNMETERED) }, changed = ::noteState)
    private val budget = Duration.ofMinutes(9)

    private var onEnd: () -> Unit = {}

    private fun noteState() {
        states += runner.running
        if (!runner.running) onEnd()
    }

    private fun onRun(answer: suspend (Int) -> BackupOutcome) {
        core.onRun = { context ->
            runs += context
            answer(runs.size)
        }
    }

    @Test
    fun what_is_asked_for_during_a_run_is_run_once_after_it_and_a_catch_up_stays_one() = runBlocking {
        // Arrange
        onRun { number ->
            if (number == 1) listOf(Trigger.MEDIA_CHANGE, Trigger.CATCH_UP, Trigger.APP_OPEN).forEach(runner::ask)
            BackupOutcome.Completed
        }
        runner.ask(Trigger.MEDIA_CHANGE)

        // Act
        val outcome = runner.run(budget)

        // Assert
        assertEquals(BackupOutcome.Completed, outcome)
        assertEquals(listOf(Trigger.MEDIA_CHANGE, Trigger.CATCH_UP), runs.map { it.trigger })
        assertTrue("both runs share one budget", runs[1].deadline!! < runs[0].deadline!! && runs[0].deadline!! <= budget)
        assertEquals(listOf(true, false), states)
    }

    @Test
    fun the_progress_of_a_run_is_told_while_it_goes_on_and_not_after_it() = runBlocking {
        // Arrange
        val told = Channel<Unit>(Channel.UNLIMITED)
        val quick = BackupRunner(core, noPhotos, { NetworkPolicy(true, NetworkState.UNMETERED) }, { told.trySend(Unit) }, 5.milliseconds)
        onRun {
            repeat(3) { told.receive() }
            BackupOutcome.Completed
        }
        quick.ask(Trigger.APP_OPEN)

        // Act
        val outcome = withTimeoutOrNull(5_000) { quick.run(budget) }

        // Assert
        assertEquals(BackupOutcome.Completed, outcome)
        do { val more = told.tryReceive().isSuccess } while (more)
        assertNull(withTimeoutOrNull(50) { told.receive() })
    }

    @Test
    fun a_run_that_does_not_complete_ends_the_work_and_keeps_the_request() = runBlocking {
        // Arrange
        onRun { number ->
            if (number == 1) runner.ask(Trigger.MEDIA_CHANGE)
            if (number == 1) BackupOutcome.Paused(PauseReason.QUOTA_EXCEEDED) else BackupOutcome.Completed
        }
        runner.ask(Trigger.APP_OPEN)

        // Act
        val paused = runner.run(budget)
        val runsThen = runs.size
        val next = runner.run(budget)

        // Assert
        assertEquals(BackupOutcome.Paused(PauseReason.QUOTA_EXCEEDED), paused)
        assertEquals(1, runsThen)
        assertEquals(BackupOutcome.Completed, next)
    }

    @Test
    fun a_second_call_waits_for_the_first_and_finds_its_request_done() = runBlocking {
        // Arrange
        val release = CompletableDeferred<Unit>()
        onRun {
            release.await()
            BackupOutcome.Completed
        }
        runner.ask(Trigger.APP_OPEN)

        // Act
        val first = async { runner.run(budget) }
        while (runs.isEmpty()) yield()
        runner.ask(Trigger.MEDIA_CHANGE)
        val second = async { runner.run(budget) }
        yield()
        val runsBeside = runs.size
        release.complete(Unit)

        // Assert
        assertEquals(1, runsBeside)
        assertEquals(BackupOutcome.Completed, first.await())
        assertNull(second.await())
        assertEquals(2, runs.size)
    }

    @Test
    fun a_call_that_waits_longer_than_its_budget_leaves_its_request_to_the_long_run() = runBlocking {
        // Arrange: the large backup has no budget, so its runs have no deadline.
        val release = CompletableDeferred<Unit>()
        onRun { number ->
            if (number == 1) release.await()
            BackupOutcome.Completed
        }
        runner.ask(Trigger.FIRST_SYNC)
        val large = async { runner.run(budget = null) }
        while (runs.isEmpty()) yield()

        // Act
        runner.ask(Trigger.MEDIA_CHANGE)
        val waited = runner.run(Duration.ofMillis(50))
        release.complete(Unit)

        // Assert
        assertNull(waited)
        assertEquals(BackupOutcome.Completed, large.await())
        assertEquals(listOf(Trigger.FIRST_SYNC, Trigger.MEDIA_CHANGE), runs.map { it.trigger })
        assertNull(runs[0].deadline)
    }

    @Test
    fun a_request_that_still_saw_the_ending_run_is_run_too() = runBlocking {
        // Arrange: the requester sees `running`, so it starts no work of its own; its request comes a moment later.
        var late = true
        onEnd = {
            if (late) runner.ask(Trigger.MEDIA_CHANGE)
            late = false
        }
        onRun { BackupOutcome.Completed }
        runner.ask(Trigger.APP_OPEN)

        // Act
        runner.run(budget)

        // Assert
        assertEquals(listOf(Trigger.APP_OPEN, Trigger.MEDIA_CHANGE), runs.map { it.trigger })
    }

    @Test
    fun a_run_that_android_stops_leaves_the_runner_free() = runBlocking {
        // Arrange
        onRun { number -> if (number == 1) awaitCancellation() else BackupOutcome.Completed }
        runner.ask(Trigger.APP_OPEN)
        val stopped = launch { runner.run(budget) }
        while (runs.isEmpty()) yield()

        // Act
        stopped.cancelAndJoin()
        val runningThen = runner.running
        runner.ask(Trigger.APP_OPEN)
        val next = runner.run(budget)

        // Assert
        assertFalse(runningThen)
        assertEquals(BackupOutcome.Completed, next)
    }

    @Test
    fun a_run_that_android_stops_while_it_takes_its_turn_leaves_the_runner_free() = runBlocking {
        // Arrange
        onRun { BackupOutcome.Completed }
        runner.ask(Trigger.APP_OPEN)

        // Act
        launch(start = CoroutineStart.UNDISPATCHED) {
            cancel()
            runner.run(budget)
        }.join()
        val next = withTimeoutOrNull(1_000) { runner.run(null) }

        // Assert
        assertEquals(BackupOutcome.Completed, next)
    }
}
