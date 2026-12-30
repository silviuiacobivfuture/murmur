//! Gives the main thread on Windows as much stack as on Linux and macOS. Windows
//! would reserve 1 MB, which describing all commands can use up.

use std::env;

const STACK: usize = 8 * 1024 * 1024;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let target = |what: &str| env::var(format!("CARGO_CFG_TARGET_{what}")).unwrap_or_default();
    if target("OS") == "windows" {
        match target("ENV").as_str() {
            "msvc" => println!("cargo::rustc-link-arg-bins=/STACK:{STACK}"),
            _ => println!("cargo::rustc-link-arg-bins=-Wl,--stack,{STACK}"),
        }
    }
}
