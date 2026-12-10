package org.sunnycloud.backup

import org.junit.Assert.assertEquals
import org.junit.Test

/** Where a listing goes on: the core hands back the token of the last row it stored (AZ-3993). */
class PhotoTokenTest {
    private val version = "14:5f0c"
    private val token = PhotoToken.of(version, 812, 41).bytes()

    private fun placeAfter(bytes: ByteArray, version: String) = PhotoToken.after(bytes, version).let { it.generation to it.id }

    @Test
    fun a_listing_goes_on_after_the_row_of_its_token() {
        assertEquals(812L to 41L, placeAfter(token, version))
    }

    @Test
    fun a_listing_starts_over_without_a_token_or_with_one_of_another_media_database() {
        // Arrange
        val start = -1L to -1L

        // Act
        val places = listOf(
            placeAfter(ByteArray(0), version),
            placeAfter(token, "14:77aa"),
            placeAfter(token.copyOf(23), version),
        )

        // Assert
        assertEquals(listOf(start, start, start), places)
    }
}
