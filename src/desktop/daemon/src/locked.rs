use std::sync::{Mutex, MutexGuard, PoisonError};

/// Locks also after a panic elsewhere: what is guarded this way is whole after every statement.
pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
