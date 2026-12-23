// The vault through the generated Kotlin bindings on a JVM (AZ-4014 AC-2, AC-3, AC-5): the results that the native
// tests expect for the same cases, and the known-answer vectors (AZ-4015). Compiled with the generated vault_core.kt and run by
// vault-core/ci/vault-core-ci.sh uniffi.
package uniffi.vault_core

private const val PASSPHRASE = "correct horse battery staple wagon"
private const val LIMIT = 104_857_600uL
private const val CHUNK = 1 shl 20

private inline fun <reified T : VaultException> refused(what: String, call: () -> Unit): T {
    try {
        call()
    } catch (error: VaultException) {
        check(error is T) { "$what: ${T::class.simpleName} expected, got $error" }
        return error
    }
    error("$what: ${T::class.simpleName} expected, got a result")
}

/** Passes `input` through `stream` in chunks and finishes it. */
private fun pass(stream: FileStream, input: ByteArray): ByteArray {
    val size = stream.chunkSize().toInt()
    var output = ByteArray(0)
    var from = 0
    do {
        val to = minOf(from + size, input.size)
        output += stream.nextChunk(input.copyOfRange(from, to))
        from = to
    } while (from < input.size)
    stream.finish()
    return output
}

private class Sealed(val id: FileId, val envelope: String, val bytes: ByteArray)

private fun seal(vault: OpenVault, content: ByteArray): Sealed {
    val id = newFileId()
    val stream = vault.beginEncrypt(id, content.size.toULong(), LIMIT)
    return Sealed(id, stream.envelope(), pass(stream, content))
}

private fun open(vault: OpenVault, id: FileId, envelope: String, bytes: ByteArray) =
    pass(vault.beginDecrypt(id, envelope), bytes)

private fun contentOf(size: Int) = ByteArray(size) { (it * 31 + size).toByte() }

private fun filesComeBack(vault: OpenVault) {
    for (size in listOf(0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK, 4 * CHUNK + 1)) {
        val content = contentOf(size)
        val sealed = seal(vault, content)
        val opened = open(vault, sealed.id, sealed.envelope, sealed.bytes)
        check(opened.contentEquals(content)) { "$size bytes did not come back" }
        check(sealed.bytes.size == size + 16 * maxOf(1, (size + CHUNK - 1) / CHUNK)) { "$size: one tag per chunk" }
    }
}

private fun swapsAreRefused(vault: OpenVault, other: OpenVault) {
    val one = seal(vault, contentOf(1000))
    val two = seal(vault, contentOf(1000))
    refused<VaultException.WrappedKeyRejected>("the envelope of another file") {
        open(vault, one.id, two.envelope, two.bytes)
    }
    refused<VaultException.WrappedKeyRejected>("a file of another vault") {
        open(other, one.id, one.envelope, one.bytes)
    }
    val swapped = refused<VaultException.ChunkAuthFailed>("the content of another file") {
        open(vault, one.id, one.envelope, two.bytes)
    }
    check(swapped.index == 0u) { "the first chunk is refused, not ${swapped.index}" }
    refused<VaultException.Truncated>("a cut file") {
        open(vault, one.id, one.envelope, one.bytes.copyOf(999))
    }
    refused<VaultException.TooLarge>("a file above the limit") { vault.beginEncrypt(one.id, 2uL, 1uL) }
}

private fun namesComeBack(vault: OpenVault) {
    val id = newFileId()
    val content = contentOf(10)
    val stream = vault.beginEncrypt(id, 10uL, LIMIT)
    val bytes = pass(stream, content)
    val file = vault.openName(vault.sealFileName("Звіт.pdf", id) + " (conflict copy)", EntryKind.FILE)
    check(file.name == "Звіт.pdf" && file.serverSuffix == " (conflict copy)") { "file name: $file" }
    check(open(vault, file.fileId!!, stream.envelope(), bytes).contentEquals(content)) { "the id in the name" }
    val sealed = vault.sealFolderName("Папери")
    val folder = vault.openName(sealed, EntryKind.FOLDER)
    check(folder.name == "Папери" && folder.fileId == null) { "folder name: $folder" }
    refused<VaultException.NameRejected>("a folder as a file") { vault.openName(sealed, EntryKind.FILE) }
}

private fun passphraseChange(created: CreatedVault, other: CreatedVault) {
    val known = created.vault.known()
    val changed = created.vault.rewrapHeader(created.headerBytes, "another horse battery staple wagon", known)
    unlock(changed.headerBytes, "another horse battery staple wagon", known).lock()
    unlockWithRecovery(changed.headerBytes, created.recoveryKey, changed.known).lock()
    val older = refused<VaultException.HeaderRolledBack>("the header before the change") {
        unlock(created.headerBytes, PASSPHRASE, changed.known)
    }
    check(older.seen == 1uL && older.pinned == 2uL) { "counters: $older" }
    refused<VaultException.NotTheKnownVault>("another vault with the same passphrase") {
        unlock(other.headerBytes, PASSPHRASE, known)
    }
}

/** Owner decision D48: at most 128 MiB on a phone. The allowed one runs the derivation and then does not open. */
private fun memoryCap(header: ByteArray) {
    fun asking(kib: Int) = header.copyOf().also {
        for (place in 0..3) it[25 + place] = (kib ushr (24 - 8 * place)).toByte()
    }
    refused<VaultException.WrongPassphraseOrTampered>("128 MiB") { unlock(asking(131_072), PASSPHRASE, null) }
    val above = refused<VaultException.ParamsOutOfBounds>("128 MiB and 1 KiB") {
        unlock(asking(131_073), PASSPHRASE, null)
    }
    check(above.`field` == ParamField.M_COST) { "the memory is named: $above" }
}

private fun lockClosesEverything(vault: OpenVault) {
    val id = newFileId()
    val encrypting = vault.beginEncrypt(id, 5uL, LIMIT)
    val decrypting = vault.beginDecrypt(id, encrypting.envelope())
    vault.lock()
    refused<VaultException.Closed>("a locked vault") { vault.name() }
    refused<VaultException.Closed>("a file being encrypted") { encrypting.nextChunk(ByteArray(5)) }
    refused<VaultException.Closed>("a file being decrypted") { decrypting.nextChunk(ByteArray(21)) }
}

/** The texts of `vectors/vault-v1.json`, which an implementation without any code of this library wrote. */
private class Vectors(private val json: String) {
    /** The first `field` after the text `"section"`. */
    fun text(section: String, field: String): String {
        val from = json.indexOf("\"$section\"")
        // Runs of plain characters, possessive: one step for each character overflows the stack on a sealed name.
        val found = Regex("\"$field\": \"([^\"\\\\]*+(?:\\\\.[^\"\\\\]*+)*+)\"").find(json, from)
        val quoted = checkNotNull(found) { "no $field in $section" }.groupValues[1]
        return Regex("""\\(?:u([0-9a-f]{4})|(.))""").replace(quoted) {
            it.groupValues[2].ifEmpty { it.groupValues[1].toInt(16).toChar().toString() }
        }
    }

    fun bytes(section: String, field: String) = text(section, field).hexToByteArray()
}

private fun theVectorsOpen(vectors: Vectors) {
    val vault = unlock(vectors.bytes("vault", "header"), vectors.text("vault", "passphrase"), null)
    val changed = vectors.bytes("changed_vault", "header")
    val later = unlock(changed, vectors.text("changed_vault", "passphrase"), vault.known())
    val recovered = unlockWithRecovery(changed, vectors.text("vault", "recovery_key"), later.known())
    for (open in listOf(vault, later, recovered)) {
        check(open.name() == vectors.text("vault", "vault_name")) { "the vault's name: ${open.name()}" }
    }
    for (name in listOf("a file", "the longest name", "a folder")) {
        val kind = if (name == "a folder") EntryKind.FOLDER else EntryKind.FILE
        val opened = vault.openName(vectors.text(name, "sealed"), kind)
        check(opened.name == vectors.text(name, "text")) { "$name: $opened" }
    }
    val id = checkNotNull(vault.openName(vectors.text("a file", "sealed"), EntryKind.FILE).fileId)
    val empty = open(vault, id, vectors.text("empty", "client_meta"), vectors.bytes("empty", "last_tag"))
    check(empty.isEmpty()) { "the empty file" }
}

fun main(arguments: Array<String>) {
    theVectorsOpen(Vectors(java.io.File(arguments.single()).readText()))
    refused<VaultException.TooShort>("11 characters") { checkPassphrase("abcdefghijk") }
    checkPassphrase(generatePassphrase())
    val created = createVault(PASSPHRASE, "Papers")
    val other = createVault(PASSPHRASE, "")
    val vault = unlock(created.headerBytes, PASSPHRASE, created.vault.known())
    check(vault.name() == "Papers") { "the vault's name: ${vault.name()}" }

    filesComeBack(vault)
    swapsAreRefused(vault, other.vault)
    namesComeBack(vault)
    passphraseChange(created, other)
    memoryCap(created.headerBytes)
    lockClosesEverything(vault)
    println("[vault-uniffi-kotlin] PASS: vectors, files, swaps, names, passphrase change, memory cap, lock")
}
