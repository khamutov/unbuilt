//! Finding Chrome, starting it headless, and making sure that it stops.
//!
//! Chrome is not started by the program that drives it but by a watchdog: the same program, run
//! again with [`WATCHDOG`] set, in a process group of its own. The watchdog starts Chrome with a
//! profile folder of its own, tells the program where Chrome listens, and then reads its standard
//! input until it ends. The input ends when the program drops [`Chrome`], and also when the
//! program dies in any way, since the system closes the pipe then. Either way the watchdog kills
//! Chrome and removes the profile. Its own process group keeps a Ctrl-C at the terminal from
//! killing it before it has cleaned up. A program that launches Chrome calls [`watchdog`] first
//! thing in its `main`.

use super::Error;
use std::collections::VecDeque;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The path of a Chrome or Chromium binary, which goes before every place that is searched.
pub const CHROME: &str = "UNBUILT_CHROME";
/// Set on the watchdog, to the path of the binary it starts.
const WATCHDOG: &str = "UNBUILT_BROWSER_WATCHDOG";
/// The start of the names of the profile folders, in the system's temporary folder.
pub const PROFILE_PREFIX: &str = "unbuilt-browser-";
/// How long the watchdog waits for the last process of Chrome to let go of its standard error. The
/// helpers of Chrome let go within a few hundred milliseconds of the browser's end. A browser that
/// has run for about 20 seconds also starts a process of the system's updater, which keeps the pipe
/// open until about 45 seconds after the browser began. A longer wait would hold up the end of
/// every run that is longer than that, for nothing that the profile folder needs.
const GONE: Duration = Duration::from_secs(1);

/// Where a browser was found, by [`CHROME`] first and then in the usual places of macOS and Linux.
/// `Ok(None)` is no browser anywhere. An error is a [`CHROME`] that names no file, which is a
/// mistake and not a missing browser.
pub fn find() -> Result<Option<PathBuf>, String> {
    if let Some(named) = env::var_os(CHROME).filter(|v| !v.is_empty()) {
        let path = PathBuf::from(&named);
        return if path.is_file() {
            Ok(Some(path))
        } else {
            Err(format!(
                "{CHROME} is {}, which is not a file",
                path.display()
            ))
        };
    }
    let mut places: Vec<PathBuf> = Vec::new();
    let apps = [
        "Google Chrome.app/Contents/MacOS/Google Chrome",
        "Chromium.app/Contents/MacOS/Chromium",
    ];
    for root in [Some(PathBuf::from("/Applications")), home_apps()]
        .into_iter()
        .flatten()
    {
        places.extend(apps.iter().map(|app| root.join(app)));
    }
    let names = [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
    ];
    for dir in env::split_paths(&env::var_os("PATH").unwrap_or_default()) {
        places.extend(names.iter().map(|name| dir.join(name)));
    }
    Ok(places.into_iter().find(|place| place.is_file()))
}

fn home_apps() -> Option<PathBuf> {
    env::var_os("HOME").map(|home| PathBuf::from(home).join("Applications"))
}

/// A headless Chrome, started by a watchdog that this value holds.
pub struct Chrome {
    /// The browser's DevTools address, `ws://127.0.0.1:PORT/devtools/browser/ID`.
    pub endpoint: String,
    lifeline: Option<ChildStdin>,
    watchdog: Child,
}

impl Chrome {
    /// Starts `binary` through a watchdog and waits until `timeout` for it to listen.
    pub fn launch(binary: &Path, timeout: Duration) -> Result<Chrome, Error> {
        let mut command = Command::new(env::current_exe()?);
        command
            .env(WATCHDOG, binary)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut watchdog = command.spawn()?;
        let lifeline = watchdog.stdin.take();
        let said = watchdog.stdout.take().map(|out| {
            let (send, said) = mpsc::channel();
            thread::spawn(move || {
                let mut line = String::new();
                let _ = BufReader::new(out).read_line(&mut line);
                let _ = send.send(line.trim_end().to_owned());
            });
            said
        });
        let mut chrome = Chrome {
            endpoint: String::new(),
            lifeline,
            watchdog,
        };
        let line = said
            .and_then(|said| said.recv_timeout(timeout).ok())
            .unwrap_or_default();
        if !line.starts_with("ws://") {
            let why = if line.is_empty() {
                format!("it did not listen within {timeout:?}")
            } else {
                line
            };
            return Err(Error::Launch(why));
        }
        chrome.endpoint = line;
        Ok(chrome)
    }
}

impl Drop for Chrome {
    /// Ends the watchdog's input and waits for it, so that once this returns Chrome has stopped and
    /// its profile is gone.
    fn drop(&mut self) {
        drop(self.lifeline.take());
        let _ = self.watchdog.wait();
    }
}

/// Runs as the watchdog when this process is one, and returns its exit code, or `None` when the
/// process is not a watchdog.
pub fn watchdog() -> Option<ExitCode> {
    let binary = env::var_os(WATCHDOG)?;
    Some(watch(binary))
}

fn watch(binary: OsString) -> ExitCode {
    let say = |line: &str| {
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    };
    let profile = match profile() {
        Ok(profile) => profile,
        Err(e) => {
            say(&format!("no profile folder for Chrome: {e}"));
            return ExitCode::FAILURE;
        }
    };
    let started = Command::new(&binary)
        .args(FLAGS)
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("about:blank")
        .env_remove(WATCHDOG)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match started {
        Ok(child) => child,
        Err(e) => {
            say(&e.to_string());
            let _ = fs::remove_dir_all(&profile);
            return ExitCode::FAILURE;
        }
    };
    // Chrome writes where it listens to its standard error, and later only noise, which is read and
    // dropped so that a full pipe never stops it. Every process of Chrome holds that pipe, so its
    // end says that the last of them is gone.
    let (gone, ended) = mpsc::channel();
    if let Some(stderr) = child.stderr.take() {
        thread::spawn(move || {
            let mut tail = VecDeque::new();
            let mut told = false;
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                match line.strip_prefix("DevTools listening on ") {
                    Some(endpoint) if !told => {
                        say(endpoint);
                        told = true;
                    }
                    _ if !told => {
                        tail.push_back(line);
                        if tail.len() > 20 {
                            tail.pop_front();
                        }
                    }
                    _ => {}
                }
            }
            if !told {
                let words: Vec<String> = tail.into();
                say(&if words.is_empty() {
                    "it stopped before it listened".to_owned()
                } else {
                    words.join(" / ")
                });
            }
            let _ = gone.send(());
        });
    }
    let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
    let _ = child.kill();
    let _ = child.wait();
    let _ = ended.recv_timeout(GONE);
    let _ = fs::remove_dir_all(&profile);
    ExitCode::SUCCESS
}

/// What Chrome is started with: headless, on a free port, and quiet. It asks no network service for
/// updates, sync, metrics or extensions, and it keeps timers and drawing running in every window,
/// as a test page is never the one in front.
const FLAGS: &[&str] = &[
    "--headless=new",
    "--remote-debugging-port=0",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-background-networking",
    "--disable-background-timer-throttling",
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
    "--disable-component-update",
    "--disable-default-apps",
    "--disable-extensions",
    "--disable-sync",
    "--mute-audio",
    "--password-store=basic",
    "--use-mock-keychain",
    "--force-color-profile=srgb",
    "--window-size=1440,900",
];

/// A new empty folder for the profile, named for this process so that two runs never share one.
fn profile() -> io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or_default();
    let path = env::temp_dir().join(format!("{PROFILE_PREFIX}{}-{nanos}", std::process::id()));
    fs::create_dir(&path)?;
    Ok(path)
}
