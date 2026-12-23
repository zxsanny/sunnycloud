package org.sunnycloud.backup

import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.util.concurrent.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import uniffi.mobile_vault.ListedVault
import uniffi.mobile_vault.PhoneVaultException
import uniffi.mobile_vault.PhoneVaultInterface
import uniffi.mobile_vault.VaultEntry
import uniffi.mobile_vault.VaultState
import uniffi.sync_core.ForeignDownloadSink
import uniffi.sync_core.ForeignFileSource
import uniffi.sync_core.ProgressSink
import uniffi.sync_core_proto.NodeKind

/** What the vault needs from the screen. Every answer comes on the main thread, null when the user chose nothing. */
interface VaultFront {
    fun pickFile(answer: (PickedFile?) -> Unit)

    fun chooseTarget(name: String, answer: (ForeignDownloadSink?) -> Unit)

    /** While [secure] Android makes no picture of the screen, also not for the list of open apps. */
    fun securesScreen(secure: Boolean)
}

/** A file of another app. It is opened with the first call of [content]; [close] ends every read and does not wait. */
class PickedFile(val name: String, val size: Long?, val content: ForeignFileSource, val close: () -> Unit)

/**
 * The Kotlin half of `contracts/17_android_app/vault_channel.md`. The vault itself is [vault]; this class knows which
 * rows the screen shows and which files are on their way. A passphrase and a recovery key are only passed through: they
 * are in no event, no error and no field. Fields are touched on the main thread only (see [Platform.runOnMain]).
 */
class VaultChannel(
    private val vault: PhoneVaultInterface,
    private val platform: Platform,
    private val front: VaultFront,
    private val suggestPassphrase: () -> String,
) : MethodChannel.MethodCallHandler, EventChannel.StreamHandler {
    /** [locks] is the channel's count when the file started: it belongs to the vault that was open then. */
    private class Transfer(val name: String, val adding: Boolean, val locks: Int) : ProgressSink {
        @Volatile var done = 0L
        @Volatile var total = 0L
        var job: Job? = null
        var changed: () -> Unit = {}

        override fun onProgress(done: ULong, total: ULong) {
            this.done = done.toLong()
            this.total = total.toLong()
            changed()
        }
    }

    // As in callCore: never go on inside the library's callback, on the library's thread.
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private var sink: EventChannel.EventSink? = null
    private var open = false
    private var screenShown = false
    private var recoveryKeyShown = false
    private val vaults = mutableMapOf<String, ListedVault>()
    private val entries = mutableMapOf<String, VaultEntry>()
    private val transfers = linkedMapOf<Long, Transfer>()
    private var lastTransfer = 0L

    /** How often a vault was locked. What began before the last lock is about a vault that is closed. */
    private var locks = 0

    /** Wipes the keys at once; files on their way end with `Locked`. Safe from any thread. */
    fun lock() {
        vault.lock()
        platform.runOnMain(::locked)
    }

    /** The Vault tab, in every state, and the recovery key make no picture (AZ-4729). */
    private fun secureWhileShown() = front.securesScreen(screenShown || recoveryKeyShown)

    private fun locked() {
        locks++
        entries.clear()
        open = false
        publish()
    }

    override fun onListen(arguments: Any?, events: EventChannel.EventSink) {
        sink = events
        publish()
    }

    override fun onCancel(arguments: Any?) {
        sink = null
    }

    private fun publish() {
        sink?.success(
            mapOf(
                VaultFields.OPEN to open,
                VaultFields.TRANSFERS to transfers.filterValues { it.locks == locks }.map { (id, transfer) ->
                    mapOf(
                        VaultFields.ID to id,
                        VaultFields.NAME to transfer.name,
                        VaultFields.ADDING to transfer.adding,
                        VaultFields.DONE to transfer.done,
                        VaultFields.TOTAL to transfer.total,
                    )
                },
            ),
        )
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        fun text(field: String) = requireNotNull((call.arguments as? Map<*, *>)?.get(field) as? String) { field }
        try {
            when (call.method) {
                VaultCommands.STATE -> answer(result, { vault.state() }, wire = ::state)
                VaultCommands.SUGGEST_PASSPHRASE -> answer(result, { suggestPassphrase() }) { it }
                VaultCommands.CREATE -> {
                    val (passphrase, name) = text(VaultFields.PASSPHRASE) to text(VaultFields.NAME)
                    answer(result, { vault.create(passphrase, name) }) { recoveryKey ->
                        recoveryKeyShown = true
                        secureWhileShown()
                        recoveryKey
                    }
                }
                VaultCommands.RECOVERY_KEY_CLOSED -> {
                    recoveryKeyShown = false
                    secureWhileShown()
                    result.success(null)
                }
                VaultCommands.SCREEN_SHOWN -> {
                    screenShown = requireNotNull((call.arguments as? Map<*, *>)?.get(VaultFields.SHOWN) as? Boolean) {
                        VaultFields.SHOWN
                    }
                    secureWhileShown()
                    result.success(null)
                }
                VaultCommands.UNLOCK -> {
                    val (listed, passphrase) = listed(text(VaultFields.ID)) to text(VaultFields.PASSPHRASE)
                    answer(result, { vault.unlock(listed, passphrase) }) { null }
                }
                VaultCommands.UNLOCK_WITH_RECOVERY -> {
                    val (listed, recoveryKey) = listed(text(VaultFields.ID)) to text(VaultFields.RECOVERY_KEY)
                    answer(result, { vault.unlockWithRecovery(listed, recoveryKey) }) { null }
                }
                VaultCommands.FORGET_KNOWN_VAULT -> {
                    vault.forgetKnownVault()
                    result.success(null)
                }
                VaultCommands.LIST -> list(text(VaultFields.FOLDER), result)
                VaultCommands.RENAME -> {
                    val (entry, name) = entry(text(VaultFields.ID)) to text(VaultFields.NAME)
                    answer(result, { vault.rename(entry, name) }) { null }
                }
                VaultCommands.DELETE -> {
                    val entry = entry(text(VaultFields.ID))
                    answer(result, { vault.delete(entry) }) { null }
                }
                VaultCommands.ADD_FILE -> add(text(VaultFields.FOLDER), result)
                VaultCommands.SAVE_FILE -> save(entry(text(VaultFields.ID)), result)
                VaultCommands.CANCEL_TRANSFER -> {
                    val id = (call.arguments as? Map<*, *>)?.get(VaultFields.ID) as? Number
                    transfers[requireNotNull(id) { VaultFields.ID }.toLong()]?.job?.cancel()
                    result.success(null)
                }
                VaultCommands.LOCK -> {
                    lock()
                    result.success(null)
                }
                else -> result.notImplemented()
            }
        } catch (e: PhoneVaultException) {
            reply(result, e)
        } catch (e: IllegalArgumentException) {
            result.error("Invalid", null, mapOf(VaultFields.FIELD to e.message))
        }
    }

    /** The row the screen means. Rows are known from the last listing of their folder, and no longer after a lock. */
    private fun entry(id: String) =
        entries[id] ?: throw if (open) PhoneVaultException.NotFound() else PhoneVaultException.Locked()

    /** The vault the screen means, as the last `state` listed it. */
    private fun listed(id: String) = vaults[id] ?: throw PhoneVaultException.NoVault()

    private fun state(state: VaultState): Map<String, Any?> {
        open = state is VaultState.Open
        publish()
        return when (state) {
            is VaultState.Closed -> {
                vaults.clear()
                state.vaults.associateByTo(vaults) { it.id }
                mapOf(
                    VaultFields.STATE to "closed",
                    VaultFields.VAULTS to state.vaults.map(::row),
                    VaultFields.MAX_FILE_BYTES to state.maxFileBytes.toLong(),
                )
            }
            is VaultState.Open -> {
                // The page of this vault stays after a lock, and opens it again without another listing.
                vaults[state.vault.id] = state.vault
                mapOf(
                    VaultFields.STATE to "open",
                    VaultFields.VAULT to row(state.vault),
                    VaultFields.ROOT to state.vault.root,
                )
            }
        }
    }

    private fun row(vault: ListedVault) = mapOf(
        VaultFields.ID to vault.id,
        VaultFields.NAME to vault.name,
        VaultFields.SHARED_BY to vault.sharedBy,
        VaultFields.READ_ONLY to vault.readOnly,
        VaultFields.IN_TRASH to vault.inTrash,
    )

    private fun list(folder: String, result: MethodChannel.Result, before: Int = locks) = answer(result, { vault.list(folder) }) { listed ->
        if (!open || locks != before) throw PhoneVaultException.Locked()
        entries.values.removeAll { it.parent == folder }
        listed.associateByTo(entries) { it.nodeId }
        listed.map {
            mapOf(
                VaultFields.ID to it.nodeId,
                VaultFields.FOLDER to (it.kind == NodeKind.FOLDER),
                VaultFields.NAME to it.name,
                VaultFields.PLAIN_NAME to it.plainName,
                VaultFields.SIZE to it.size?.toLong(),
                VaultFields.UPDATED_AT to it.updatedAt,
            )
        }
    }

    private fun add(folder: String, result: MethodChannel.Result) = front.pickFile { file ->
        if (file == null) return@pickFile reply(result, CancellationException())
        val about = mapOf(VaultFields.NAME to file.name, VaultFields.SIZE to file.size)
        transfer(Transfer(file.name, adding = true, locks), result, about, ended = file.close) {
            vault.addFile(folder, file.name, file.content, it)
        }
    }

    private fun save(entry: VaultEntry, result: MethodChannel.Result) {
        val name = entry.name ?: return reply(result, PhoneVaultException.FileDamaged())
        front.chooseTarget(name) { target ->
            if (target == null) return@chooseTarget reply(result, CancellationException())
            transfer(Transfer(name, adding = false, locks), result, mapOf(VaultFields.NAME to name)) {
                vault.saveFile(entry, target, it)
            }
        }
    }

    /** One file on its way; the command is answered when it has ended. */
    private fun transfer(
        transfer: Transfer,
        result: MethodChannel.Result,
        about: Map<String, Any?>,
        ended: () -> Unit = {},
        call: suspend (ProgressSink) -> Unit,
    ) {
        val id = ++lastTransfer
        transfers[id] = transfer
        transfer.changed = { platform.runOnMain(::publish) }
        transfer.job = answer(result, { call(transfer) }, about, { ended(); transfers.remove(id); publish() }) { null }
        publish()
    }

    /**
     * Runs [call] away from the main thread and answers [result] on it, after [ended], with what [wire] makes of the
     * outcome. `ATOMIC`: also a file that is cancelled at once gets its answer.
     */
    @OptIn(ExperimentalCoroutinesApi::class)
    private fun <T> answer(
        result: MethodChannel.Result,
        call: suspend () -> T,
        about: Map<String, Any?> = emptyMap(),
        ended: () -> Unit = {},
        wire: (T) -> Any?,
    ): Job {
        val before = locks
        return scope.launch(start = CoroutineStart.ATOMIC) {
            val outcome = runCatching { call() }
            platform.runOnMain {
                ended()
                outcome.mapCatching(wire).fold(
                    onSuccess = result::success,
                    onFailure = {
                        val now = it is PhoneVaultException.Locked && locks == before
                        if (now || it is PhoneVaultException.NotSignedIn) locked()
                        reply(result, it, about)
                    },
                )
            }
        }
    }

    private fun reply(result: MethodChannel.Result, error: Throwable, about: Map<String, Any?> = emptyMap()) {
        val details = about + when (error) {
            is PhoneVaultException.UpgradeRequired -> mapOf(VaultFields.MESSAGE to error.userMessage)
            is PhoneVaultException.FileTooLarge -> mapOf(VaultFields.LIMIT to error.limit.toLong())
            is PhoneVaultException.NameTooLong -> mapOf(VaultFields.LIMIT to error.limit.toLong())
            else -> emptyMap()
        }
        result.error(nameOf(error), null, details)
    }

    /** The error names of the contract; the build shortens class names, so each one is written out. */
    private fun nameOf(error: Throwable): String = when (error) {
        is PhoneVaultException -> when (error) {
            is PhoneVaultException.NotSignedIn -> "NotSignedIn"
            is PhoneVaultException.ServerUnreachable -> "ServerUnreachable"
            is PhoneVaultException.UpgradeRequired -> "UpgradeRequired"
            is PhoneVaultException.NotOffered -> "NotOffered"
            is PhoneVaultException.NoVault -> "NoVault"
            is PhoneVaultException.ReadOnly -> "ReadOnly"
            is PhoneVaultException.Locked -> "Locked"
            is PhoneVaultException.PassphraseTooShort -> "PassphraseTooShort"
            is PhoneVaultException.PassphraseTooWeak -> "PassphraseTooWeak"
            is PhoneVaultException.WrongPassphrase -> "WrongPassphrase"
            is PhoneVaultException.RecoveryKeyIncomplete -> "RecoveryKeyIncomplete"
            is PhoneVaultException.WrongRecoveryKey -> "WrongRecoveryKey"
            is PhoneVaultException.NotTheKnownVault -> "NotTheKnownVault"
            is PhoneVaultException.VaultDamaged -> "VaultDamaged"
            is PhoneVaultException.VaultTooNew -> "VaultTooNew"
            is PhoneVaultException.OutOfMemory -> "OutOfMemory"
            is PhoneVaultException.NameNotAllowed -> "NameNotAllowed"
            is PhoneVaultException.NameTooLong -> "NameTooLong"
            is PhoneVaultException.NameTaken -> "NameTaken"
            is PhoneVaultException.FileTooLarge -> "FileTooLarge"
            is PhoneVaultException.FileDamaged -> "FileDamaged"
            is PhoneVaultException.FileUnreadable -> "FileUnreadable"
            is PhoneVaultException.SaveFailed -> "SaveFailed"
            is PhoneVaultException.PhoneFull -> "PhoneFull"
            is PhoneVaultException.NotFound -> "NotFound"
            is PhoneVaultException.ChangedMeanwhile -> "ChangedMeanwhile"
            is PhoneVaultException.AccountFull -> "AccountFull"
            is PhoneVaultException.ServerFull -> "ServerFull"
            is PhoneVaultException.Failed -> "Failed"
        }
        is CancellationException -> "Cancelled"
        else -> {
            platform.logError("unexpected failure on the vault channel", error)
            "Failed"
        }
    }
}
