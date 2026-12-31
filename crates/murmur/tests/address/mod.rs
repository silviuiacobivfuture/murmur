//! An address that no other test uses at the same time, also in another working copy.
//! The page has the same port everywhere, so two tests cannot share an address.

use std::sync::atomic::{AtomicU32, Ordering};

/// Linux answers at each address that begins with 127, other systems only at one.
pub fn own() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    if !cfg!(target_os = "linux") {
        return "127.0.0.1".into();
    }
    let number = std::process::id() * 16 + NEXT.fetch_add(1, Ordering::Relaxed) % 16;
    let [_, a, b, c] = number.to_be_bytes();
    format!("127.{}.{b}.{c}", 128 + a % 64)
}
