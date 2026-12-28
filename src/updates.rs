//! Asks GitHub whether a newer release exists. Nothing is downloaded or
//! installed: the user gets a link to the release page.

use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use crate::{log, log_debug, log_warn};

pub const PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
const API: &str = "https://api.github.com/repos/dannyrush/flow-console/releases/latest";
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const AFTER_FAILURE: Duration = Duration::from_secs(60 * 60);

type Version = [u32; 3];

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum State {
    #[default]
    NotAsked,
    Asking,
    UpToDate,
    Newer(Version),
    Failed,
}

#[derive(Default)]
pub struct Updates {
    pub state: State,
    answer: Option<Receiver<Option<Version>>>,
    next: Option<Instant>,
    /// "LATER" was clicked for this one.
    dismissed: Option<Version>,
}

pub fn show(v: Version) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}

impl Updates {
    /// The version to tell the user about.
    pub fn news(&self) -> Option<Version> {
        match self.state {
            State::Newer(v) if self.dismissed != Some(v) => Some(v),
            _ => None,
        }
    }

    pub fn later(&mut self) {
        self.dismissed = self.news().or(self.dismissed);
    }

    /// Starts a check in the background unless one is running.
    pub fn check(&mut self) {
        if self.answer.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(latest());
        });
        self.answer = Some(rx);
        // A version already found stays visible while asking again.
        if !matches!(self.state, State::Newer(_)) {
            self.state = State::Asking;
        }
    }

    /// Called regularly; `automatic` is the switch in the preferences.
    pub fn tick(&mut self, automatic: bool) {
        match self.answer.as_ref().map(Receiver::try_recv) {
            None => {
                if automatic && self.next.is_none_or(|t| t <= Instant::now()) {
                    self.check();
                }
            }
            Some(Err(TryRecvError::Empty)) => {}
            Some(answer) => {
                self.answer = None;
                self.finish(answer.ok().flatten());
            }
        }
    }

    fn finish(&mut self, latest: Option<Version>) {
        let own = parse(env!("CARGO_PKG_VERSION")).unwrap_or_default();
        self.next = Some(Instant::now() + if latest.is_some() { EVERY } else { AFTER_FAILURE });
        self.state = match latest {
            Some(v) if v > own => {
                log!("[APP] Version {} is available", show(v));
                State::Newer(v)
            }
            Some(_) => State::UpToDate,
            None if matches!(self.state, State::Newer(_)) => self.state,
            None => State::Failed,
        };
    }

    /// Demo mode only.
    pub fn pretend(&mut self) {
        self.state = State::Newer([9, 0, 0]);
    }
}

/// "v1.2.3" or "1.2.3"; anything else is not a release of this program.
fn parse(tag: &str) -> Option<Version> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.').map(|n| n.parse().ok());
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(version)
}

fn read_answer(json: &[u8]) -> Option<Version> {
    let answer: serde_json::Value = serde_json::from_slice(json).ok()?;
    parse(answer.get("tag_name")?.as_str()?)
}

/// Uses the curl that comes with Windows 10+ and macOS. Linux may only have wget.
fn latest() -> Option<Version> {
    let answer = match ask(curl()) {
        Err(e) if cfg!(not(windows)) && e.kind() == std::io::ErrorKind::NotFound => ask(wget()),
        answer => answer,
    };
    match answer {
        Ok(json) => {
            let version = read_answer(&json);
            log_debug!("[APP] Latest release: {}", version.map_or("not understood".into(), show));
            version
        }
        Err(e) => {
            log_warn!("[APP] Could not look for a new version: {}", e);
            None
        }
    }
}

const ACCEPT: &str = "Accept: application/vnd.github+json";

fn curl() -> Command {
    let mut curl = if cfg!(windows) {
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        Command::new(std::path::Path::new(&windows).join("System32").join("curl.exe"))
    } else {
        Command::new("curl")
    };
    // -q: the user's own curl settings do not matter here.
    curl.args(["-q", "-sS", "--fail", "--max-time", "15", "--max-filesize", "1000000", "--proto", "=https"])
        .args(["--user-agent", "flow-console", "--header", ACCEPT, API]);
    curl
}

fn wget() -> Command {
    let mut wget = Command::new("wget");
    wget.args(["--no-config", "-nv", "-O", "-", "--timeout=15", "--tries=1", "--max-redirect=0"])
        .args(["--user-agent=flow-console", "--header", ACCEPT, API]);
    wget
}

/// What the program prints.
fn ask(mut program: Command) -> std::io::Result<Vec<u8>> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        program.creation_flags(CREATE_NO_WINDOW);
    }
    let out = program.stdin(Stdio::null()).output()?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(std::io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(parse("v1.0.10") > parse("1.0.9"));
        assert!(parse("v2.0.0") > parse("v1.99.99"));
        for odd in ["", "v1.0", "v1.0.0.1", "1.0.0-beta", "latest"] {
            assert_eq!(parse(odd), None, "{odd}");
        }
        assert!(parse(env!("CARGO_PKG_VERSION")).is_some());
        assert_eq!(read_answer(br#"{"tag_name":"v1.2.3","draft":false}"#), Some([1, 2, 3]));
        assert_eq!(read_answer(b"<html>"), None);
    }

    #[test]
    fn a_new_version_is_shown_until_later_is_clicked() {
        let mut u = Updates::default();
        u.finish(Some([0, 9, 9]));
        assert_eq!((u.state, u.news()), (State::UpToDate, None));
        u.finish(Some([9, 0, 0]));
        assert_eq!(u.news(), Some([9, 0, 0]));
        // No internet later on does not hide it.
        u.finish(None);
        assert_eq!(u.news(), Some([9, 0, 0]));
        u.later();
        assert_eq!(u.news(), None);
        u.finish(Some([9, 0, 1]));
        assert_eq!(u.news(), Some([9, 0, 1]));
    }

    /// Needs the internet: cargo test -- --ignored
    #[test]
    #[ignore]
    fn github_knows_the_latest_release() {
        assert!(latest().expect("an answer") >= [1, 0, 1]);
    }

    /// Needs the internet, too.
    #[test]
    #[ignore]
    #[cfg(target_os = "linux")]
    fn wget_does_instead_of_curl() {
        assert!(read_answer(&ask(wget()).unwrap()).expect("an answer") >= [1, 0, 1]);
    }
}
