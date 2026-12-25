//! Ctrl+C, and a request to end, while something must be put back first.
//! Everywhere else they end the program at once.

#[cfg(unix)]
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub struct Interrupt {
    #[cfg(unix)]
    received: Arc<AtomicBool>,
    #[cfg(unix)]
    end_at_once: Arc<AtomicBool>,
}

#[cfg(unix)]
impl Interrupt {
    pub fn watch() -> std::io::Result<Self> {
        use signal_hook::{
            consts::{SIGHUP, SIGINT, SIGTERM},
            flag,
        };
        let watch = Self {
            received: Arc::default(),
            end_at_once: Arc::default(),
        };
        for signal in [SIGINT, SIGTERM, SIGHUP] {
            // Handlers stay installed, so afterwards this one ends the program.
            flag::register_conditional_default(signal, Arc::clone(&watch.end_at_once))?;
            flag::register(signal, Arc::clone(&watch.received))?;
        }
        Ok(watch)
    }

    pub async fn received(&self) {
        while !self.received.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

#[cfg(unix)]
impl Drop for Interrupt {
    fn drop(&mut self) {
        self.end_at_once.store(true, Ordering::Relaxed);
    }
}

#[cfg(not(unix))]
impl Interrupt {
    pub fn watch() -> std::io::Result<Self> {
        Ok(Self {})
    }

    /// Windows ends the program again once nobody waits here.
    pub async fn received(&self) {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}
