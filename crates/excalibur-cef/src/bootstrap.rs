//! Process startup: loads CEF, runs helper sub-processes, or initializes the browser process.

use std::sync::{atomic::AtomicBool, Arc, Mutex};

use cef::{
    api_hash, args::Args, execute_process, initialize, sys, CefString, ImplCommandLine, Settings,
};
use excalibur_core::{create_private_dir, default_cache_dir, BrowserConfig, DomainBlocker};

use crate::app::{ExcaliburApp, SharedAppState};
use crate::runtime::CefRuntime;

pub struct CefLibraryGuard;

/// Result of early process startup.
pub enum StartupOutcome {
    /// Current process was a Chromium helper sub-process and has finished.
    SubprocessExited(i32),
    /// Current process is the main browser process and CEF is initialized.
    BrowserInitialized(CefRuntime),
}

/// Initializes the CEF API, handles helper sub-processes, or boots the main browser process.
pub fn bootstrap_cef(config: &BrowserConfig) -> Result<StartupOutcome, String> {
    let library_guard = CefLibraryGuard;

    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    let args = Args::new();
    let Some(cmd_line) = args.as_cmd_line() else {
        return Err("Failed to parse CEF command line arguments".to_owned());
    };

    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let shared_state = Arc::new(SharedAppState::new(config, event_tx.clone()));
    let mut app = ExcaliburApp::new(shared_state.clone());

    let type_switch = CefString::from("type");
    let is_browser_process = cmd_line.has_switch(Some(&type_switch)) != 1;

    let sub_ret = execute_process(
        Some(args.as_main_args()),
        Some(&mut app),
        std::ptr::null_mut(),
    );
    if !is_browser_process {
        return Ok(StartupOutcome::SubprocessExited(sub_ret.max(0)));
    }
    if sub_ret >= 0 {
        return Ok(StartupOutcome::SubprocessExited(sub_ret));
    }

    // Keep the fallback in its own subdirectory so the sweep can never touch unrelated temp dirs.
    let cache_root = default_cache_dir().unwrap_or_else(|| std::env::temp_dir().join("excalibur"));
    let (cache_dir, ephemeral_cache_dir) = prepare_cache_dir(&cache_root, config.keep_signed_in);
    let root_cache_path = CefString::from(cache_dir.to_string_lossy().as_ref());
    let log_path = cache_root.join("excalibur_cef.log");
    let log_file = CefString::from(log_path.to_string_lossy().as_ref());

    // Probed before CEF starts any thread (the probe forks).
    let sandboxed = crate::platform::sandbox_available();
    if !sandboxed {
        eprintln!(
            "Excalibur: Chromium's sandbox cannot run here (unprivileged user namespaces are \
             blocked); starting unsandboxed."
        );
    }
    let settings = Settings {
        no_sandbox: i32::from(!sandboxed),
        external_message_pump: i32::from(!shared_state.multi_threaded()),
        multi_threaded_message_loop: i32::from(shared_state.multi_threaded()),
        persist_session_cookies: i32::from(config.keep_signed_in),
        root_cache_path,
        log_file,
        log_severity: cef::LogSeverity::WARNING,
        // Only the English locale pack is shipped.
        locale: CefString::from("en-US"),
        ..Default::default()
    };

    crate::platform::before_initialize();

    let init_ok = initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        std::ptr::null_mut(),
    );
    if init_ok != 1 {
        let exit_code = cef::get_exit_code();
        if let Some(dir) = &ephemeral_cache_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
        if crate::platform::is_normal_subprocess_exit(exit_code) {
            return Ok(StartupOutcome::SubprocessExited(38));
        }
        return Err(format!("cef::initialize failed (exit_code={exit_code})"));
    }

    Ok(StartupOutcome::BrowserInitialized(CefRuntime {
        _library_guard: library_guard,
        ephemeral_cache_dir,
        native_pump: crate::platform::NativePump::new(shared_state.clone()),
        shared_state,
        blocker: Arc::new(DomainBlocker::new(config.ad_block_enabled)),
        event_rx,
        event_tx,
        browsers: Arc::new(Mutex::new(Vec::new())),
        closing_browsers: Arc::new(Mutex::new(Vec::new())),
        shutdown_done: AtomicBool::new(false),
        sandboxed,
    }))
}

/// Prepares the CEF `root_cache_path` under `cache_root` and returns `(cache_dir, ephemeral_dir)`.
///
/// When `keep_signed_in` is true, returns the shared `profile` directory with `None` so it is
/// never deleted. When false, deletes any leftover `profile` directory and creates an ephemeral
/// `run-<pid>` directory that the runtime removes on exit.
fn prepare_cache_dir(
    cache_root: &std::path::Path,
    keep_signed_in: bool,
) -> (std::path::PathBuf, Option<std::path::PathBuf>) {
    let _ = create_private_dir(cache_root);
    sweep_stale_run_dirs(cache_root);
    let profile_dir = cache_root.join("profile");
    if keep_signed_in {
        let _ = create_private_dir(&profile_dir);
        (profile_dir, None)
    } else {
        let _ = std::fs::remove_dir_all(&profile_dir);
        let run_dir = cache_root.join(format!("run-{}", std::process::id()));
        let _ = create_private_dir(&run_dir);
        (run_dir.clone(), Some(run_dir))
    }
}

/// Removes cache directories left behind by crashed runs (`run-<pid>` with a dead PID).
fn sweep_stale_run_dirs(root: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let pid = name
            .to_str()
            .and_then(|name| name.strip_prefix("run-"))
            .and_then(|pid| pid.parse::<u32>().ok());
        if let Some(pid) = pid {
            if !crate::platform::is_process_alive(pid) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{prepare_cache_dir, sweep_stale_run_dirs};

    fn unique_test_root(label: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "excalibur-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ))
    }

    #[test]
    fn stale_cache_sweep_removes_dead_pid_dirs_only() {
        let root = unique_test_root("cache-test");
        let live = root.join(format!("run-{}", std::process::id()));
        let dead = root.join("run-4294967294");
        let profile = root.join("profile");
        std::fs::create_dir_all(&live).unwrap();
        std::fs::create_dir_all(&dead).unwrap();
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::create_dir_all(root.join("run-not-a-pid")).unwrap();
        std::fs::create_dir_all(root.join("unrelated")).unwrap();

        sweep_stale_run_dirs(&root);

        assert!(!dead.exists());
        assert!(live.exists());
        assert!(profile.exists());
        assert!(root.join("run-not-a-pid").exists());
        assert!(root.join("unrelated").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn prepare_cache_dir_respects_keep_signed_in() {
        let root = unique_test_root("profile-test");

        let (cache_dir, ephemeral) = prepare_cache_dir(&root, true);
        let profile = root.join("profile");
        assert_eq!(cache_dir, profile);
        assert!(ephemeral.is_none());
        assert!(profile.is_dir());

        let marker = profile.join("Cookies");
        std::fs::write(&marker, b"test").unwrap();
        let (cache_dir, ephemeral) = prepare_cache_dir(&root, true);
        assert_eq!(cache_dir, profile);
        assert!(ephemeral.is_none());
        assert!(marker.exists());

        let (cache_dir, ephemeral) = prepare_cache_dir(&root, false);
        let expected_run = root.join(format!("run-{}", std::process::id()));
        assert_eq!(cache_dir, expected_run);
        assert_eq!(ephemeral.as_ref(), Some(&expected_run));
        assert!(expected_run.is_dir());
        assert!(!profile.exists());

        let _ = std::fs::remove_dir_all(&root);
    }
}
