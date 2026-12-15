//! Upload requests and owned, cancel-on-drop continuations for the drawer picker.

use std::{path::Path, sync::Arc};

use cef::{rc::Rc, *};

use super::{read_cef_string_list, CefEvent, ClientContext};

pub struct FileDialogRequest {
    pub multiple: bool,
    pub filters: Vec<String>,
    extensions: Vec<String>,
    callback: Option<FileDialogCallback>,
}

impl std::fmt::Debug for FileDialogRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileDialogRequest")
            .field("multiple", &self.multiple)
            .field("filters", &self.filters)
            .finish_non_exhaustive()
    }
}

impl FileDialogRequest {
    pub fn accepts(&self, path: &Path) -> bool {
        accepts(path, self.filters.is_empty(), &self.extensions)
    }

    pub fn select(&mut self, paths: &[std::path::PathBuf]) -> Result<(), &'static str> {
        if paths.is_empty() || (!self.multiple && paths.len() != 1) {
            return Err("Select the required number of files.");
        }
        let mut list = CefStringList::new();
        for path in paths {
            let Some(text) = path.to_str() else {
                return Err("This filename cannot be represented by CEF.");
            };
            if !path.is_absolute() || text.contains('\0') || !path.is_file() || !self.accepts(path)
            {
                return Err("A selected file is missing or does not match the accepted types.");
            }
            if !list.append(text) {
                return Err("Could not prepare the selected filenames.");
            }
        }
        if let Some(callback) = self.callback.take() {
            // CEF marshals Continue/Cancel to its UI thread when called from egui.
            callback.cont(Some(&mut list));
        }
        Ok(())
    }
}

impl Drop for FileDialogRequest {
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            callback.cancel();
        }
    }
}

fn accepts(path: &Path, unrestricted: bool, extensions: &[String]) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let name = name.to_ascii_lowercase();
    unrestricted || extensions.iter().any(|extension| name.ends_with(extension))
}

wrap_dialog_handler! {
    pub struct ExcaliburDialogHandler {
        ctx: Arc<ClientContext>,
    }

    impl DialogHandler {
        fn on_file_dialog(
            &self,
            _browser: Option<&mut Browser>,
            mode: FileDialogMode,
            _title: Option<&CefString>,
            _default_file_path: Option<&CefString>,
            accept_filters: Option<&mut CefStringList>,
            _accept_extensions: Option<&mut CefStringList>,
            _accept_descriptions: Option<&mut CefStringList>,
            callback: Option<&mut FileDialogCallback>,
        ) -> i32 {
            let Some(callback) = callback else { return 1 };
            if self.ctx.handle.is_closing()
                || !matches!(mode, FileDialogMode::OPEN | FileDialogMode::OPEN_MULTIPLE)
            {
                callback.cancel();
                return 1;
            }
            let filters = accept_filters.map(read_cef_string_list).unwrap_or_default();
            let mut extensions = Vec::new();
            for filter in &filters {
                if filter.starts_with('.') {
                    extensions.push(filter.to_ascii_lowercase());
                } else {
                    let mut expanded = CefStringList::new();
                    get_extensions_for_mime_type(
                        Some(&CefString::from(filter.as_str())), Some(&mut expanded));
                    extensions.extend(read_cef_string_list(&mut expanded).into_iter()
                        .map(|extension| format!(".{}", extension.trim_start_matches('.').to_ascii_lowercase())));
                }
            }
            self.ctx.state.emit(CefEvent::FileDialog {
                tab_id: self.ctx.tab_id,
                request: FileDialogRequest {
                    multiple: mode == FileDialogMode::OPEN_MULTIPLE,
                    filters,
                    extensions,
                    callback: Some(callback.clone()),
                },
            });
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_match_complete_suffixes_and_fail_closed() {
        let extensions = vec![".png".into(), ".tar.gz".into()];
        assert!(accepts(Path::new("PHOTO.PNG"), false, &extensions));
        assert!(accepts(Path::new("archive.tar.gz"), false, &extensions));
        assert!(!accepts(Path::new("photo.png.exe"), false, &extensions));
        assert!(!accepts(Path::new("png"), false, &extensions));
        assert!(!accepts(Path::new("unknown.bin"), false, &[]));
        assert!(accepts(Path::new("anything"), true, &[]));
    }

    #[test]
    fn selection_requires_files_and_respects_single_mode() {
        let mut request = FileDialogRequest {
            multiple: false,
            filters: Vec::new(),
            extensions: Vec::new(),
            callback: None,
        };
        assert!(request.select(&[]).is_err());
        assert!(request.select(&["one".into(), "two".into()]).is_err());
    }
}
