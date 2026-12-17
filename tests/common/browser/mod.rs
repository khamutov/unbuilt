//! A small driver of a headless Chrome through the Chrome DevTools Protocol, with nothing but the
//! standard library and `serde_json`: a [`Browser`] that is started and stopped as one value, and a
//! [`Page`] for each window, which evaluates JavaScript, sends real input and reports the errors
//! that a page logs and the requests that fail.
//!
//! Every wait has a deadline, and a wait that runs out says what it waited for. Nothing here
//! panics or knows about tests, so that a command of the program could use it as it is.

#![allow(dead_code)]

mod cdp;
pub mod chrome;
mod websocket;

use cdp::{Event, Session};
use chrome::Chrome;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fmt;
use std::io;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

pub use websocket::handshake_cases;

/// How long a command to Chrome may take. A slow machine in CI is far slower than a laptop.
pub const DEADLINE: Duration = Duration::from_secs(15);
/// How long Chrome may take to start.
const LAUNCH: Duration = Duration::from_secs(30);
/// The pause between two looks at a condition that is waited for.
const POLL: Duration = Duration::from_millis(10);

#[derive(Debug)]
pub enum Error {
    /// The connection to Chrome, or a process.
    Io(io::Error),
    /// Chrome did not start, in its own words when it gave any.
    Launch(String),
    /// Chrome answered with an error, or with something the protocol does not say.
    Protocol(String),
    /// JavaScript that was evaluated threw.
    Script(String),
    /// What was waited for did not happen in time.
    Timeout(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "the connection to Chrome failed: {e}"),
            Error::Launch(why) => write!(f, "Chrome did not start: {why}"),
            Error::Protocol(why) => write!(f, "Chrome answered an error: {why}"),
            Error::Script(why) => write!(f, "the script threw: {why}"),
            Error::Timeout(what) => write!(f, "waited in vain for {what}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error::Io(e)
    }
}

/// Something a page did wrong that a person with the browser's console open would see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// `console.error`, a failed `console.assert`, or an error that the browser logged.
    Console(String),
    /// An exception that no script caught.
    Exception(String),
    /// A request that the server answered with a status of 400 or more.
    Status { url: String, status: u16 },
    /// A request that got no answer, as a refused connection. A request that the page canceled
    /// itself, as when a frame it was loading is removed, is no problem.
    Failed { url: String, error: String },
}

/// A place on the page, in CSS pixels from the top left of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// The keys held during an input, as the protocol counts them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Modifiers = Modifiers(0);
    pub const ALT: Modifiers = Modifiers(1);
    pub const CTRL: Modifiers = Modifiers(2);
    pub const META: Modifiers = Modifiers(4);
    pub const SHIFT: Modifiers = Modifiers(8);

    /// The key that saves or sends with Enter on this system: Cmd on macOS and Ctrl elsewhere.
    pub fn command() -> Modifiers {
        if cfg!(target_os = "macos") {
            Modifiers::META
        } else {
            Modifiers::CTRL
        }
    }

    fn types_text(self) -> bool {
        self.0 & (Modifiers::ALT.0 | Modifiers::CTRL.0 | Modifiers::META.0) == 0
    }
}

impl std::ops::BitOr for Modifiers {
    type Output = Modifiers;
    fn bitor(self, other: Modifiers) -> Modifiers {
        Modifiers(self.0 | other.0)
    }
}

/// The color scheme that the page's system asks for, which `prefers-color-scheme` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Light,
    Dark,
}

/// A headless Chrome. Dropping it stops Chrome and removes its profile.
pub struct Browser {
    control: Mutex<Session>,
    /// `127.0.0.1:PORT`, where Chrome listens.
    host: String,
    /// Held for its drop, which stops Chrome.
    _chrome: Chrome,
}

impl Browser {
    pub fn launch(binary: &Path) -> Result<Browser, Error> {
        let chrome = Chrome::launch(binary, LAUNCH)?;
        let host = chrome
            .endpoint
            .trim_start_matches("ws://")
            .split('/')
            .next()
            .unwrap_or_default()
            .to_owned();
        let control = Session::connect(&chrome.endpoint, DEADLINE)?;
        Ok(Browser {
            control: Mutex::new(control),
            host,
            _chrome: chrome,
        })
    }

    /// The product and version, such as `Chrome/158.0.8127.108`.
    pub fn version(&self) -> Result<String, Error> {
        let answer = self
            .control()
            .call("Browser.getVersion", json!({}), DEADLINE)?;
        Ok(answer["product"].as_str().unwrap_or_default().to_owned())
    }

    /// A new window on `about:blank`, 1440 by 900 pixels at a scale of 1, in the light scheme and
    /// with reduced motion, so that a move of the view is one step and not an animation.
    pub fn page(&self) -> Result<Page<'_>, Error> {
        let answer = self.control().call(
            "Target.createTarget",
            json!({ "url": "about:blank", "newWindow": true }),
            DEADLINE,
        )?;
        let target = answer["targetId"]
            .as_str()
            .ok_or_else(|| Error::Protocol("Target.createTarget gave no targetId".into()))?
            .to_owned();
        let url = format!("ws://{}/devtools/page/{target}", self.host);
        let session = match Session::connect(&url, DEADLINE) {
            Ok(session) => session,
            Err(e) => {
                self.close(&target);
                return Err(e);
            }
        };
        let mut page = Page {
            browser: self,
            target,
            session,
            problems: Vec::new(),
            requests: HashMap::new(),
            scheme: Scheme::Light,
        };
        for method in [
            "Page.enable",
            "Runtime.enable",
            "Log.enable",
            "Network.enable",
        ] {
            page.call(method, json!({}))?;
        }
        // A window that is not in front would have no focus, and a page without focus takes keys
        // differently, so each page acts as the focused one.
        page.call(
            "Emulation.setFocusEmulationEnabled",
            json!({ "enabled": true }),
        )?;
        page.viewport(1440, 900)?;
        page.media()?;
        Ok(page)
    }

    fn control(&self) -> MutexGuard<'_, Session> {
        self.control.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn close(&self, target: &str) {
        let _ = self.control().call(
            "Target.closeTarget",
            json!({ "targetId": target }),
            DEADLINE,
        );
    }
}

/// One window of the browser. Dropping it closes the window.
pub struct Page<'b> {
    browser: &'b Browser,
    target: String,
    session: Session,
    problems: Vec<Problem>,
    /// The address of each request, by its id, for a failure that names only the id.
    requests: HashMap<String, String>,
    scheme: Scheme,
}

impl Page<'_> {
    /// Starts loading `url`. It returns before the page has loaded, so wait for what the page
    /// shows.
    pub fn navigate(&mut self, url: &str) -> Result<(), Error> {
        let answer = self.call("Page.navigate", json!({ "url": url }))?;
        match answer["errorText"].as_str() {
            Some(error) if !error.is_empty() => Err(Error::Protocol(format!("{url}: {error}"))),
            _ => Ok(()),
        }
    }

    /// The value of a JavaScript expression in the page, as JSON. A promise is awaited. A value
    /// that JSON has no form for, as `undefined`, is `null`.
    pub fn eval(&mut self, expression: &str) -> Result<Value, Error> {
        let mut answer = self.call(
            "Runtime.evaluate",
            json!({ "expression": expression, "returnByValue": true, "awaitPromise": true }),
        )?;
        if let Some(details) = answer.get("exceptionDetails") {
            let why = details["exception"]["description"]
                .as_str()
                .or_else(|| details["text"].as_str())
                .unwrap_or("an exception with no description");
            return Err(Error::Script(format!("{why}\nin: {expression}")));
        }
        Ok(answer["result"]["value"].take())
    }

    /// [`Page::eval`], read as a `T`.
    pub fn value<T: DeserializeOwned>(&mut self, expression: &str) -> Result<T, Error> {
        let value = self.eval(expression)?;
        serde_json::from_value(value.clone()).map_err(|e| {
            Error::Protocol(format!(
                "{value} is not what was asked for ({e})\nin: {expression}"
            ))
        })
    }

    /// Looks at `condition` until it is truthy and returns its value, or fails after `timeout`
    /// with `what` and the last value. A condition that throws, as one that reads a page that is
    /// still on its way, counts as false.
    pub fn wait_for(
        &mut self,
        what: &str,
        condition: &str,
        timeout: Duration,
    ) -> Result<Value, Error> {
        let until = Instant::now() + timeout;
        loop {
            let last = match self.eval(condition) {
                Ok(value) if truthy(&value) => return Ok(value),
                Ok(value) => value.to_string(),
                Err(Error::Script(why) | Error::Protocol(why)) => why,
                Err(e) => return Err(e),
            };
            if Instant::now() >= until {
                return Err(Error::Timeout(format!(
                    "{what} within {timeout:?}; the last look gave {last}"
                )));
            }
            thread::sleep(POLL);
        }
    }

    /// Waits until the page has drawn two more frames, so that whatever the last input made it do
    /// before its next frame has been drawn.
    pub fn drawn(&mut self) -> Result<(), Error> {
        self.eval("new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done(true))))")?;
        Ok(())
    }

    pub fn mouse_move(&mut self, to: Point, buttons: u8) -> Result<(), Error> {
        self.mouse("mouseMoved", to, "none", buttons, 0)
    }

    /// A press and a release of the main button at one place, which is a click.
    pub fn click(&mut self, at: Point) -> Result<(), Error> {
        self.mouse_move(at, 0)?;
        self.mouse("mousePressed", at, "left", 1, 1)?;
        self.mouse("mouseReleased", at, "left", 0, 1)?;
        self.drawn()
    }

    /// A press of the main button at `from`, a move in steps to `to`, and a release there.
    pub fn drag(&mut self, from: Point, to: Point) -> Result<(), Error> {
        const STEPS: u32 = 8;
        self.mouse_move(from, 0)?;
        self.mouse("mousePressed", from, "left", 1, 1)?;
        for step in 1..=STEPS {
            let t = f64::from(step) / f64::from(STEPS);
            let at = Point {
                x: from.x + (to.x - from.x) * t,
                y: from.y + (to.y - from.y) * t,
            };
            self.mouse_move(at, 1)?;
        }
        self.mouse("mouseReleased", to, "left", 0, 1)?;
        self.drawn()
    }

    /// A turn of the wheel, or a scroll of a trackpad, of `dx` and `dy` pixels with the pointer at
    /// `at`, with `modifiers` held.
    pub fn wheel(
        &mut self,
        at: Point,
        dx: f64,
        dy: f64,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        self.mouse_move(at, 0)?;
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mouseWheel", "x": at.x, "y": at.y, "deltaX": dx, "deltaY": dy,
                "modifiers": modifiers.0,
            }),
        )?;
        self.drawn()
    }

    /// A press and a release of a key: one character, such as `"1"` or `"["`, or the name of a key,
    /// such as `"ArrowLeft"`, `"Escape"` or `"Enter"`.
    pub fn press(&mut self, key: &str, modifiers: Modifiers) -> Result<(), Error> {
        let (code, keycode, text) = key_of(key)?;
        let text = text.filter(|_| modifiers.types_text());
        let down = json!({
            "type": if text.is_some() { "keyDown" } else { "rawKeyDown" },
            "key": key, "code": code, "windowsVirtualKeyCode": keycode,
            "nativeVirtualKeyCode": keycode, "modifiers": modifiers.0,
            "text": text.unwrap_or_default(), "unmodifiedText": text.unwrap_or_default(),
        });
        self.call("Input.dispatchKeyEvent", down)?;
        let up = json!({
            "type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": keycode,
            "nativeVirtualKeyCode": keycode, "modifiers": modifiers.0,
        });
        self.call("Input.dispatchKeyEvent", up)?;
        self.drawn()
    }

    /// Text typed into the focused field, as an input method commits it.
    pub fn type_text(&mut self, text: &str) -> Result<(), Error> {
        self.call("Input.insertText", json!({ "text": text }))?;
        self.drawn()
    }

    /// The size of the window, in CSS pixels at a scale of 1.
    pub fn viewport(&mut self, width: u32, height: u32) -> Result<(), Error> {
        self.call(
            "Emulation.setDeviceMetricsOverride",
            json!({ "width": width, "height": height, "deviceScaleFactor": 1, "mobile": false }),
        )?;
        Ok(())
    }

    pub fn color_scheme(&mut self, scheme: Scheme) -> Result<(), Error> {
        self.scheme = scheme;
        self.media()
    }

    /// Every console error, exception and failed request since the page opened, in order.
    pub fn problems(&mut self) -> Result<Vec<Problem>, Error> {
        let events = self.session.events()?;
        self.note(events);
        Ok(self.problems.clone())
    }

    /// The system of the page asks for its color scheme, and always for reduced motion, so that a
    /// move of the view that a page animates is one step that is done when the input that made it
    /// is.
    fn media(&mut self) -> Result<(), Error> {
        let scheme = match self.scheme {
            Scheme::Light => "light",
            Scheme::Dark => "dark",
        };
        self.call(
            "Emulation.setEmulatedMedia",
            json!({ "features": [
                { "name": "prefers-color-scheme", "value": scheme },
                { "name": "prefers-reduced-motion", "value": "reduce" },
            ] }),
        )?;
        Ok(())
    }

    fn mouse(
        &mut self,
        kind: &str,
        at: Point,
        button: &str,
        buttons: u8,
        clicks: u8,
    ) -> Result<(), Error> {
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": kind, "x": at.x, "y": at.y, "button": button, "buttons": buttons,
                "clickCount": clicks,
            }),
        )?;
        Ok(())
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, Error> {
        let answer = self.session.call(method, params, DEADLINE);
        if let Ok(events) = self.session.events() {
            self.note(events);
        }
        answer
    }

    fn note(&mut self, events: Vec<Event>) {
        for Event { method, params } in events {
            let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
            match method.as_str() {
                "Runtime.consoleAPICalled"
                    if matches!(params["type"].as_str(), Some("error" | "assert")) =>
                {
                    let words: Vec<String> = params["args"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|arg| match &arg["value"] {
                            Value::String(s) => s.clone(),
                            Value::Null => text(&arg["description"]),
                            other => other.to_string(),
                        })
                        .collect();
                    self.problems.push(Problem::Console(words.join(" ")));
                }
                "Runtime.exceptionThrown" => {
                    let details = &params["exceptionDetails"];
                    let description = details["exception"]["description"]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| text(&details["text"]));
                    self.problems.push(Problem::Exception(description));
                }
                // A request that failed is told by the network events, with its address.
                "Log.entryAdded"
                    if params["entry"]["level"] == "error"
                        && params["entry"]["source"] != "network" =>
                {
                    self.problems
                        .push(Problem::Console(text(&params["entry"]["text"])));
                }
                "Network.requestWillBeSent" => {
                    self.requests
                        .insert(text(&params["requestId"]), text(&params["request"]["url"]));
                }
                "Network.responseReceived" => {
                    let status = params["response"]["status"].as_u64().unwrap_or_default();
                    if status >= 400 {
                        self.problems.push(Problem::Status {
                            url: text(&params["response"]["url"]),
                            status: u16::try_from(status).unwrap_or(u16::MAX),
                        });
                    }
                }
                "Network.loadingFailed" if params["canceled"] != true => {
                    let url = self
                        .requests
                        .get(params["requestId"].as_str().unwrap_or_default())
                        .cloned()
                        .unwrap_or_default();
                    self.problems.push(Problem::Failed {
                        url,
                        error: text(&params["errorText"]),
                    });
                }
                _ => {}
            }
        }
    }
}

impl Drop for Page<'_> {
    fn drop(&mut self) {
        self.browser.close(&self.target);
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// The physical key and the key code of a key, as a US keyboard has them, and the text it types.
fn key_of(key: &str) -> Result<(String, u32, Option<&str>), Error> {
    let named = match key {
        "Escape" => Some(("Escape", 27, None)),
        "Enter" => Some(("Enter", 13, Some("\r"))),
        "Tab" => Some(("Tab", 9, None)),
        "Backspace" => Some(("Backspace", 8, None)),
        "ArrowLeft" => Some(("ArrowLeft", 37, None)),
        "ArrowUp" => Some(("ArrowUp", 38, None)),
        "ArrowRight" => Some(("ArrowRight", 39, None)),
        "ArrowDown" => Some(("ArrowDown", 40, None)),
        " " => Some(("Space", 32, Some(" "))),
        _ => None,
    };
    if let Some((code, keycode, text)) = named {
        return Ok((code.to_owned(), keycode, text));
    }
    let mut chars = key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return Err(Error::Protocol(format!("no key is named {key:?}")));
    };
    let (code, keycode) = match c {
        'a'..='z' | 'A'..='Z' => {
            let upper = c.to_ascii_uppercase();
            (format!("Key{upper}"), u32::from(upper))
        }
        '0'..='9' => (format!("Digit{c}"), u32::from(c)),
        '[' => ("BracketLeft".to_owned(), 219),
        ']' => ("BracketRight".to_owned(), 221),
        '-' => ("Minus".to_owned(), 189),
        '=' | '+' => ("Equal".to_owned(), 187),
        '/' | '?' => ("Slash".to_owned(), 191),
        '\\' | '|' => ("Backslash".to_owned(), 220),
        _ => (String::new(), 0),
    };
    Ok((code, keycode, Some(key)))
}
