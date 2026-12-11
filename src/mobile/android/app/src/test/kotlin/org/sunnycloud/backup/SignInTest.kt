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

    private var done = CompletableFuture<Result<Unit>>()

    private fun begin(): SignIn.Request {
        val outcome = CompletableFuture<Result<Unit>>().also { done = it }
        return signIn.begin(server, "Pixel 9") { check(outcome.complete(it)) { "an attempt ended twice" } }
    }

    private fun returned(address: String?): Boolean {
        val accepted = signIn.returned(address)
        if (accepted) done.get(5, TimeUnit.SECONDS).getOrThrow()
        return accepted
    }

    @Test
    fun the_return_of_the_open_attempt_is_exchanged_once_with_the_verifier_of_its_challenge() {
        // Arrange
        val request = begin()
        val address = "com.zxsanny.drive://auth?code=C1&state=${request.state}&extra=1"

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
        val state = begin().state
        val wrong = listOf(
            null,
            "",
            "not a uri %%",
            "com.zxsanny.drive://auth",
            "com.zxsanny.drive://auth?code=C1",
            "com.zxsanny.drive://auth?code=C1&state=other",
            "com.zxsanny.drive://auth?code=C1&state=",
            "com.zxsanny.drive://auth?state=$state",
            "com.zxsanny.drive://auth?error=access_denied&state=other",
            "com.zxsanny.drive://auth?error=access_denied&code=C%201&state=$state",
            "sunnycloud://auth?code=C1&state=$state",
            "com.zxsanny.drive://auth?code=&state=$state",
            "com.zxsanny.drive://auth?code=C1&code=C2&state=$state",
            "com.zxsanny.drive://auth?code=C1&state=$state&state=other",
            "com.zxsanny.drive://auth?code=C%201&state=$state",
            "com.zxsanny.drive://auth?code=${"a".repeat(257)}&state=$state",
            "com.zxsanny.drive://auth?code=C1&state=$state&pad=${"a".repeat(3000)}",
            "com.zxsanny.drive://other?code=C1&state=$state",
            "com.zxsanny.drive://auth/path?code=C1&state=$state",
            "https://auth?code=C1&state=$state",
            "com.zxsanny.drive:auth?code=C1&state=$state",
        )

        // Act
        val accepted = wrong.filter { returned(it) }

        // Assert
        assertEquals(emptyList<String?>(), accepted)
        assertEquals(emptyList<List<String>>(), exchanges)
        assertTrue("the attempt is still open", returned("com.zxsanny.drive://auth?code=C1&state=$state"))
    }

    @Test
    fun a_return_without_an_attempt_or_of_a_given_up_one_is_refused() {
        // Arrange
        val none = returned("com.zxsanny.drive://auth?code=C1&state=")
        val first = begin()
        val second = begin()

        // Act
        val old = returned("com.zxsanny.drive://auth?code=C1&state=${first.state}")

        // Assert
        assertFalse(none)
        assertFalse(old)
        assertNotEquals(first.state, second.state)
        assertNotEquals(first.challenge, second.challenge)
    }

    @Test
    fun an_attempt_without_a_code_ends_as_cancelled_and_exchanges_nothing() {
        // Arrange
        val ends = listOf<(SignIn.Request) -> Unit>(
            { assertTrue(signIn.returned("com.zxsanny.drive://auth?error=access_denied&state=${it.state}")) },
            { signIn.cancel() },
            { signIn.begin(server, "Pixel 9") {} },
        )

        // Act
        val outcomes = ends.map { end ->
            end(begin())
            done.get(5, TimeUnit.SECONDS).exceptionOrNull()
        }
        signIn.cancel()

        // Assert
        assertTrue(outcomes.toString(), outcomes.all { it is SignInCancelled })
        assertEquals(emptyList<List<String>>(), exchanges)
    }
}
