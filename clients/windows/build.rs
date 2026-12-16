// Copyright (c) 2026 Freefall contributors
// SPDX-License-Identifier: MIT

//! Only for `freefall-reader`: embed a manifest that asks for Common
//! Controls 6, the current Windows look of buttons, combo boxes, progress
//! bar and focus rectangles. Without it the reader's window gets the
//! Windows 95 controls. Other binaries are not touched.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if windows && msvc {
        println!("cargo:rustc-link-arg-bin=freefall-reader=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=freefall-reader=/MANIFESTDEPENDENCY:type='win32' \
             name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' \
             publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
}
