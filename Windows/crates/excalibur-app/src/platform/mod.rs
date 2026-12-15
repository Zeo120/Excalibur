//! Windows: loads system fonts into egui.

#[cfg(not(target_os = "windows"))]
compile_error!(
    "This is the Windows build of Excalibur; build the other platform from its own folder."
);

use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

pub(crate) fn install_system_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut loaded_any = false;

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
        if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
            list.insert(0, "segoe_ui".to_owned());
        }
        loaded_any = true;
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_owned(), Arc::new(FontData::from_owned(bytes)));
        if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
            list.insert(0, "consolas".to_owned());
        }
        loaded_any = true;
    }

    if loaded_any {
        ctx.set_fonts(fonts);
    }
}

/// Single instance is not implemented on Windows yet; every launch opens its own window.
pub(crate) struct Instance;

pub(crate) enum Launch {
    Primary(Option<Instance>),
    #[allow(dead_code)]
    HandedOff,
}

pub(crate) fn claim_instance(_url: Option<&str>) -> Launch {
    Launch::Primary(None)
}

impl Instance {
    pub(crate) fn serve(&mut self, _on_url: impl Fn(String) + Send + 'static) {}
}
