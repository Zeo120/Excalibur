# Restructure spec: thin main.rs, strict platform split

Branch `Excalibur(Unlocked)`. Work in `/home/zeo/work/Excalibur/.claude/worktrees/compassionate-payne-b194db`.
Behavior must not change. This is a move-and-rename refactor plus one startup reorder (R1.3).

## Rules

1. `crates/excalibur-app/src/main.rs` holds only `mod` lines, `use` lines and calls into modules. No `if`, no loops, no literals other than what a call needs. One `match` (or `let ... else`) is allowed only to return the exit code from engine start.
2. No global or static state is added. Values pass from one call to the next.
3. Platform code lives only in `platform/` folders:
   - `platform/mod.rs` has exactly: `#[cfg(target_os = "linux")] mod linux; #[cfg(target_os = "linux")] pub(crate) use linux::*;`, the same two lines for `windows`, and `#[cfg(not(any(target_os = "linux", target_os = "windows")))] compile_error!("Excalibur supports Linux and Windows only");`
   - `platform/linux.rs` and `platform/windows.rs` export the same function names and signatures.
   - Outside `platform/`, the only allowed `target_os` is the `windows_subsystem` attribute on line 1 of `main.rs`, and `build.rs`.
   - Linux files never reference `windows_sys`; Windows files never reference `x11_dl`. Each crate dependency stays in its `[target.'cfg(...)'.dependencies]` table.
4. macOS code (the `LibraryLoader` guard, `AppKit` handle, macOS data path) is removed. It is untested and unsupported.
5. Module and file names are snake_case (`linux.rs`, `windows.rs`): Rust warns on capitalized modules, and CI runs clippy with `-D warnings`.

## R1. excalibur-app

R1.1 New files, each a few functions moved out of `main.rs`:

| File | Function | Body (moved from current main.rs) |
|---|---|---|
| `src/args.rs` | `pub fn url_arg() -> Option<String>` | first non-`-` CLI argument |
| | `pub fn is_cef_subprocess() -> bool` | any arg starts with `--type=` |
| | `pub fn enter_exe_dir()` | `set_current_dir` to the exe's folder (only when not a subprocess) |
| | `pub fn initial_url(arg: Option<String>, config: &BrowserConfig) -> String` | normalize the arg or fall back to `config.home_url` |
| `src/profile.rs` | `pub fn load() -> (BrowserConfig, Storage)` | `Storage::open_default` with in-memory fallback, then `load_settings` |
| `src/engine.rs` | `pub fn start(config: &BrowserConfig) -> Result<Rc<CefRuntime>, ExitCode>` | `bootstrap_cef`; `SubprocessExited(code)` and errors map to `Err(ExitCode)` |
| `src/logging.rs` | `pub fn init()` | the `tracing_subscriber` setup |
| `src/window.rs` | `pub fn run(config, storage, runtime: Rc<CefRuntime>, url: String) -> ExitCode` | `NativeOptions`, `run_native`, `runtime.shutdown_cleanly()`, error to exit code |
| `src/platform/{mod,linux,windows}.rs` | `pub(crate) fn install_system_fonts(ctx: &egui::Context)` | Windows: current Segoe UI / Consolas loading from `theme.rs`. Linux: empty body (egui default fonts) |

R1.2 `theme.rs` calls `crate::platform::install_system_fonts(ctx)` and has no `cfg`.

R1.3 Startup order fix (the one behavior change). Today every Chromium helper process (renderer, GPU, network) runs `main`, opens the SQLite profile and loads settings before CEF tells it to exit. That costs memory and file handles in every child, and gives children access to the profile DB. New order:

```rust
fn main() -> ExitCode {
    if args::is_cef_subprocess() {
        return engine::run_subprocess();
    }
    args::enter_exe_dir();
    let (config, storage) = profile::load();
    let url = args::initial_url(args::url_arg(), &config);
    let Ok(runtime) = engine::start(&config) else { return ExitCode::FAILURE };
    logging::init();
    window::run(config, storage, runtime, url)
}
```

`engine::run_subprocess()` calls `bootstrap_cef(&BrowserConfig::default())` and returns the subprocess exit code. Subprocesses never read the profile. (Exact error-code mapping in `engine.rs`; `main` may use a `match` instead of `let else` to pass the code through.)

## R2. excalibur-cef

New `src/platform/{mod,linux,windows}.rs`. Move, do not rewrite:

| Function (same name on both) | Windows body from | Linux body from |
|---|---|---|
| `raw_handle_to_cef(RawWindowHandle) -> Result<cef_window_handle_t, String>` | `native.rs` Win32 arm | `native.rs` Xlib arm |
| `resize_native_child(&BrowserHost, x, y, w, h)` | `native.rs` `SetWindowPos` | `native.rs` `XMoveResizeWindow` |
| `set_native_child_visible(&BrowserHost, bool)` | `native.rs` `ShowWindow` | `native.rs` `XMapWindow`/`XUnmapWindow` |
| `focus_native_parent(RawWindowHandle)` | `native.rs` `SetFocus` | `native.rs` `XSetInputFocus` |
| `destroy_native_child(&BrowserHost)` | `life_span.rs` `DestroyWindow` | `native.rs` `XDestroyWindow` |
| `before_initialize()` | empty | `install_x_error_handlers` |
| `command_line_switches() -> &'static [(&'static str, Option<&'static str>)]` | `&[]` | `&[("ozone-platform", Some("x11"))]` |
| `is_normal_subprocess_exit(exit_code: i32) -> bool` | the `CEF_RESULT_CODE_NORMAL_EXIT_AUTO_DE_ELEVATED` check | `false` |
| `type OsEvent` | `sys::MSG` | `sys::XEvent` |

Then: delete `native.rs`; `runtime.rs` uses `crate::platform::*`; `life_span.rs` `do_close` becomes `if let Some(host) = ... { platform::destroy_native_child(&host) } 1`; `keyboard.rs` uses `platform::OsEvent`; `app.rs` loops over `platform::command_line_switches()`; `bootstrap.rs` calls `platform::before_initialize()` and `platform::is_normal_subprocess_exit(code)`, and loses the macOS `LibraryLoader` (keep `pub struct CefLibraryGuard;` so the public API is unchanged).

## R3. excalibur-core

New `src/platform/{mod,linux,windows}.rs`:

| Function | Windows | Linux |
|---|---|---|
| `sample_process_tree_memory() -> MemorySnapshot` | `memory.rs` `sample_windows` | `memory.rs` `sample_linux` |
| `default_data_dir() -> Option<PathBuf>` | `%LOCALAPPDATA%\Excalibur` | `$XDG_DATA_HOME/excalibur`, else `$HOME/.local/share/excalibur` |

`memory.rs` keeps `MemorySnapshot` and re-exports the function; `storage/mod.rs` `default_db_path` uses `default_data_dir()` plus `excalibur.db`, with its current final fallback.

## Verification (done by Claude, not the agent)

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release -- -D warnings
cargo test --workspace --release
grep -rn 'target_os' crates --include=*.rs | grep -v '/platform/' | grep -v 'src/main.rs:1:'   # must print nothing
grep -rln 'windows_sys' crates/*/src/platform/linux.rs                                        # must print nothing
grep -rln 'x11_dl' crates/*/src/platform/windows.rs                                           # must print nothing
wc -l crates/excalibur-app/src/main.rs                                                        # about 25 lines
```

Windows cannot be compiled on this laptop (no Windows target or CEF for Windows installed). The Windows files are moved code only, and get checked on the next Windows build.
