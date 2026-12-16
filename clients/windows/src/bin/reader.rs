// Copyright (c) 2026 Freefall contributors
// SPDX-License-Identifier: MIT

//! freefall-reader: Leitura Inteligente L1, a local reader for Windows.
//! Paste a text, pick an installed voice, listen sentence by sentence with
//! the current one highlighted. Windows speech only: no network, no API key,
//! no brain, nothing saved. The logic is in `../reader/mod.rs`.
//!
//! `freefall-reader`           opens the window.
//! `freefall-reader --vozes`   lists the installed voices and exits.
//! `freefall-reader --medir`   measures synthesis, start, pause and stop
//!                             times on synthetic sentences, muted, and exits.

#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
#[path = "../reader/mod.rs"]
mod reader;

#[cfg(not(windows))]
fn main() {
    eprintln!("freefall-reader usa as vozes do Windows e só funciona no Windows.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        None => reader::window::run(),
        Some("--vozes") => reader::voice::list_command(),
        Some("--medir") => reader::voice::bench_command(),
        Some(_) => {
            reader::voice::attach_console();
            eprintln!("uso: freefall-reader [--vozes | --medir]");
            2
        }
    };
    std::process::exit(code);
}
