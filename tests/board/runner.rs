//! The runner of this test binary, which takes the place of the libtest harness. The tests share
//! one browser, started when the first test that needs it runs, and the browser must stop when the
//! tests end, whether they pass or not. A value that libtest's tests share lives in a static, and a
//! static is never dropped, so this runner owns the browser instead and drops it before it exits.
//!
//! It reads the arguments of libtest that `cargo test` passes on: names to filter by, `--exact`,
//! `--skip`, `--list`, `--ignored` and `--report-time`, and it accepts and ignores the rest. The
//! tests run one at a time, in the order of the table.

use crate::browser::{Browser, chrome};
use std::cell::OnceCell;
use std::env;
use std::io::Write;
use std::panic::{self, AssertUnwindSafe};
use std::process::ExitCode;
use std::time::Instant;

/// Set to `required` to make a missing browser fail the browser tests instead of skipping them.
const REQUIRED: &str = "UNBUILT_BROWSER";

pub enum Body {
    /// A test that runs the board in the shared browser.
    Browser(fn(&Browser)),
    /// A test of the driver's own parts, which needs no browser.
    Plain(fn()),
}

pub struct Case {
    pub name: &'static str,
    pub body: Body,
}

#[derive(Default)]
struct Args {
    filters: Vec<String>,
    skips: Vec<String>,
    exact: bool,
    list: bool,
    ignored: bool,
    report_time: bool,
}

impl Args {
    fn parse() -> Args {
        let mut args = Args::default();
        let mut words = env::args().skip(1);
        while let Some(word) = words.next() {
            match word.as_str() {
                "--exact" => args.exact = true,
                "--list" => args.list = true,
                "--ignored" => args.ignored = true,
                "--report-time" => args.report_time = true,
                "--skip" => args.skips.extend(words.next()),
                "--test-threads" | "--color" | "--format" | "--logfile" | "-Z"
                | "--shuffle-seed" => {
                    words.next();
                }
                _ if word.starts_with("--skip=") => {
                    args.skips.push(word["--skip=".len()..].to_owned());
                }
                _ if word.starts_with('-') => {}
                _ => args.filters.push(word),
            }
        }
        args
    }

    fn wants(&self, name: &str) -> bool {
        let matches = |pattern: &String| {
            if self.exact {
                name == pattern
            } else {
                name.contains(pattern.as_str())
            }
        };
        (self.filters.is_empty() || self.filters.iter().any(matches))
            && !self.skips.iter().any(matches)
    }
}

/// The browser, once a test has asked for it: running, missing, or broken with the reason.
enum Shared {
    Running(Browser),
    Missing,
    Broken(String),
}

fn start() -> Shared {
    let found = match chrome::find() {
        Ok(Some(path)) => path,
        Ok(None) => return Shared::Missing,
        Err(why) => return Shared::Broken(why),
    };
    match Browser::launch(&found) {
        Ok(browser) => {
            let version = browser.version().unwrap_or_default();
            println!("browser: {version} at {}", found.display());
            Shared::Running(browser)
        }
        Err(e) => Shared::Broken(format!("{}: {e}", found.display())),
    }
}

pub fn main(cases: &[Case]) -> ExitCode {
    if let Some(code) = chrome::watchdog() {
        return code;
    }
    let args = Args::parse();
    let chosen: Vec<&Case> = if args.ignored {
        Vec::new()
    } else {
        cases.iter().filter(|case| args.wants(case.name)).collect()
    };
    if args.list {
        for case in &chosen {
            println!("{}: test", case.name);
        }
        return ExitCode::SUCCESS;
    }
    let required = env::var(REQUIRED).is_ok_and(|v| v == "required");
    let began = Instant::now();
    let plural = if chosen.len() == 1 { "" } else { "s" };
    println!("\nrunning {} test{plural}", chosen.len());
    let shared = OnceCell::new();
    let mut failed = Vec::new();
    for case in &chosen {
        let started = Instant::now();
        let outcome = match case.body {
            Body::Plain(test) => panic::catch_unwind(test).is_ok(),
            Body::Browser(test) => match shared.get_or_init(start) {
                Shared::Running(browser) => {
                    panic::catch_unwind(AssertUnwindSafe(|| test(browser))).is_ok()
                }
                Shared::Missing if !required => {
                    println!(
                        "SKIP {}: no Chrome or Chromium was found. Set {} to the path of one to run the browser tests.",
                        case.name,
                        chrome::CHROME
                    );
                    true
                }
                Shared::Missing => {
                    eprintln!(
                        "{REQUIRED}=required, and no Chrome or Chromium was found. Set {} to the path of one.",
                        chrome::CHROME
                    );
                    false
                }
                Shared::Broken(why) => {
                    eprintln!("{why}");
                    false
                }
            },
        };
        let time = if args.report_time {
            format!(" <{:.3}s>", started.elapsed().as_secs_f64())
        } else {
            String::new()
        };
        println!(
            "test {} ... {}{time}",
            case.name,
            if outcome { "ok" } else { "FAILED" }
        );
        let _ = std::io::stdout().flush();
        if !outcome {
            failed.push(case.name);
        }
    }
    drop(shared);
    let passed = chosen.len() - failed.len();
    if !failed.is_empty() {
        println!("\nfailures:");
        for name in &failed {
            println!("    {name}");
        }
    }
    println!(
        "\ntest result: {}. {passed} passed; {} failed; 0 ignored; 0 measured; {} filtered out; finished in {:.2}s\n",
        if failed.is_empty() { "ok" } else { "FAILED" },
        failed.len(),
        cases.len() - chosen.len(),
        began.elapsed().as_secs_f64()
    );
    if failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(101)
    }
}
