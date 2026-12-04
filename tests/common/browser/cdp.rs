//! One connection of the Chrome DevTools Protocol: commands with an id, each answered by a message
//! with the same id, and events, which have a method and no id and can come at any time. Events
//! that arrive while a command waits for its answer are kept, in order, for the owner to read.

use super::Error;
use super::websocket::WebSocket;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub struct Session {
    socket: WebSocket,
    next: u64,
    events: VecDeque<Event>,
}

#[derive(Debug, Clone)]
pub struct Event {
    pub method: String,
    pub params: Value,
}

impl Session {
    pub fn connect(url: &str, timeout: Duration) -> Result<Session, Error> {
        Ok(Session {
            socket: WebSocket::connect(url, timeout)?,
            next: 0,
            events: VecDeque::new(),
        })
    }

    /// Sends a command and waits until `timeout` for its answer: the `result`, or the protocol's
    /// error as [`Error::Protocol`].
    pub fn call(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, Error> {
        self.next += 1;
        let id = self.next;
        self.socket
            .send(&json!({ "id": id, "method": method, "params": params }).to_string())?;
        let until = Instant::now() + timeout;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let Some(text) = self.socket.receive(left)? else {
                return Err(Error::Timeout(format!(
                    "the answer to {method} within {timeout:?}"
                )));
            };
            let mut message: Value = serde_json::from_str(&text)
                .map_err(|e| Error::Protocol(format!("a message that is not JSON ({e})")))?;
            if message["id"].as_u64() == Some(id) {
                if let Some(error) = message.get("error") {
                    return Err(Error::Protocol(format!(
                        "{method}: {}",
                        error["message"]
                            .as_str()
                            .unwrap_or("an error with no message")
                    )));
                }
                return Ok(message["result"].take());
            }
            if let Some(event) = Event::from(message) {
                self.events.push_back(event);
            }
        }
    }

    /// The events that have come so far, the kept ones first, without waiting for more.
    pub fn events(&mut self) -> Result<Vec<Event>, Error> {
        while let Some(text) = self.socket.receive(Duration::ZERO)? {
            if let Some(event) = serde_json::from_str(&text).ok().and_then(Event::from) {
                self.events.push_back(event);
            }
        }
        Ok(self.events.drain(..).collect())
    }
}

impl Event {
    fn from(mut message: Value) -> Option<Event> {
        let method = message.get("method")?.as_str()?.to_owned();
        Some(Event {
            method,
            params: message["params"].take(),
        })
    }
}
