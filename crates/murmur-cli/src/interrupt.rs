//! Ctrl+C, and a request to end, while something must be put back first.
//! Everywhere else they end the program at once.

use std::io;
#[cfg(unix)]
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};
#[cfg(unix)]
use std::time::Duration;

/// What handles the signals. It stays, since handlers cannot be taken out again
/// without losing what a signal does by itself.
#[cfg(unix)]
struct Handler {
    received: Arc<AtomicBool>,
    /// Nobody waits, so that a signal ends the program.
    idle: Arc<AtomicBool>,
    waiting: usize,
}

#[cfg(unix)]
static HANDLER: Mutex<Option<Handler>> = Mutex::new(None);

pub struct Interrupt {
    #[cfg(unix)]
    received: Arc<AtomicBool>,
}

#[cfg(unix)]
impl Interrupt {
    pub fn watch() -> io::Result<Self> {
        let mut handler = HANDLER.lock().unwrap_or_else(PoisonError::into_inner);
        let handler = match &mut *handler {
            Some(handler) => handler,
            none => none.insert(Handler::install()?),
        };
        if handler.waiting == 0 {
            handler.received.store(false, Ordering::Relaxed);
        }
        handler.waiting += 1;
        handler.idle.store(false, Ordering::Relaxed);
        Ok(Self {
            received: Arc::clone(&handler.received),
        })
    }

    pub fn is_received(&self) -> bool {
        self.received.load(Ordering::Relaxed)
    }

    pub async fn received(&self) {
        while !self.is_received() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

#[cfg(unix)]
impl Handler {
    fn install() -> io::Result<Self> {
        use signal_hook::{
            consts::{SIGHUP, SIGINT, SIGTERM},
            flag,
        };
        let handler = Self {
            received: Arc::default(),
            idle: Arc::default(),
            waiting: 0,
        };
        for signal in [SIGINT, SIGTERM, SIGHUP] {
            flag::register_conditional_default(signal, Arc::clone(&handler.idle))?;
            flag::register(signal, Arc::clone(&handler.received))?;
        }
        Ok(handler)
    }
}

#[cfg(unix)]
impl Drop for Interrupt {
    fn drop(&mut self) {
        let mut handler = HANDLER.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(handler) = &mut *handler {
            handler.waiting -= 1;
            if handler.waiting == 0 {
                handler.idle.store(true, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(not(unix))]
impl Interrupt {
    pub fn watch() -> io::Result<Self> {
        Ok(Self {})
    }

    /// While a terminal is raw, Ctrl+C is a key like any other.
    pub fn is_received(&self) -> bool {
        false
    }

    /// Windows ends the program again once nobody waits here.
    pub async fn received(&self) {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}
