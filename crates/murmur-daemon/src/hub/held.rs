//! Taking a lock.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// A panic while holding a lock cannot leave our data half changed in a way
/// that matters more than keeping the daemon running.
#[track_caller]
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    #[cfg(debug_assertions)]
    waited(mutex);
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A lock that waits for itself would hang for ever, and no test could say where.
#[cfg(debug_assertions)]
#[track_caller]
fn waited<T>(mutex: &Mutex<T>) {
    let since = std::time::Instant::now();
    while matches!(mutex.try_lock(), Err(std::sync::TryLockError::WouldBlock)) {
        assert!(since.elapsed().as_secs() < 30, "this lock is never free");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
