//! A report of a problem, which goes to the developer through the website (`report-server/`).

use eframe::egui;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use super::FreeInkApp;
use crate::updater::CURRENT_VERSION;

const ADDRESS: &str = "https://huythedev.com/freeink/api/report";
/// As much of `crash.log` as is sent: the last few crashes.
const LOG_BYTES: u64 = 20_000;

#[derive(Default)]
pub struct Report {
    pub open: bool,
    /// What the user typed stays until it is sent, also when the dialog is closed.
    pub message: String,
    pub email: String,
    pub with_log: bool,
    pub error: Option<&'static str>,
    sending: Option<Receiver<Result<(), &'static str>>>,
}

impl Report {
    pub fn is_sending(&self) -> bool {
        self.sending.is_some()
    }
}

/// What a report tells about the computer.
pub fn system() -> String {
    // The release has what reads the registry.
    #[cfg(all(windows, not(debug_assertions)))]
    let build = {
        let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let root = windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
        crate::file_type::read(root, key, "CurrentBuildNumber").unwrap_or_default()
    };
    #[cfg(not(all(windows, not(debug_assertions))))]
    let build = "";
    let system = std::env::consts::OS;
    let store = if freeink_io::from_store() {
        " Store"
    } else {
        ""
    };
    format!("{system} {build} {}{store}", std::env::consts::ARCH).replace("  ", " ")
}

fn send(address: &str, report: serde_json::Value) -> Result<(), &'static str> {
    let sent = ureq::post(address)
        .set("User-Agent", &format!("FreeInk/{CURRENT_VERSION}"))
        .timeout(Duration::from_secs(20))
        .send_json(report);
    match sent {
        // Anything else is not from the server of the reports.
        Ok(answer) if answer.status() == 204 => Ok(()),
        Err(ureq::Error::Status(400, _)) => Err("Check the email address."),
        Err(ureq::Error::Status(429, _)) => Err("Too many reports. Try again in a minute."),
        _ => Err("Could not send it. Check the internet connection and try again."),
    }
}

impl FreeInkApp {
    /// The file with the last crashes, if there were any.
    pub fn crash_log(&self) -> Option<PathBuf> {
        let file = self.library_path()?.with_file_name("crash.log");
        file.is_file().then_some(file)
    }

    pub fn send_report(&mut self, ctx: &egui::Context) {
        self.send_report_to(ADDRESS, ctx);
    }

    fn send_report_to(&mut self, address: &'static str, ctx: &egui::Context) {
        let log = self.crash_log().filter(|_| self.report.with_log);
        let log = log.and_then(|file| {
            let mut file = std::fs::File::open(file).ok()?;
            let start = file.metadata().ok()?.len().saturating_sub(LOG_BYTES);
            file.seek(SeekFrom::Start(start)).ok()?;
            let mut end = Vec::new();
            file.read_to_end(&mut end).ok()?;
            Some(String::from_utf8_lossy(&end).into_owned())
        });
        let report = serde_json::json!({
            "source": "app",
            "message": self.report.message,
            "email": self.report.email.trim(),
            "version": CURRENT_VERSION,
            "system": system(),
            "log": log,
        });
        let (done, sending) = std::sync::mpsc::channel();
        self.report.sending = Some(sending);
        self.report.error = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = done.send(send(address, report));
            ctx.request_repaint();
        });
    }

    pub fn poll_report(&mut self) {
        let result = match self.report.sending.as_ref().map(|s| s.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(result)) => result,
            Some(Err(TryRecvError::Disconnected)) => Err("Could not send it."),
        };
        self.report.sending = None;
        match result {
            Ok(()) => {
                // The address stays for the next report.
                self.report = Report {
                    email: std::mem::take(&mut self.report.email),
                    ..Report::default()
                };
                self.show_toast(self.t("Report sent. Thank you!"), None, None);
            }
            Err(error) => {
                self.report.error = Some(error);
                if !self.report.open {
                    self.show_toast(self.t(error), None, None);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    /// Answers one request on this computer, and returns its body.
    fn serve(status: &'static str) -> (&'static str, std::thread::JoinHandle<serde_json::Value>) {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", server.local_addr().unwrap()).leak();
        let got = std::thread::spawn(move || {
            let mut request = BufReader::new(server.accept().unwrap().0);
            let mut length = 0;
            loop {
                let mut line = String::new();
                request.read_line(&mut line).unwrap();
                let line = line.trim().to_lowercase();
                if let Some(n) = line.strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                if line.is_empty() {
                    break;
                }
            }
            let mut body = vec![0; length];
            request.read_exact(&mut body).unwrap();
            let answer = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n");
            request.get_mut().write_all(answer.as_bytes()).unwrap();
            serde_json::from_slice(&body).unwrap()
        });
        (address, got)
    }

    #[test]
    fn a_report_is_kept_until_it_is_sent() {
        let dir =
            std::env::temp_dir().join(format!("freeink-app-report-{}", super::super::new_id()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("crash.log"),
            format!("old{}new", " ".repeat(30_000)),
        )
        .unwrap();
        let store = freeink_io::NotebookStore::open_path(dir.join("freeink.db"));
        let mut app = FreeInkApp::with_store(store, Vec::new());
        app.report.open = true;
        app.report.message = "Bút không vẽ".into();
        app.report.email = " me@example.com ".into();
        let mut send = |status, with_log| {
            let (address, got) = serve(status);
            app.report.with_log = with_log;
            app.send_report_to(address, &egui::Context::default());
            while app.report.is_sending() {
                app.poll_report();
            }
            let report = &app.report;
            let state = (
                report.open,
                report.message.is_empty(),
                report.error.is_some(),
            );
            (got.join().unwrap(), state)
        };
        // A page of a hotel's network, for example, also says that all is well.
        for status in ["429 Slow", "502 Down", "200 OK"] {
            let (report, state) = send(status, false);
            assert_eq!(state, (true, false, true), "{status}");
            assert!(report["log"].is_null(), "only when asked");
        }
        let (report, state) = send("204 Sent", true);
        assert_eq!(state, (false, true, false));
        assert_eq!(report["message"], "Bút không vẽ");
        assert_eq!(report["email"], "me@example.com");
        assert_eq!(report["version"], CURRENT_VERSION);
        let log = report["log"].as_str().unwrap();
        assert!(log.ends_with("new") && !log.contains("old"));
        drop(app);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
