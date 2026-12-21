# Contributing

<!-- GitHub@StarsailsClover -->

By submitting a contribution you agree to license it under **AGPLNC-3.0**
(inbound = outbound), the same license as this repository. Do not add code you
cannot license this way.

- Keep commits focused; English commit messages.
- `cargo test --workspace` must pass; Windows changes must also build on Windows
  (`cargo check --target x86_64-pc-windows-msvc` works for cross-checking).
- Desktop code lives behind `#[cfg(windows)]`; keep the non-Windows stub compiling.
