//! Process startup: loads CEF, runs helper sub-processes, or initializes the browser process.

use std::sync::{atomic::AtomicBool, Arc, Mutex};

use cef::{
    api_hash, args::Args, execute_process, initialize, sys, CefString, ImplCommandLine, Settings,
};
use excalibur_core::{BrowserConfig, DomainBlocker};

use crate::app::{ExcaliburApp, SharedAppState};
use crate::runtime::CefRuntime;

#[cfg(target_os = "macos")]
pub type CefLibraryGuard = cef::library_loader::LibraryLoader;
#[cfg(not(target_os = "macos"))]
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
    #[cfg(target_os = "macos")]
    let library_guard = {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
        let loader = cef::library_loader::LibraryLoader::new(&exe, false);
        if !loader.load() {
            return Err("Failed to load Chromium Embedded Framework library".to_owned());
        }
        loader
    };
    #[cfg(not(target_os = "macos"))]
    let library_guard = CefLibraryGuard;

    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    let args = Args::new();
    let Some(cmd_line) = args.as_cmd_line() else {
        return Err("Failed to parse CEF command line arguments".to_owned());
    };

    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let shared_state = Arc::new(SharedAppState::new(config.clone(), event_tx.clone()));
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

    let cache_dir =
        std::env::temp_dir().join(format!("excalibur_cef_cache_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&cache_dir);
    let root_cache_path = CefString::from(cache_dir.to_string_lossy().as_ref());
    let log_path = std::env::temp_dir().join("excalibur_cef.log");
    let log_file = CefString::from(log_path.to_string_lossy().as_ref());

    let settings = Settings {
        no_sandbox: 1,
        external_message_pump: 1,
        persist_session_cookies: 0,
        root_cache_path,
        log_file,
        log_severity: cef::LogSeverity::WARNING,
        ..Default::default()
    };

    #[cfg(target_os = "linux")]
    crate::native::install_x_error_handlers();

    let init_ok = initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        std::ptr::null_mut(),
    );
    if init_ok != 1 {
        let exit_code = cef::get_exit_code();
        let _ = std::fs::remove_dir_all(&cache_dir);
        #[cfg(target_os = "windows")]
        if exit_code == sys::cef_resultcode_t::CEF_RESULT_CODE_NORMAL_EXIT_AUTO_DE_ELEVATED as i32 {
            return Ok(StartupOutcome::SubprocessExited(38));
        }
        return Err(format!("cef::initialize failed (exit_code={exit_code})"));
    }

    Ok(StartupOutcome::BrowserInitialized(CefRuntime {
        _library_guard: library_guard,
        cache_dir,
        shared_state,
        blocker: Arc::new(DomainBlocker::new(config.ad_block_enabled)),
        event_rx,
        event_tx,
        browsers: Arc::new(Mutex::new(Vec::new())),
        closing_browsers: Arc::new(Mutex::new(Vec::new())),
        shutdown_done: AtomicBool::new(false),
    }))
}
