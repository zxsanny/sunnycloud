package org.sunnycloud.backup

import io.flutter.plugin.common.MethodCall
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CompletableDeferred
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.mobile_vault.ListedVault
import uniffi.mobile_vault.PhoneVaultException
import uniffi.mobile_vault.PhoneVaultInterface
import uniffi.mobile_vault.VaultEntry
import uniffi.mobile_vault.VaultState
import uniffi.sync_core.FileIdentity
import uniffi.sync_core.ForeignDownloadSink
import uniffi.sync_core.ForeignFileSource
import uniffi.sync_core.ProgressSink
import uniffi.sync_core_proto.NodeKind

private const val ROOT = "root"
private val PAPERS = ListedVault("papers", ROOT, "Papers", null, false, false)
private val FAMILY = ListedVault("share", "family", "Family", "Bob", true, false)
private val CLOSED = VaultState.Closed(listOf(PAPERS, FAMILY), 104_857_600UL)
private const val PASSPHRASE = "cactus ripple harbor unwind tidal mosaic"
private const val RECOVERY_KEY = "60RK-4CSM-6MV3"

/** The commands and events of vault_channel.md over a scripted vault. */
class VaultChannelTest {
    private val vault = FakeVault()
    private val front = FakeVaultFront()
    private val capture = Capture()
    private val channel = VaultChannel(vault, FakePlatform(), front) { PASSPHRASE }

    init {
        channel.onListen(null, RecordingSink(capture))
    }

    private fun begin(method: String, vararg arguments: Pair<String, Any?>) =
        RecordingResult(capture).also { channel.onMethodCall(MethodCall(method, mapOf(*arguments)), it) }

    private fun send(method: String, vararg arguments: Pair<String, Any?>) = begin(method, *arguments).await()

    /** An open vault whose one row the screen has listed. */
    private fun openWith(entry: VaultEntry) {
        vault.state = VaultState.Open(PAPERS)
        vault.rows = listOf(entry)
        send(VaultCommands.STATE)
        send(VaultCommands.LIST, VaultFields.FOLDER to ROOT)
    }

    private fun lastEvent() = capture.events.last() as Map<*, *>

    @Test
    fun secrets_are_passed_through_and_the_recovery_key_is_answered_once_and_hidden_from_pictures() {
        // Arrange
        send(VaultCommands.STATE)
        capture.results.clear()

        // Act
        send(VaultCommands.CREATE, VaultFields.PASSPHRASE to PASSPHRASE, VaultFields.NAME to "Vault")
        val whileShown = front.secret
        send(VaultCommands.RECOVERY_KEY_CLOSED)
        vault.failure = PhoneVaultException.WrongPassphrase()
        send(VaultCommands.UNLOCK, VaultFields.ID to PAPERS.id, VaultFields.PASSPHRASE to PASSPHRASE)

        // Assert
        assertEquals(listOf(PASSPHRASE, PASSPHRASE), vault.passphrases)
        assertTrue(whileShown)
        assertFalse(front.secret)
        assertEquals(listOf<Any?>(RECOVERY_KEY, null), capture.results)
        assertEquals("WrongPassphrase", capture.errors.single().first)
        assertFalse(capture.everything().contains(PASSPHRASE))
    }

    @Test
    fun a_vault_is_meant_by_its_id_in_the_last_list() {
        // Act
        send(VaultCommands.STATE)
        send(VaultCommands.UNLOCK, VaultFields.ID to FAMILY.id, VaultFields.PASSPHRASE to PASSPHRASE)
        send(VaultCommands.UNLOCK, VaultFields.ID to "gone", VaultFields.PASSPHRASE to PASSPHRASE)

        // Assert
        val listed = (capture.results.first() as Map<*, *>)[VaultFields.VAULTS] as List<*>
        val shared = mapOf("id" to "share", "name" to "Family", "shared_by" to "Bob", "read_only" to true, "in_trash" to false)
        assertEquals(shared, listed[1])
        assertEquals(listOf(FAMILY), vault.unlocked)
        assertEquals("NoVault", capture.errors.single().first)
    }

    @Test
    fun the_vault_tab_makes_no_picture_while_it_is_shown_in_any_state() {
        // Arrange
        val seen = mutableListOf<Boolean>()

        // Act
        send(VaultCommands.SCREEN_SHOWN, VaultFields.SHOWN to true)
        seen += front.secret
        vault.state = CLOSED
        send(VaultCommands.LOCK)
        seen += front.secret
        send(VaultCommands.SCREEN_SHOWN, VaultFields.SHOWN to false)
        seen += front.secret

        // Assert
        assertEquals(listOf(true, true, false), seen)
    }

    @Test
    fun the_recovery_key_stays_hidden_from_pictures_after_the_tab_left_until_it_is_closed() {
        // Arrange
        send(VaultCommands.SCREEN_SHOWN, VaultFields.SHOWN to true)
        send(VaultCommands.CREATE, VaultFields.PASSPHRASE to PASSPHRASE, VaultFields.NAME to "Vault")

        // Act
        send(VaultCommands.SCREEN_SHOWN, VaultFields.SHOWN to false)
        val afterTabLeft = front.secret
        send(VaultCommands.RECOVERY_KEY_CLOSED)

        // Assert
        assertTrue(afterTabLeft)
        assertFalse(front.secret)
    }

    @Test
    fun a_screen_shown_without_its_flag_is_invalid() {
        // Act
        send(VaultCommands.SCREEN_SHOWN)

        // Assert
        assertEquals("Invalid", capture.errors.single().first)
        assertFalse(front.secret)
    }

    @Test
    fun a_row_is_meant_by_its_id_and_is_forgotten_with_the_lock() {
        // Arrange
        openWith(file("a", "Passport scan.pdf"))

        // Act
        send(VaultCommands.RENAME, VaultFields.ID to "a", VaultFields.NAME to "Passport.pdf")
        send(VaultCommands.DELETE, VaultFields.ID to "b")
        send(VaultCommands.LOCK)
        send(VaultCommands.DELETE, VaultFields.ID to "a")

        // Assert
        assertEquals(listOf("a" to "Passport.pdf"), vault.renamed)
        assertEquals(1, vault.locks)
        assertEquals(listOf("NotFound", "Locked"), capture.errors.map { it.first })
        assertEquals(false, lastEvent()[VaultFields.OPEN])
    }

    @Test
    fun a_listing_that_comes_after_the_lock_is_not_shown() {
        // Arrange
        openWith(file("a", "Will.odt"))
        val slow = CompletableDeferred<Unit>()
        vault.beforeList = { slow.await() }

        // Act
        val listing = begin(VaultCommands.LIST, VaultFields.FOLDER to ROOT)
        channel.lock()
        slow.complete(Unit)
        listing.await()

        // Assert
        assertEquals("Locked", capture.errors.single().first)
    }

    @Test
    fun a_file_of_a_locked_vault_neither_shows_in_the_next_one_nor_locks_it() {
        // Arrange
        openWith(file("a", "Will.odt"))
        val slow = CompletableDeferred<Unit>()
        vault.adding = { slow.await(); throw PhoneVaultException.Locked() }
        val adding = begin(VaultCommands.ADD_FILE, VaultFields.FOLDER to ROOT)

        // Act
        send(VaultCommands.LOCK)
        openWith(file("b", "Taxes.pdf"))
        val meanwhile = lastEvent()
        slow.complete(Unit)
        adding.await()
        send(VaultCommands.DELETE, VaultFields.ID to "b")

        // Assert
        assertEquals(emptyList<Any>(), meanwhile[VaultFields.TRANSFERS])
        assertEquals(true, lastEvent()[VaultFields.OPEN])
        assertEquals("Locked", capture.errors.single().first)
    }

    @Test
    fun a_file_on_its_way_is_in_every_event_until_it_has_ended() {
        // Arrange
        openWith(file("a", "Will.odt"))
        vault.progress = listOf(10UL to 40UL, 40UL to 40UL)

        // Act
        send(VaultCommands.ADD_FILE, VaultFields.FOLDER to ROOT)

        // Assert
        val seen = capture.events.map { (it as Map<*, *>)[VaultFields.TRANSFERS] as List<*> }
        val halfway = seen.filter { it.isNotEmpty() }.map { it.single() as Map<*, *> }.first { it[VaultFields.DONE] == 10L }
        assertEquals("Medical records.zip", halfway[VaultFields.NAME])
        assertEquals(40L, halfway[VaultFields.TOTAL])
        assertEquals(emptyList<Any>(), seen.last())
        assertTrue(front.closed)
    }

    @Test
    fun a_file_that_fails_says_its_name_and_why_and_a_closed_dialog_is_no_failure() {
        // Arrange
        openWith(file("a", "Will.odt"))

        // Act
        vault.failure = PhoneVaultException.FileTooLarge(104_857_600UL)
        send(VaultCommands.ADD_FILE, VaultFields.FOLDER to ROOT)
        vault.failure = PhoneVaultException.FileDamaged()
        send(VaultCommands.SAVE_FILE, VaultFields.ID to "a")
        front.chooses = false
        send(VaultCommands.ADD_FILE, VaultFields.FOLDER to ROOT)

        // Assert
        val (tooLarge, damaged, closed) = capture.errors
        val about = mapOf(VaultFields.NAME to "Medical records.zip", VaultFields.SIZE to 5L, VaultFields.LIMIT to 104_857_600L)
        assertEquals(Triple("FileTooLarge", null, about), tooLarge)
        assertEquals(Triple("FileDamaged", null, mapOf(VaultFields.NAME to "Will.odt")), damaged)
        assertEquals("Cancelled", closed.first)
    }

    @Test
    fun a_cancelled_file_stops_the_work_and_is_answered() {
        // Arrange
        openWith(file("a", "Will.odt"))
        val stopped = CompletableFuture<Boolean>()
        vault.adding = {
            try {
                CompletableDeferred<Unit>().await()
            } finally {
                stopped.complete(true)
            }
        }
        val adding = begin(VaultCommands.ADD_FILE, VaultFields.FOLDER to ROOT)
        val id = ((lastEvent()[VaultFields.TRANSFERS] as List<*>).single() as Map<*, *>)[VaultFields.ID]

        // Act
        send(VaultCommands.CANCEL_TRANSFER, VaultFields.ID to id)
        adding.await()

        // Assert
        assertTrue(stopped.get(10, TimeUnit.SECONDS))
        assertEquals("Cancelled", capture.errors.single().first)
    }

    private fun file(id: String, name: String) =
        VaultEntry(id, ROOT, NodeKind.FILE, name, name, "sealed-$id", "revision", 12UL, "2026-12-14T10:00:00Z")
}

/** Five minutes away from the app lock the vault (approved 2026-12-17). */
class AwayLockTest {
    private var now = 1_000L
    private var timer: (() -> Unit)? = null
    private var locks = 0
    private val away = AwayLock(
        limitMillis = 300_000,
        clock = { now },
        timer = object : AwayLock.Timer {
            override fun start(millis: Long, then: () -> Unit) {
                timer = then
            }

            override fun stop() {
                timer = null
            }
        },
        lock = { locks++ },
    )

    @Test
    fun coming_back_locks_the_vault_only_after_the_whole_time_even_when_the_timer_slept() {
        // Act
        away.left()
        now += 299_999
        away.opened()
        val early = locks
        away.left()
        now += 300_000
        away.opened()

        // Assert
        assertEquals(0, early)
        assertEquals(1, locks)
        assertEquals("the timer stops when the app is back", null, timer)
    }

    @Test
    fun the_timer_locks_the_vault_while_the_app_is_still_away() {
        // Act
        away.left()
        timer!!()

        // Assert
        assertEquals(1, locks)
    }
}

private class FakeVault : PhoneVaultInterface {
    var state: VaultState = CLOSED
    var rows = emptyList<VaultEntry>()

    /** What the next calls fail with. */
    var failure: PhoneVaultException? = null
    var progress = emptyList<Pair<ULong, ULong>>()
    var beforeList: suspend () -> Unit = {}
    var adding: suspend () -> Unit = {}
    val passphrases = mutableListOf<String>()
    val unlocked = mutableListOf<ListedVault>()
    val renamed = mutableListOf<Pair<String, String>>()
    var locks = 0

    private fun <T> answer(value: T): T = failure?.let { throw it } ?: value

    override suspend fun state() = answer(state)

    override suspend fun create(passphrase: String, name: String): String {
        passphrases += passphrase
        return answer(RECOVERY_KEY)
    }

    override suspend fun unlock(vault: ListedVault, passphrase: String) {
        passphrases += passphrase
        unlocked += vault
        answer(Unit)
    }

    override suspend fun unlockWithRecovery(vault: ListedVault, recoveryKey: String) = answer(Unit)

    override fun forgetKnownVault() = Unit

    override suspend fun list(folder: String): List<VaultEntry> {
        beforeList()
        return answer(rows)
    }

    override suspend fun createFolder(parent: String, name: String) = answer("folder")

    override suspend fun rename(entry: VaultEntry, name: String) {
        renamed += entry.nodeId to name
    }

    override suspend fun delete(entry: VaultEntry) = answer(Unit)

    override suspend fun addFile(folder: String, name: String, content: ForeignFileSource, progress: ProgressSink) {
        this.progress.forEach { (done, total) -> progress.onProgress(done, total) }
        adding()
        answer(Unit)
    }

    override suspend fun saveFile(entry: VaultEntry, target: ForeignDownloadSink, progress: ProgressSink) = answer(Unit)

    override fun lock() {
        locks++
    }
}

private class FakeVaultFront : VaultFront {
    var secret = false
    var chooses = true
    var closed = false

    override fun pickFile(answer: (PickedFile?) -> Unit) =
        answer(if (chooses) PickedFile("Medical records.zip", 5, NoContent) { closed = true } else null)

    override fun chooseTarget(name: String, answer: (ForeignDownloadSink?) -> Unit) = answer(NoContent)

    override fun securesScreen(secure: Boolean) {
        this.secret = secure
    }

    private object NoContent : ForeignFileSource, ForeignDownloadSink {
        override fun len() = 5UL

        override fun readAt(offset: ULong, len: UInt) = ByteArray(0)

        override fun identity() = FileIdentity(5UL, 0)

        override fun writeVerified(offset: ULong, bytes: ByteArray) = Unit

        override fun finish(verified: Boolean) = Unit
    }
}
