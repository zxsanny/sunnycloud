package org.sunnycloud.backup

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.mobile_backup.BackupCore
import uniffi.mobile_vault.PhoneVault
import uniffi.mobile_vault.PhoneVaultException

/** The one library of the v1.2 app holds the uploader and the vault (AZ-4025 AC-1, AC-5). */
@RunWith(AndroidJUnit4::class)
class VaultLibraryTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    @Test
    fun the_library_in_the_app_opens_the_vectors_of_the_vault() {
        // Arrange
        val vectors = instrumentation.targetContext.cacheDir.resolve("vault-v1.json")
        instrumentation.context.assets.open("vault-v1.json").use { input ->
            vectors.outputStream().use { input.copyTo(it) }
        }

        // Act, Assert: the same checks as on the JVM (vault-core/tests/uniffi/kotlin/Vault.kt); the first failure throws.
        uniffi.vault_core.main(arrayOf(vectors.path))
        vectors.delete()
    }

    @Test
    fun the_vault_uses_the_sign_in_of_the_backup() {
        // Arrange: nobody is signed in.
        val directory = instrumentation.targetContext.cacheDir.resolve("vault-library-test")
        check(directory.mkdirs())
        val core = BackupCore(directory.path, "1.0.0", TokenVault(File(directory, "session")), PhoneTrustStore())
        val vault = PhoneVault(core, File(directory, "vault").path)

        // Act, Assert
        assertThrows(PhoneVaultException.NotSignedIn::class.java) { runBlocking { vault.state() } }
        vault.close()
        core.close()
        directory.deleteRecursively()
    }
}
