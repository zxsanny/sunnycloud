package org.sunnycloud.backup

import android.content.ContentResolver
import android.content.ContentUris
import android.content.Context
import android.database.Cursor
import android.net.Uri
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.provider.MediaStore
import android.provider.MediaStore.MediaColumns
import android.system.ErrnoException
import android.system.Os
import android.util.Log
import java.io.FileNotFoundException
import java.io.IOException
import java.nio.ByteBuffer
import uniffi.mobile_backup.AssetDescriptor
import uniffi.mobile_backup.AssetSourceException
import uniffi.mobile_backup.ChangeToken
import uniffi.mobile_backup.ForeignAssetSource
import uniffi.mobile_backup.ForeignOpened
import uniffi.sync_core.FileIdentity
import uniffi.sync_core.ForeignFileSource
import uniffi.sync_core.HostException

/**
 * The photos and videos of the phone as MediaStore shows them to this app, on every storage volume. Only final rows
 * of the selected albums ([Albums]), except that photos the user picked by hand are all backed up: MediaStore leaves
 * pending and trashed ones out by itself, and their generation moves when they become final.
 */
class PhotoSource(
    private val context: Context,
    private val settings: SettingsStore,
    private val access: PhotoAccess = PhotoAccess(context),
) : ForeignAssetSource {
    private val resolver: ContentResolver = context.contentResolver

    override fun accessLevel() = access.level()

    /** Every row of a later change has a higher generation, so the token stands behind all rows of this one. */
    override fun currentToken(): ChangeToken = answer("current_token") {
        PhotoToken.of(version(), MediaStore.getGeneration(context, MediaStore.VOLUME_EXTERNAL_PRIMARY), Long.MAX_VALUE).bytes()
    }

    override fun assetsAfter(token: ChangeToken, limit: UInt): List<AssetDescriptor> = answer("assets_after") {
        val version = version()
        val after = PhotoToken.after(token, version)
        val place = "($GENERATION > ${after.generation} OR ($GENERATION = ${after.generation} AND ${MediaColumns._ID} > ${after.id}))"
        describe(version, place, "$GENERATION, ${MediaColumns._ID}", "$limit")
    }

    override fun listVisibleIds(page: UInt): List<Long> = answer("list_visible_ids") {
        query(arrayOf(MediaColumns._ID), null, MediaColumns._ID, "$ID_PAGE OFFSET ${page.toLong() * ID_PAGE}") { it.getLong(0) }
    }

    override fun visibleCount(): ULong = answer("visible_count") {
        resolver.query(PHOTOS, arrayOf(MediaColumns._ID), arguments(null, null, null), null).orFail().use { it.count.toULong() }
    }

    /** Every album the app can see, also those the backup leaves out, with its number of photos and videos. */
    fun albums(): List<Album> = Albums.counted(
        query(arrayOf(MediaColumns.RELATIVE_PATH, MediaColumns.BUCKET_DISPLAY_NAME), null, MediaColumns._ID, null, chosen = null) {
            Albums.of(it.getString(0), it.getString(1))
        },
    )

    override fun describe(assetIds: List<Long>): List<AssetDescriptor> = answer("describe") {
        describe(version(), "${MediaColumns._ID} IN (${assetIds.joinToString()})", MediaColumns._ID, null)
    }

    /** Refuses what is no longer listed: a photo can wait for long, and meanwhile go to the trash or lose its album. */
    override fun openRead(assetId: Long): ForeignOpened {
        if (describe(listOf(assetId)).isEmpty()) throw AssetSourceException.NotFound()
        val original = access.withLocation()
        val uri = ContentUris.withAppendedId(PHOTOS, assetId).let { if (original) MediaStore.setRequireOriginal(it) else it }
        val photo = PhotoFile(resolver, uri)
        try {
            photo.identity()
        } catch (e: HostException.NotFound) {
            throw AssetSourceException.NotFound()
        } catch (e: HostException.PermissionDenied) {
            throw AssetSourceException.PermissionDenied()
        } catch (e: HostException) {
            throw AssetSourceException.Failed()
        }
        return ForeignOpened(photo, locationRedacted = !original)
    }

    private fun version() = MediaStore.getVersion(context, MediaStore.VOLUME_EXTERNAL_PRIMARY)

    private fun describe(version: String, where: String, order: String, limit: String?): List<AssetDescriptor> =
        query(COLUMNS, where, order, limit) { row ->
            val id = row.getLong(0)
            AssetDescriptor(
                assetId = id,
                changeToken = PhotoToken.of(version, row.getLong(1), id).bytes(),
                displayName = row.getString(2) ?: "$id",
                mime = row.getString(3) ?: "application/octet-stream",
                size = row.getLong(4).toULong(),
                dateTaken = if (row.isNull(5)) row.getLong(6) * MILLIS else row.getLong(5),
                relativePath = row.getString(7).orEmpty(),
            )
        }

    private fun <T> query(
        columns: Array<String>,
        where: String?,
        order: String,
        limit: String?,
        chosen: List<String>? = chosen(),
        read: (Cursor) -> T,
    ): List<T> =
        resolver.query(PHOTOS, columns, arguments(where, order, limit, chosen), null).orFail().use { rows ->
            buildList(rows.count) { while (rows.moveToNext()) add(read(rows)) }
        }

    /** The albums to list, or null for all of them. */
    private fun chosen() = settings.read().buckets.takeUnless { access.picksOnly() }

    private fun arguments(where: String?, order: String?, limit: String?, albums: List<String>? = chosen()) = Bundle().apply {
        val conditions = listOfNotNull(
            KINDS,
            albums?.let { names -> "(${Albums.SQL}) IN (${names.joinToString { "?" }.ifEmpty { "NULL" }})" },
            where,
        )
        putString(ContentResolver.QUERY_ARG_SQL_SELECTION, conditions.joinToString(" AND "))
        putStringArray(ContentResolver.QUERY_ARG_SQL_SELECTION_ARGS, albums.orEmpty().toTypedArray())
        order?.let { putString(ContentResolver.QUERY_ARG_SQL_SORT_ORDER, it) }
        limit?.let { putString(ContentResolver.QUERY_ARG_SQL_LIMIT, it) }
    }

    private fun Cursor?.orFail() = this ?: throw IOException("MediaStore gave no answer")

    /** The core only learns that there is no answer, so the kind of failure is logged here; its text can name a photo. */
    private fun <T> answer(call: String, read: () -> T): T = try {
        read()
    } catch (e: Exception) {
        Log.e(TAG, "$call failed: ${e::class.simpleName}")
        throw AssetSourceException.Failed()
    }

    private companion object {
        const val TAG = "PhotoSource"
        const val ID_PAGE = 5_000
        const val MILLIS = 1_000L
        const val GENERATION = MediaColumns.GENERATION_MODIFIED
        val PHOTOS: Uri = MediaStore.Files.getContentUri(MediaStore.VOLUME_EXTERNAL)
        const val KINDS = "${MediaStore.Files.FileColumns.MEDIA_TYPE} IN " +
            "(${MediaStore.Files.FileColumns.MEDIA_TYPE_IMAGE}, ${MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO})"
        val COLUMNS = arrayOf(
            MediaColumns._ID, GENERATION, MediaColumns.DISPLAY_NAME, MediaColumns.MIME_TYPE, MediaColumns.SIZE,
            MediaColumns.DATE_TAKEN, MediaColumns.DATE_MODIFIED, MediaColumns.RELATIVE_PATH,
        )
    }
}

/**
 * One photo or video, opened again for every read: the core never says when it is done with a file, and a descriptor
 * kept until the garbage collector comes could use up the process's limit. The core compares [identity] before and after.
 */
private class PhotoFile(private val resolver: ContentResolver, private val uri: Uri) : ForeignFileSource {
    override fun len() = identity().size

    override fun identity() = opened { file ->
        val stat = Os.fstat(file.fileDescriptor)
        FileIdentity(stat.st_size.toULong(), stat.st_mtim.tv_sec * NANOS + stat.st_mtim.tv_nsec)
    }

    override fun readAt(offset: ULong, len: UInt) = opened { file ->
        val bytes = ByteBuffer.allocate(len.toInt())
        do {
            val read = Os.pread(file.fileDescriptor, bytes, offset.toLong() + bytes.position())
        } while (read > 0 && bytes.hasRemaining())
        if (bytes.hasRemaining()) bytes.array().copyOf(bytes.position()) else bytes.array()
    }

    private fun <T> opened(use: (ParcelFileDescriptor) -> T): T = try {
        // Android 12 and later can hand out a converted copy of an HEVC video; the backup wants the original.
        val options = Bundle().apply { putBoolean(ORIGINAL_FORMAT, true) }
        val file = resolver.openTypedAssetFileDescriptor(uri, "*/*", options) ?: throw IOException("MediaStore gave no file")
        file.use { use(it.parcelFileDescriptor) }
    } catch (e: FileNotFoundException) {
        throw HostException.NotFound()
    } catch (e: SecurityException) {
        throw HostException.PermissionDenied()
    } catch (e: IOException) {
        throw failed(e)
    } catch (e: ErrnoException) {
        throw failed(e)
    }

    private fun failed(cause: Exception): HostException {
        Log.e(TAG, "a photo could not be read: ${cause::class.simpleName}")
        return HostException.Failed()
    }

    private companion object {
        const val TAG = "PhotoFile"
        const val NANOS = 1_000_000_000L

        /** `MediaStore.EXTRA_ACCEPT_ORIGINAL_MEDIA_FORMAT`, which Android 11 does not have and ignores. */
        const val ORIGINAL_FORMAT = "android.provider.extra.ACCEPT_ORIGINAL_MEDIA_FORMAT"
    }
}
