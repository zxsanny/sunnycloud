package org.sunnycloud.backup

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import uniffi.mobile_backup.SessionStore
import uniffi.mobile_backup.SessionStoreException
import uniffi.mobile_backup.StoredSession
import uniffi.sync_core.Credential

/**
 * The only place of the tokens (RESTRICT-33): one file in the no-backup directory, encrypted with a key that never
 * leaves the Android Keystore. The server address and the device label are in the same record, so a token is never used
 * with another server. The process has one vault; it keeps the record in memory, because the core asks before every
 * request. [changed] is called after a sign-in or a sign-out, not after a rotation.
 */
class TokenVault(
    private val file: File,
    private val key: () -> SecretKey = ::keystoreKey,
    private val log: (String, Throwable) -> Unit = { message, cause -> Log.e(TAG, message, cause) },
    private val changed: () -> Unit = {},
) : SessionStore {
    private var known: StoredSession? = null
    private var read = false

    @Synchronized
    override fun load(): StoredSession? {
        if (!read) {
            known = guarded("read") { if (file.exists()) decode(file.readBytes()) else null }
            read = true
        }
        return known
    }

    override fun save(session: StoredSession) {
        val signedIn = synchronized(this) {
            guarded("write") { replaceFile(encode(session)) }
            val first = known == null
            known = session
            read = true
            first
        }
        if (signedIn) changed()
    }

    override fun clear() {
        synchronized(this) {
            guarded("remove") { Files.deleteIfExists(file.toPath()) }
            known = null
            read = true
        }
        changed()
    }

    /** The new file is on the disk before it takes the old one's place: a kill leaves one whole record or the other. */
    private fun replaceFile(bytes: ByteArray) {
        val temporary = File(file.parentFile, file.name + ".tmp")
        FileOutputStream(temporary).use {
            it.write(bytes)
            it.fd.sync()
        }
        Files.move(temporary.toPath(), file.toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
    }

    private fun encode(session: StoredSession): ByteArray {
        val plain = ByteArrayOutputStream()
        DataOutputStream(plain).use {
            it.writeUTF(session.serverUrl)
            it.writeUTF(session.deviceLabel)
            it.writeUTF(session.credential.access)
            it.writeUTF(checkNotNull(session.credential.refresh) { "a phone session has a refresh token" })
        }
        val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, key()) }
        return cipher.iv + cipher.doFinal(plain.toByteArray())
    }

    /** `null` for a record this key cannot open (a damaged file, a lost key): the user signs in again. */
    private fun decode(bytes: ByteArray): StoredSession? {
        if (bytes.size < IV_BYTES + TAG_BITS / 8) {
            log("the stored session is cut short; a new sign-in is needed", IOException("${bytes.size} bytes"))
            return null
        }
        val plain = try {
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, bytes, 0, IV_BYTES))
            cipher.doFinal(bytes, IV_BYTES, bytes.size - IV_BYTES)
        } catch (e: AEADBadTagException) {
            log("the stored session cannot be opened; a new sign-in is needed", e)
            return null
        }
        return DataInputStream(ByteArrayInputStream(plain)).use {
            StoredSession(it.readUTF(), it.readUTF(), Credential(it.readUTF(), it.readUTF()))
        }
    }

    private fun <T> guarded(what: String, step: () -> T): T = try {
        step()
    } catch (e: IOException) {
        throw failed(what, e)
    } catch (e: GeneralSecurityException) {
        throw failed(what, e)
    }

    private fun failed(what: String, cause: Exception): SessionStoreException {
        log("could not $what the stored session", cause)
        return SessionStoreException.Failed()
    }

    companion object {
        private const val TAG = "TokenVault"
        private const val KEYSTORE = "AndroidKeyStore"
        private const val KEY_ALIAS = "session"
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
        private const val IV_BYTES = 12
        private const val TAG_BITS = 128

        private fun keystoreKey(): SecretKey {
            val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
            (store.getKey(KEY_ALIAS, null) as SecretKey?)?.let { return it }
            val purposes = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
            val spec = KeyGenParameterSpec.Builder(KEY_ALIAS, purposes)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
            return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE).apply { init(spec) }.generateKey()
        }
    }
}
