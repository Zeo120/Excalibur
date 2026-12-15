//! eframe window setup and teardown.

use std::{process::ExitCode, rc::Rc};

use excalibur_cef::CefRuntime;
use excalibur_core::{BrowserConfig, Storage};

use crate::app::ExcaliburBrowserApp;

pub fn run(
    config: BrowserConfig,
    storage: Storage,
    runtime: Rc<CefRuntime>,
    url: String,
    instance: Option<crate::platform::Instance>,
) -> ExitCode {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Excalibur")
            .with_inner_size([1200.0, 780.0])
            .with_decorations(false)
            .with_min_inner_size([640.0, 420.0])
            .with_icon(egui::IconData {
                // ZTL knot, silver on transparent; raw RGBA so no image decoder is needed.
                rgba: include_bytes!("../assets/icon-128.rgba").to_vec(),
                width: 128,
                height: 128,
            }),
        ..Default::default()
    };

    let runtime_for_ui = runtime.clone();
    let ui_result = eframe::run_native(
        "Excalibur",
        options,
        Box::new(move |cc| {
            Ok(Box::new(ExcaliburBrowserApp::new(
                cc,
                config,
                storage,
                runtime_for_ui,
                url,
                instance,
            )))
        }),
    );

    runtime.shutdown_cleanly();

    if let Err(err) = ui_result {
        eprintln!("Excalibur UI error: {err}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}
