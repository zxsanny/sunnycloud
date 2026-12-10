package org.sunnycloud.backup

import java.nio.ByteBuffer
import java.security.MessageDigest
import uniffi.mobile_backup.ChangeToken

/**
 * A place in the order of MediaStore's changes: the generation of a row and its id, because one generation can hold
 * several rows. Generations mean something only within one [version] of the MediaStore database; after a rebuild or an
 * upgrade of it they start over, and so does the listing. The core keeps the bytes and never reads them.
 */
class PhotoToken private constructor(private val version: ByteArray, val generation: Long, val id: Long) {
    fun bytes(): ChangeToken =
        ByteBuffer.allocate(SIZE).put(version).putLong(generation).putLong(id).array()

    companion object {
        private const val VERSION_BYTES = 8
        private const val SIZE = VERSION_BYTES + 2 * Long.SIZE_BYTES

        fun of(version: String, generation: Long, id: Long) = PhotoToken(digest(version), generation, id)

        /** The place to go on from; the beginning for an empty token or one of another database. */
        fun after(token: ChangeToken, version: String): PhotoToken {
            val current = digest(version)
            if (token.size != SIZE || !token.copyOf(VERSION_BYTES).contentEquals(current)) return PhotoToken(current, -1, -1)
            val place = ByteBuffer.wrap(token, VERSION_BYTES, SIZE - VERSION_BYTES)
            return PhotoToken(current, place.getLong(), place.getLong())
        }

        private fun digest(version: String) =
            MessageDigest.getInstance("SHA-256").digest(version.toByteArray()).copyOf(VERSION_BYTES)
    }
}
