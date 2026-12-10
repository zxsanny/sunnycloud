package org.sunnycloud.backup

import java.security.MessageDigest
import java.util.Base64
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Which browser return becomes a code exchange (AZ-3992 AC-1). */
class SignInTest {
    private val exchanges = mutableListOf<List<String>>()
    private val signIn = SignIn(FakeCore().apply { onExchange = { synchronized(exchanges) { exchanges += it } } })
    private val server = "https://cloud.example.org"

    private fun returned(address: String?): Boolean {
        val done = CompletableFuture<Result<Unit>>()
        val accepted = signIn.returned(address, done::complete)
        if (accepted) done.get(5, TimeUnit.SECONDS).getOrThrow()
        return accepted
    }

    @Test
    fun the_return_of_the_open_attempt_is_exchanged_once_with_the_verifier_of_its_challenge() {
        // Arrange
        val request = signIn.begin(server, "Pixel 9")
        val address = "sunnycloud://auth?code=C1&state=${request.state}&extra=1"

        // Act
        val answers = listOf(returned(address), returned(address))

        // Assert
        assertEquals(listOf(true, false), answers)
        val (usedServer, code, verifier, label) = exchanges.single()
        assertEquals(listOf(server, "C1", "Pixel 9"), listOf(usedServer, code, label))
        val digest = MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray())
        assertEquals(request.challenge, Base64.getUrlEncoder().withoutPadding().encodeToString(digest))
        assertTrue("RFC 7636 asks for 43 to 128 characters", verifier.length in 43..128)
    }

    @Test
    fun a_wrong_return_asks_nothing_of_the_server_and_leaves_the_attempt_open() {
        // Arrange
        val state = signIn.begin(server, "Pixel 9").state
        val wrong = listOf(
            null,
            "",
            "not a uri %%",
            "sunnycloud://auth",
            "sunnycloud://auth?code=C1",
            "sunnycloud://auth?code=C1&state=other",
            "sunnycloud://auth?code=C1&state=",
            "sunnycloud://auth?state=$state",
            "sunnycloud://auth?code=&state=$state",
            "sunnycloud://auth?code=C1&code=C2&state=$state",
            "sunnycloud://auth?code=C1&state=$state&state=other",
            "sunnycloud://auth?code=C%201&state=$state",
            "sunnycloud://auth?code=${"a".repeat(257)}&state=$state",
            "sunnycloud://auth?code=C1&state=$state&pad=${"a".repeat(3000)}",
            "sunnycloud://other?code=C1&state=$state",
            "sunnycloud://auth/path?code=C1&state=$state",
            "https://auth?code=C1&state=$state",
            "sunnycloud:auth?code=C1&state=$state",
        )

        // Act
        val accepted = wrong.filter { returned(it) }

        // Assert
        assertEquals(emptyList<String?>(), accepted)
        assertEquals(emptyList<List<String>>(), exchanges)
        assertTrue("the attempt is still open", returned("sunnycloud://auth?code=C1&state=$state"))
    }

    @Test
    fun a_return_without_an_attempt_or_of_a_given_up_one_is_refused() {
        // Arrange
        val none = returned("sunnycloud://auth?code=C1&state=")
        val first = signIn.begin(server, "Pixel 9")
        val second = signIn.begin(server, "Pixel 9")

        // Act
        val old = returned("sunnycloud://auth?code=C1&state=${first.state}")

        // Assert
        assertFalse(none)
        assertFalse(old)
        assertNotEquals(first.state, second.state)
        assertNotEquals(first.challenge, second.challenge)
    }
}
