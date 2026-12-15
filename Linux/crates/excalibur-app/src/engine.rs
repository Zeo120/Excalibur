//! CEF startup: browser-process initialization and subprocess hand-off.

use std::{process::ExitCode, rc::Rc};

use excalibur_cef::{bootstrap_cef, CefRuntime, StartupOutcome};
use excalibur_core::BrowserConfig;

fn exit_code(code: i32) -> ExitCode {
    ExitCode::from(u8::try_from(code.max(0)).unwrap_or(1))
}

pub fn start(config: &BrowserConfig) -> Result<Rc<CefRuntime>, ExitCode> {
    match bootstrap_cef(config) {
        Ok(StartupOutcome::BrowserInitialized(runtime)) => Ok(Rc::new(runtime)),
        Ok(StartupOutcome::SubprocessExited(code)) => Err(exit_code(code)),
        Err(err) => {
            eprintln!("Excalibur CEF bootstrap failed: {err}");
            Err(ExitCode::FAILURE)
        }
    }
}

pub fn run_subprocess() -> ExitCode {
    match bootstrap_cef(&BrowserConfig::default()) {
        Ok(StartupOutcome::SubprocessExited(code)) => exit_code(code),
        Ok(StartupOutcome::BrowserInitialized(_)) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("Excalibur CEF bootstrap failed: {err}");
            ExitCode::FAILURE
        }
    }
}
