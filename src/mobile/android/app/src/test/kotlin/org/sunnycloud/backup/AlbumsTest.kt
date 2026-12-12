package org.sunnycloud.backup

import org.junit.Assert.assertEquals
import org.junit.Test

/** Which album a photo belongs to, and the order the albums are offered in (decision D35). */
class AlbumsTest {
    @Test
    fun every_camera_folder_is_the_camera_album_whatever_the_maker_calls_it() {
        // Arrange
        val folders = listOf("DCIM/Camera/" to "Camera", "DCIM/100ANDRO/" to "100ANDRO", "dcim/100MEDIA/" to "100MEDIA")

        // Act
        val albums = folders.map { (path, bucket) -> Albums.of(path, bucket) }

        // Assert
        assertEquals(listOf("Camera", "Camera", "Camera"), albums)
    }

    @Test
    fun screenshots_and_other_folders_keep_their_own_name() {
        // Arrange
        val photos = listOf("DCIM/Screenshots/" to "Screenshots", "Pictures/Screenshots/" to "Screenshots",
            "Pictures/WhatsApp/" to "WhatsApp", null to null)

        // Act
        val albums = photos.map { (path, bucket) -> Albums.of(path, bucket) }

        // Assert
        assertEquals(listOf("Screenshots", "Screenshots", "WhatsApp", null), albums)
    }

    @Test
    fun albums_are_counted_with_the_camera_first_then_the_largest() {
        // Arrange
        val photos = listOf("Downloads", "WhatsApp", "Camera", "WhatsApp", null, "Screenshots", "Downloads", "WhatsApp")

        // Act
        val albums = Albums.counted(photos)

        // Assert
        val expected = listOf(Album("Camera", 1), Album("WhatsApp", 3), Album("Downloads", 2), Album("Screenshots", 1))
        assertEquals(expected, albums)
    }
}
