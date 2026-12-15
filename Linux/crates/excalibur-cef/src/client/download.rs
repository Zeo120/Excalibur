//! Saves downloads to the user's Downloads folder without a dialog (Alloy has none) and
//! reports their progress to the UI.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cef::{rc::Rc, *};

use super::{CefEvent, ClientContext, DownloadState};

wrap_download_handler! {
    pub struct ExcaliburDownloadHandler {
        ctx: Arc<ClientContext>,
    }

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            _url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            1
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            _download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(callback), Some(dir)) = (callback, excalibur_core::default_download_dir())
            else {
                return 0;
            };
            if std::fs::create_dir_all(&dir).is_err() {
                return 0;
            }
            let name = safe_file_name(&suggested_name.map(ToString::to_string).unwrap_or_default());
            let path = unused_path(&dir, &name);
            callback.cont(Some(&CefString::from(path.to_string_lossy().as_ref())), 0);
            self.ctx.state.emit(CefEvent::Download {
                name,
                percent: 0,
                state: DownloadState::InProgress,
            });
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            _callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else { return };
            let full_path = CefString::from(&item.full_path()).to_string();
            if full_path.is_empty() {
                return; // Not started yet: the path is set by on_before_download.
            }
            let state = if item.is_complete() != 0 {
                DownloadState::Complete
            } else if item.is_canceled() != 0 || item.is_interrupted() != 0 {
                DownloadState::Failed
            } else {
                DownloadState::InProgress
            };
            let name = Path::new(&full_path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.ctx.state.emit(CefEvent::Download {
                name,
                percent: item.percent_complete(),
                state,
            });
        }
    }
}

/// Keeps only the last path component and drops characters that are unsafe in file names.
fn safe_file_name(suggested: &str) -> String {
    let base = suggested.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let clean = clean.trim().trim_start_matches('.').to_owned();
    if clean.is_empty() {
        "download".to_owned()
    } else {
        clean
    }
}

/// `dir/name`, or `dir/stem (n).ext` when that file exists: never overwrites.
fn unused_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    (1..1000)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_cannot_escape_the_folder() {
        assert_eq!(safe_file_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_file_name("..\\evil.exe"), "evil.exe");
        assert_eq!(safe_file_name(".bashrc"), "bashrc");
        assert_eq!(safe_file_name(""), "download");
        assert_eq!(safe_file_name("a:b?.txt"), "ab.txt");
    }

    #[test]
    fn existing_files_are_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("excalibur-dl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"x").unwrap();
        assert_eq!(unused_path(&dir, "a.txt"), dir.join("a (1).txt"));
        assert_eq!(unused_path(&dir, "b.txt"), dir.join("b.txt"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
