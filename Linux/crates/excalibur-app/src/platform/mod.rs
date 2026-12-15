//! Windows: loads system fonts into egui.

#[cfg(not(target_os = "linux"))]
compile_error!(
    "This is the Linux build of Excalibur; build the other platform from its own folder."
);

pub(crate) fn install_system_fonts(_ctx: &egui::Context) {}

use std::io::{BufRead, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

/// The running window's end of the single-instance socket, in `$XDG_RUNTIME_DIR` (a 0700
/// folder only the user can open). The socket file is removed when this is dropped.
pub(crate) struct Instance {
    listener: Option<UnixListener>,
    path: PathBuf,
}

pub(crate) enum Launch {
    /// This process opens the window; `None` when the socket could not be set up.
    Primary(Option<Instance>),
    /// The URL was handed to a running window; this process should exit.
    HandedOff,
}

fn socket_path() -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty())?;
    let dir = PathBuf::from(dir);
    // Never fall back to a shared folder such as /tmp.
    dir.is_absolute().then(|| dir.join("excalibur.sock"))
}

/// Hands `url` (empty for a plain launch) to a running Excalibur, or claims the socket.
pub(crate) fn claim_instance(url: Option<&str>) -> Launch {
    let Some(path) = socket_path() else {
        return Launch::Primary(None);
    };
    if let Ok(mut stream) = UnixStream::connect(&path) {
        let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
        if writeln!(stream, "{}", url.unwrap_or("")).is_ok() {
            return Launch::HandedOff;
        }
    }
    // Nobody answered: any socket file left is from a crash.
    let _ = std::fs::remove_file(&path);
    match UnixListener::bind(&path) {
        Ok(listener) => Launch::Primary(Some(Instance {
            listener: Some(listener),
            path,
        })),
        Err(_) => Launch::Primary(None),
    }
}

impl Instance {
    /// Calls `on_url` with each URL a later launch sends (empty for a plain launch).
    pub(crate) fn serve(&mut self, on_url: impl Fn(String) + Send + 'static) {
        let Some(listener) = self.listener.take() else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("excalibur-instance".to_owned())
            .stack_size(64 * 1024)
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                    let mut line = String::new();
                    // One line of at most 8 KiB per launch.
                    let mut reader = std::io::BufReader::new(std::io::Read::take(stream, 8192));
                    if reader.read_line(&mut line).is_ok() {
                        on_url(line.trim().chars().filter(|c| !c.is_control()).collect());
                    }
                }
            });
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
