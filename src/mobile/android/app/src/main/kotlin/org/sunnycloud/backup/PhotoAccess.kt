package org.sunnycloud.backup

import android.Manifest.permission.ACCESS_MEDIA_LOCATION
import android.Manifest.permission.POST_NOTIFICATIONS
import android.Manifest.permission.READ_EXTERNAL_STORAGE
import android.Manifest.permission.READ_MEDIA_IMAGES
import android.Manifest.permission.READ_MEDIA_VIDEO
import android.Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED
import android.content.Context
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.os.Build
import uniffi.mobile_backup.AccessLevel

/** The permissions the user is asked for, each group in one request. */
enum class Permissions {
    PHOTOS,

    /** Nothing to ask for before Android 13. */
    NOTIFICATIONS;

    fun names(): Array<String> = when {
        this == PHOTOS -> PhotoAccess.permissions()
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU -> arrayOf(POST_NOTIFICATIONS)
        else -> emptyArray()
    }
}

/** Which photos the user lets the app see, read from the system at every call: a grant can end at any time. */
class PhotoAccess(private val context: Context) {
    /** Photos without videos, or videos without photos, count as limited: part of the library stays unseen. */
    fun level(): AccessLevel {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            return if (granted(READ_EXTERNAL_STORAGE)) AccessLevel.FULL else AccessLevel.DENIED
        }
        val types = listOf(READ_MEDIA_IMAGES, READ_MEDIA_VIDEO).count(::granted)
        val selected = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE && granted(READ_MEDIA_VISUAL_USER_SELECTED)
        return when {
            types == 2 -> AccessLevel.FULL
            types == 1 || selected -> AccessLevel.LIMITED
            else -> AccessLevel.DENIED
        }
    }

    /** Only the photos the user picked in the system's picker are shared; they are backed up whatever their album. */
    fun picksOnly() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE &&
        granted(READ_MEDIA_VISUAL_USER_SELECTED) && !granted(READ_MEDIA_IMAGES) && !granted(READ_MEDIA_VIDEO)

    /** Without it Android hands out copies whose location data is removed. */
    fun withLocation() = granted(ACCESS_MEDIA_LOCATION)

    private fun granted(permission: String) = context.checkSelfPermission(permission) == PERMISSION_GRANTED

    companion object {
        /** Asked for in one request, so the user answers once. With "selected photos" the system shows its picker. */
        fun permissions(): Array<String> = when {
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE ->
                arrayOf(READ_MEDIA_IMAGES, READ_MEDIA_VIDEO, READ_MEDIA_VISUAL_USER_SELECTED, ACCESS_MEDIA_LOCATION)
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU ->
                arrayOf(READ_MEDIA_IMAGES, READ_MEDIA_VIDEO, ACCESS_MEDIA_LOCATION)
            else -> arrayOf(READ_EXTERNAL_STORAGE, ACCESS_MEDIA_LOCATION)
        }
    }
}
