package org.sunnycloud.backup

import kotlin.coroutines.Continuation
import kotlin.coroutines.startCoroutine
import kotlinx.coroutines.Dispatchers

/**
 * Runs one async call of the Rust core and hands its outcome to [done] on a pool thread. Every such call goes through
 * here: without a dispatcher the coroutine goes on inside the library's callback, on the library's thread, and calls
 * the library again from there; JNA then detaches a thread that still runs Java code and ART aborts the app.
 */
fun <T> callCore(call: suspend () -> T, done: (Result<T>) -> Unit) =
    call.startCoroutine(Continuation(Dispatchers.Default, done))
