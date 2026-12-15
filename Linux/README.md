# Excalibur on Linux

Needs: Rust (stable), a C toolchain, CMake and Ninja (for the CEF wrapper), and an X11 session.
The CEF binaries are downloaded on the first build.

```bash
Linux/install.sh              # build release and install for this user
Linux/install.sh --no-build   # install the existing target/release build
Linux/install.sh --uninstall  # remove the app, launcher and icon (keeps your data)
```

Installs to `~/.local/opt/excalibur`, with a launcher in the app menu (Network) and on the
desktop. Browser data lives in `~/.local/share/excalibur`; the page cache in `~/.cache/excalibur`.

Run without installing, from this folder: `cargo run --release -p excalibur-app`.

Checks (run in this folder): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`.

This folder is a complete Cargo workspace with Linux code only; the OS-specific parts are each
crate's `src/platform/mod.rs`.
