package org.sunnycloud.backup

import android.provider.MediaStore.MediaColumns

/** One album the user can choose, with its number of photos and videos the app can see. */
data class Album(val name: String, val count: Long)

/**
 * The albums the user chooses from. Camera photos are found by their folder, because makers name the camera album
 * differently (`Camera`, `100ANDRO`, `100MEDIA`); every other album is the name of its folder (decision D35).
 */
object Albums {
    const val CAMERA = "Camera"
    const val SCREENSHOTS = "Screenshots"

    /** What is backed up until the user chooses: the photos taken with the phone and its screenshots. */
    val DEFAULT = listOf(CAMERA, SCREENSHOTS)

    private const val CAMERA_FOLDER = "DCIM/"

    /** The album of a photo: [CAMERA] for a camera folder that is not the screenshots, otherwise its folder's name. */
    fun of(relativePath: String?, bucket: String?): String? =
        if (relativePath.orEmpty().startsWith(CAMERA_FOLDER, ignoreCase = true) && bucket != SCREENSHOTS) CAMERA else bucket

    /** [of] as an SQL expression over the MediaStore columns, for the selection of the albums the user chose. */
    const val SQL = "CASE WHEN ${MediaColumns.RELATIVE_PATH} LIKE '$CAMERA_FOLDER%' " +
        "AND ${MediaColumns.BUCKET_DISPLAY_NAME} IS NOT '$SCREENSHOTS' THEN '$CAMERA' " +
        "ELSE ${MediaColumns.BUCKET_DISPLAY_NAME} END"

    /** Camera first, then the albums with the most photos, then by name. */
    fun counted(albums: List<String?>): List<Album> = albums.filterNotNull().groupingBy { it }.eachCount()
        .map { (name, count) -> Album(name, count.toLong()) }
        .sortedWith(compareBy<Album> { it.name != CAMERA }.thenByDescending { it.count }.thenBy { it.name })
}
