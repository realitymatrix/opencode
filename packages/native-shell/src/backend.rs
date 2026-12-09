//! The OpenCode server side: a tokio runtime on its own thread that finds or
//! starts the server, keeps one session, streams its events and sends
//! prompts. The UI talks to it through two channels.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

use futures_util::StreamExt;
use opencode_api::client::Client;
use opencode_api::generated::*;
use opencode_api::transport::{Reqwest, Transport};
use opencode_service::connect::{self, Env, Options};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

use crate::transcript::Role;

/// From the UI.
#[derive(Debug)]
pub enum Cmd {
    Prompt(String),
    NewSession,
    Abort,
}

/// To the UI.
#[derive(Debug)]
pub enum Ev {
    Status(String),
    /// A new session became current.
    Session { title: String },
    Title(String),
    Busy(bool),
    /// A part's whole text so far.
    Part { id: String, role: Role, text: String },
    Error(String),
}

/// Starts the backend thread. `cmds` ends when the UI drops its sender.
pub fn spawn(cmds: Receiver<Cmd>, ev: Sender<Ev>) {
    let (tx, rx) = unbounded_channel();
    std::thread::spawn(move || {
        while let Ok(c) = cmds.recv() {
            if tx.send(c).is_err() {
                break;
            }
        }
    });
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(e) => return drop(ev.send(Ev::Error(format!("runtime: {e}")))),
        };
        if let Err(e) = rt.block_on(run(rx, ev.clone())) {
            let _ = ev.send(Ev::Error(e));
        }
    });
}

async fn run(mut cmds: UnboundedReceiver<Cmd>, ev: Sender<Ev>) -> Result<(), String> {
    let transport: Arc<dyn Transport> = Arc::new(Reqwest::default());
    let paths = opencode_local::paths::Paths::from_env().map_err(|e| format!("paths: {e}"))?;
    let options = Options {
        server: std::env::var("OPENCODE_SERVER").ok(),
        client_version: env!("CARGO_PKG_VERSION").to_owned(),
        standalone_fallback: true,
        ..Default::default()
    };
    // Held for the whole run: a standalone server stops when it drops.
    let connection = connect::resolve(transport.clone(), &paths, &Env::from_env(), &options).await.map_err(|e| e.message)?;
    let client = connection.endpoint.client(transport).map_err(|e| e.error_message())?;
    let _ = ev.send(Ev::Status(format!("connected · server {}", connection.version)));

    let mut session = new_session(&client, &ev).await?;
    let sub = client.event_subscribe(&EventSubscribeInput::default()).await.map_err(|e| e.error_message())?;
    let mut events = Box::pin(sub.events(|| {}));
    // Text so far per (assistant message, ordinal).
    let mut parts: HashMap<String, String> = HashMap::new();
    let _ = ev.send(Ev::Status("ready".into()));

    loop {
        tokio::select! {
            cmd = cmds.recv() => match cmd {
                None => break,
                Some(Cmd::NewSession) => {
                    session = new_session(&client, &ev).await?;
                    parts.clear();
                    let _ = ev.send(Ev::Status("ready".into()));
                }
                Some(Cmd::Abort) => {
                    let input = SessionInterruptInput { session_id: session.clone(), resume: None };
                    if let Err(e) = client.session_interrupt(&input).await {
                        let _ = ev.send(Ev::Error(e.error_message()));
                    }
                }
                Some(Cmd::Prompt(text)) => {
                    let _ = ev.send(Ev::Busy(true));
                    let _ = ev.send(Ev::Status("thinking… (esc to interrupt)".into()));
                    let input = SessionPromptInput {
                        session_id: session.clone(),
                        id: Some(Some(SessionMessageID(opencode_api::id::message()))),
                        text,
                        ..Default::default()
                    };
                    if let Err(e) = client.session_prompt(&input).await {
                        let _ = ev.send(Ev::Busy(false));
                        let _ = ev.send(Ev::Error(e.error_message()));
                    }
                }
            },
            item = events.next() => {
                let Some(item) = item else { return Err("event stream closed".into()) };
                let item: V2Event = item.map_err(|e| e.error_message())?;
                on_event(item, &session, &mut parts, &ev);
            }
        }
    }
    drop(connection);
    Ok(())
}

async fn new_session(client: &Client, ev: &Sender<Ev>) -> Result<SessionID, String> {
    let info = client.session_create(&SessionCreateInput::default()).await.map_err(|e| e.error_message())?;
    let title = info.title.clone().unwrap_or_else(|| "new session".into());
    let _ = ev.send(Ev::Session { title });
    Ok(info.id)
}

fn on_event(e: V2Event, session: &SessionID, parts: &mut HashMap<String, String>, ev: &Sender<Ev>) {
    let send = |x| drop(ev.send(x));
    match e {
        V2Event::SessionTextDelta(d) if d.data.session_id == *session => {
            let id = format!("{}:{}", d.data.assistant_message_id.as_str(), d.data.ordinal);
            let text = parts.entry(id.clone()).or_default();
            text.push_str(&d.data.delta);
            send(Ev::Part { id, role: Role::Assistant, text: text.clone() });
        }
        V2Event::SessionTextEnded(d) if d.data.session_id == *session => {
            let id = format!("{}:{}", d.data.assistant_message_id.as_str(), d.data.ordinal);
            parts.insert(id.clone(), d.data.text.clone());
            send(Ev::Part { id, role: Role::Assistant, text: d.data.text });
        }
        V2Event::SessionStatus(s) if s.data.session_id == *session => match s.data.status {
            SessionStatus::Busy(_) => send(Ev::Busy(true)),
            SessionStatus::Idle(_) => send(Ev::Busy(false)),
            SessionStatus::Retry(r) => send(Ev::Status(format!("retrying (attempt {}): {}", r.attempt, r.message))),
            _ => {}
        },
        V2Event::SessionIdle(s) if s.data.session_id == *session => send(Ev::Busy(false)),
        V2Event::SessionExecutionFailed(s) if s.data.session_id == *session => {
            send(Ev::Busy(false));
            send(Ev::Error("the request failed".into()));
        }
        V2Event::SessionExecutionInterrupted(s) if s.data.session_id == *session => {
            send(Ev::Busy(false));
            send(Ev::Status("interrupted".into()));
        }
        _ => {}
    }
}
