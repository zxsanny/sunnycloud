package org.sunnycloud.backup

import android.content.ContentResolver
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.system.ErrnoException
import android.system.Os
import android.util.Log
import java.io.FileNotFoundException
import java.io.IOException
import java.io.OutputStream
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import uniffi.sync_core.FileIdentity
import uniffi.sync_core.ForeignDownloadSink
import uniffi.sync_core.ForeignFileSource
import uniffi.sync_core.HostException

// The files of other apps that the person chooses in Android's own dialogs. Their names and addresses are not logged.

private const val TAG = "Documents"

/** The errors of the library for a file of the host; the cause is logged by its kind only. */
private fun <T> guarded(what: String, use: () -> T): T = try {
    use()
} catch (e: FileNotFoundException) {
    throw HostException.NotFound()
} catch (e: SecurityException) {
    throw HostException.PermissionDenied()
} catch (e: IOException) {
    throw failed(what, e)
} catch (e: ErrnoException) {
    throw failed(what, e)
}

private fun failed(what: String, cause: Exception): HostException {
    Log.e(TAG, "a document could not be $what: ${cause::class.simpleName}")
    return HostException.Failed()
}

/** Asks the other app for the name, so not on the main thread. */
fun ContentResolver.pickedFile(document: Uri): PickedFile {
    val named = try {
        query(document, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { row ->
            if (row.moveToFirst()) row.getString(0) to (if (row.isNull(1)) null else row.getLong(1)) else null
        }
    } catch (e: RuntimeException) {
        // Any failure of the other app arrives as one of these. Reading the file fails too then, and the person is told that.
        Log.e(TAG, "a document has no name: ${e::class.simpleName}")
        null
    }
    val content = DocumentSource(this, document)
    return PickedFile(named?.first ?: "File", named?.second, content) { callCore({ content.close() }) {} }
}

/**
 * Opened once and kept: an app that fetches its files from elsewhere does that while it opens them, which can take as
 * long as a download and must not be done for every read.
 */
private class DocumentSource(private val resolver: ContentResolver, private val document: Uri) : ForeignFileSource {
    private var file: ParcelFileDescriptor? = null
    private var channel: FileChannel? = null
    private var closed = false

    override fun len() = identity().size

    /** Some apps hand out a pipe, which has no size and cannot be read at a place. */
    override fun identity() = guarded("read") {
        opened()
        val file = checkNotNull(file)
        if (file.statSize < 0) throw IOException("not a regular file")
        val stat = Os.fstat(file.fileDescriptor)
        FileIdentity(stat.st_size.toULong(), stat.st_mtim.tv_sec * NANOS + stat.st_mtim.tv_nsec)
    }

    override fun readAt(offset: ULong, len: UInt) = guarded("read") {
        val channel = opened()
        val bytes = ByteBuffer.allocate(len.toInt())
        do {
            val read = channel.read(bytes, offset.toLong() + bytes.position())
        } while (read > 0 && bytes.hasRemaining())
        if (bytes.hasRemaining()) bytes.array().copyOf(bytes.position()) else bytes.array()
    }

    @Synchronized
    private fun opened(): FileChannel {
        if (closed) throw IOException("closed")
        return channel ?: (resolver.openFileDescriptor(document, "r") ?: throw IOException("no file to read")).let {
            file = it
            ParcelFileDescriptor.AutoCloseInputStream(it).channel.also { opened -> channel = opened }
        }
    }

    @Synchronized
    fun close() {
        closed = true
        channel?.close()
    }

    private companion object {
        const val NANOS = 1_000_000_000L
    }
}

/** The new file that Android's save dialog made. It is deleted again unless all of it was written. */
class DocumentTarget(private val resolver: ContentResolver, private val document: Uri) : ForeignDownloadSink {
    private var output: OutputStream? = null
    private var written = 0UL

    override fun writeVerified(offset: ULong, bytes: ByteArray) = guarded("written") {
        if (offset != written) throw IOException("written out of order")
        opened().write(bytes)
        written += bytes.size.toULong()
    }

    override fun finish(verified: Boolean) = guarded("finished") {
        if (verified) {
            opened().close()
        } else {
            // What it says is of no use any more: the file goes.
            try {
                output?.close()
            } finally {
                DocumentsContract.deleteDocument(resolver, document)
            }
        }
        Unit
    }

    private fun opened() = output
        ?: (resolver.openOutputStream(document, "wt") ?: throw IOException("no file to write to")).also { output = it }
}
