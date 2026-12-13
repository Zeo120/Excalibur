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
    args::enter_exe_dir();
    let (config, storage) = profile::load();
    let url = args::initial_url(args::url_arg(), &config);
    let runtime = match engine::start(&config) {
        Ok(runtime) => runtime,
        Err(code) => return code,
    };
    logging::init();
    window::run(config, storage, runtime, url)
}
