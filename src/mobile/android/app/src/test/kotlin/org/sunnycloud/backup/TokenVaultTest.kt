package org.sunnycloud.backup

import java.io.File
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import uniffi.mobile_backup.SessionStoreException
import uniffi.mobile_backup.StoredSession
import uniffi.sync_core.Credential

/** The rules of the vault over a software key (AZ-3992 AC-2, AC-4, AC-6); the Keystore key needs a phone. */
class TokenVaultTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val file get() = File(folder.root, "session")
    private var key = newKey()
    private var changes = 0

    private fun newKey(): SecretKey = KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()

    /** A new vault over the same file is what a restarted app has. */
    private fun vault(path: File = file) = TokenVault(path, key = { key }, log = { _, _ -> }, changed = { changes++ })

    private fun session(number: Int) =
        StoredSession("https://cloud.example.org", "Pixel ї", Credential("access-$number", "refresh-$number"))

    @Test
    fun a_saved_session_is_read_whole_after_a_restart_and_is_not_readable_in_the_file() {
        // Arrange
        vault().save(session(1))

        // Act
        val restarted = vault().load()

        // Assert
        assertEquals(session(1), restarted)
        val text = file.readBytes().toString(Charsets.ISO_8859_1)
        assertEquals(emptyList<String>(), listOf("access-1", "refresh-1", "cloud.example").filter { it in text })
    }

    @Test
    fun a_rotation_replaces_the_tokens_and_is_not_announced_as_a_change() {
        // Arrange
        val vault = vault()
        vault.save(session(1))

        // Act
        vault.save(session(2))

        // Assert
        assertEquals(session(2), vault().load())
        assertEquals("one change: the sign-in", 1, changes)
    }

    @Test
    fun a_clear_removes_the_file_and_announces_the_change() {
        // Arrange
        val vault = vault()
        vault.save(session(1))

        // Act
        vault.clear()

        // Assert
        assertFalse(file.exists())
        assertNull(vault.load())
        assertEquals(2, changes)
    }

    @Test
    fun a_record_of_a_lost_key_or_a_damaged_file_reads_as_signed_out_and_a_new_sign_in_works() {
        // Arrange
        vault().save(session(1))
        val whole = file.readBytes()
        val cut = listOf(0, 5, whole.size - 1).map { whole.copyOf(it) }
        val flipped = whole.clone().also { it[whole.size / 2] = (it[whole.size / 2] + 1).toByte() }

        // Act
        val damaged = (cut + flipped).map {
            file.writeBytes(it)
            vault().load()
        }
        file.writeBytes(whole)
        key = newKey()
        val lost = vault()
        val afterLoss = lost.load()
        lost.save(session(2))

        // Assert
        assertEquals(listOf(null, null, null, null), damaged)
        assertNull(afterLoss)
        assertEquals(session(2), vault().load())
    }

    @Test
    fun a_write_that_fails_is_an_error_and_keeps_the_session_before() {
        // Arrange
        val vault = vault()
        vault.save(session(1))
        assertTrue(File(folder.root, "session.tmp").mkdir())

        // Act
        assertThrows(SessionStoreException.Failed::class.java) { vault.save(session(2)) }

        // Assert
        assertEquals(session(1), vault.load())
        assertEquals(session(1), vault().load())
    }
}
