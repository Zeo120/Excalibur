# Excalibur on Linux

Needs: Rust (stable), a C toolchain, CMake and Ninja (for the CEF wrapper), and an X11 session.
The CEF binaries are downloaded on the first build.

```bash
linux/install.sh              # build release and install for this user
linux/install.sh --no-build   # install the existing target/release build
linux/install.sh --uninstall  # remove the app, launcher and icon (keeps your data)
```

Installs to `~/.local/opt/excalibur`, with a launcher in the app menu (Network) and on the
desktop. Browser data lives in `~/.local/share/excalibur`; the page cache in `~/.cache/excalibur`.

Run from the tree without installing: `cargo run --release -p excalibur-app`.

Checks: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`.

Linux-only code lives in each crate's `src/platform/linux.rs`.
