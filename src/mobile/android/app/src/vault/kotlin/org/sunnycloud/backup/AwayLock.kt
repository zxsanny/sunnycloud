package org.sunnycloud.backup

/**
 * Locks the vault once the app has been away for [limitMillis]. A timer alone is not enough: Android stops it while the
 * phone sleeps or the app is frozen, so coming back looks at the [clock], which goes on. Main thread only.
 */
class AwayLock(
    private val limitMillis: Long,
    private val clock: () -> Long,
    private val timer: Timer,
    private val lock: () -> Unit,
) {
    interface Timer {
        fun start(millis: Long, then: () -> Unit)

        fun stop()
    }

    private var leftAt: Long? = null

    fun left() {
        leftAt = clock()
        timer.start(limitMillis, lock)
    }

    fun opened() {
        val away = clock() - (leftAt ?: return)
        leftAt = null
        timer.stop()
        if (away >= limitMillis) lock()
    }
}
