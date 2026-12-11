package org.sunnycloud.backup

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.mobile_backup.BackupCore
import uniffi.mobile_backup.ServerCheck
import uniffi.mobile_backup.libraryVersion

/** The packaged library of the device's ABI, loaded through JNA in the app process (AZ-4002 AC-1). */
@RunWith(AndroidJUnit4::class)
class BackupCoreInstrumentedTest {
    @Test
    fun the_packaged_library_answers_status_without_a_server() {
        // Arrange
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val directory = context.cacheDir.resolve("backup-core-instrumented").apply { mkdirs() }
        val core = BackupCore(directory.path, "1.0.0", TokenVault(directory.resolve("session")), PhoneTrustStore())

        // Act
        val status = core.status()

        // Assert
        assertTrue(libraryVersion().isNotEmpty())
        assertEquals(0UL, status.visible)
        core.close()
        directory.deleteRecursively()
    }

    @Test
    fun the_trust_store_initialises_in_the_app_process() {
        // Arrange
        val context = InstrumentationRegistry.getInstrumentation().targetContext

        // Act / Assert
        assertTrue(TlsTrustBridge.nativeInit(context))
    }

    /** Needs `-e serverUrl <https address>` (tests/run.sh --profile android-emu); without a server it does not run. */
    @Test
    fun the_library_reaches_a_server_whose_certificate_authority_the_user_added() {
        // Arrange
        val url = InstrumentationRegistry.getArguments().getString("serverUrl")
        assumeTrue("no serverUrl argument", url != null)
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        assertTrue(TlsTrustBridge.nativeInit(context))
        val directory = context.cacheDir.resolve("backup-core-server").apply { mkdirs() }
        val core = BackupCore(directory.path, "1.0.0", TokenVault(directory.resolve("session")), PhoneTrustStore())
        val answered = CompletableFuture<ServerCheck>()

        // Act
        callCore({ core.setServer(url!!) }) { it.fold(answered::complete, answered::completeExceptionally) }

        // Assert
        assertNotNull(answered.get(60, TimeUnit.SECONDS))
        core.close()
        directory.deleteRecursively()
    }
}
