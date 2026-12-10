package org.sunnycloud.backup

import java.net.URI
import java.net.URISyntaxException
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import uniffi.mobile_backup.BackupCoreInterface

/**
 * The phone's half of the browser sign-in (ADR-008): the secrets of one attempt, and the check of what comes back.
 * Any app or page can send the return address, so nothing is asked of the server until the return carries the `state`
 * of the attempt in progress. The attempt lives in memory only; when Android ends the app meanwhile, the user starts
 * again.
 */
class SignIn(private val core: BackupCoreInterface) {
    private class Attempt(val serverUrl: String, val deviceLabel: String, val state: String, val verifier: String)

    /** What the browser is given; the verifier stays here. */
    class Request(val state: String, val challenge: String)

    private val random = SecureRandom()
    private var attempt: Attempt? = null

    /** Starts an attempt; one still open is given up. */
    @Synchronized
    fun begin(serverUrl: String, deviceLabel: String): Request {
        val started = Attempt(serverUrl, deviceLabel, state = secret(), verifier = secret())
        attempt = started
        val digest = MessageDigest.getInstance("SHA-256").digest(started.verifier.toByteArray())
        return Request(started.state, BASE64.encodeToString(digest))
    }

    /**
     * The address the browser came back with. False when it is not the answer to the open attempt, which then stays
     * open. Otherwise the code is exchanged once and [done] gets the outcome on a pool thread.
     */
    fun returned(address: String?, done: (Result<Unit>) -> Unit): Boolean {
        val (accepted, code) = accept(address) ?: return false
        callCore({ core.exchangeCode(accepted.serverUrl, code, accepted.verifier, accepted.deviceLabel) }, done)
        return true
    }

    @Synchronized
    private fun accept(address: String?): Pair<Attempt, String>? {
        val open = attempt ?: return null
        val query = queryOf(address) ?: return null
        val state = query["state"]?.singleOrNull() ?: return null
        val code = query["code"]?.singleOrNull() ?: return null
        val expected = MessageDigest.isEqual(state.toByteArray(), open.state.toByteArray())
        if (!expected || !CODE.matches(code)) return null
        attempt = null
        return open to code
    }

    /** The parameters of the return address; null for any other address. Neither secret needs percent-encoding. */
    private fun queryOf(address: String?): Map<String, List<String>>? {
        if (address == null || address.length > MAX_ADDRESS) return null
        val uri = try {
            URI(address)
        } catch (e: URISyntaxException) {
            return null
        }
        if (uri.scheme != SCHEME || uri.authority != HOST || !uri.rawPath.isNullOrEmpty()) return null
        return uri.rawQuery.orEmpty().split('&').groupBy({ it.substringBefore('=') }, { it.substringAfter('=', "") })
    }

    private fun secret() = BASE64.encodeToString(ByteArray(SECRET_BYTES).also(random::nextBytes))

    private companion object {
        /** The same as the intent filter of [AuthReturn]. */
        const val SCHEME = "sunnycloud"
        const val HOST = "auth"
        const val SECRET_BYTES = 32
        const val MAX_ADDRESS = 2048
        val CODE = Regex("[A-Za-z0-9._~-]{1,256}")
        val BASE64: Base64.Encoder = Base64.getUrlEncoder().withoutPadding()
    }
}
