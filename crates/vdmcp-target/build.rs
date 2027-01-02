// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// GitHub@StarsailsClover
//! Build script for `vdmcp-target` on macOS: compiles the AppKit probe helper
//! (`src/macos/main.swift`) with `swiftc` into `$OUT_DIR/vdmcp-target-probe`,
//! which the Rust binary embeds via `include_bytes!` and `exec`s.
//!
//! When `xcrun` is unavailable (cross-`cargo check` from Linux) a placeholder is
//! written so type-checking still works; the binary then reports that the
//! helper was not built.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/macos/main.swift");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let dst = out.join("vdmcp-target-probe");
    let _ = std::fs::remove_file(&dst);
    if target_os == "macos" {
        match Command::new("xcrun")
            .args(["swiftc", "-O", "-o"])
            .arg(&dst)
            .arg("src/macos/main.swift")
            .status()
        {
            Ok(status) if status.success() => {}
            Ok(status) => panic!("swiftc failed to build the macOS probe helper ({status})"),
            Err(e) => {
                println!("cargo:warning=swiftc unavailable ({e}); macOS probe helper will be a stub");
            }
        }
    }
    if !dst.exists() {
        std::fs::write(&dst, b"").expect("write placeholder probe helper");
    }
}
