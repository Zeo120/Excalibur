#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod args;
mod drawer;
mod engine;
mod icons;
mod logging;
mod platform;
mod profile;
mod theme;
mod window;

use std::process::ExitCode;

fn main() -> ExitCode {
    if args::is_cef_subprocess() {
        return engine::run_subprocess();
    }
    // A second launch (such as a link clicked in another app) opens a tab in the running window.
    let url_arg = args::url_arg();
    let instance = match platform::claim_instance(url_arg.as_deref()) {
        platform::Launch::HandedOff => return ExitCode::SUCCESS,
        platform::Launch::Primary(instance) => instance,
    };
    args::enter_exe_dir();
    let (config, storage) = profile::load();
    let url = args::initial_url(url_arg, &config);
    let runtime = match engine::start(&config) {
        Ok(runtime) => runtime,
        Err(code) => return code,
    };
    logging::init();
    window::run(config, storage, runtime, url, instance)
}
