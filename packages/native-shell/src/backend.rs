//! The OpenCode server side: a tokio runtime on its own thread that finds or
//! starts the server, keeps a root session and every subagent session it
//! spawns, streams their events, and carries out the UI's commands (prompts,
//! agent switches, the session's system prompt, permission replies). The UI
//! talks to it through two channels.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

use futures_util::StreamExt;
use opencode_api::client::Client;
use opencode_api::generated::*;
use opencode_api::transport::{Reqwest, Transport};
use opencode_service::connect::{self, Env, Options};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

use crate::transcript::{Item, Kind, State};

/// The instruction entry this app owns in a session's system prompt.
pub const SYSTEM_KEY: &str = "native-shell";

/// From the UI.
#[derive(Debug)]
pub enum Cmd {
    /// Send to the root session; `delegate` names subagents the primary agent
    /// should hand work to (orchestration).
    Prompt { text: String, delegate: Vec<String> },
    NewSession,
    /// Interrupt a session (root or subagent).
    Abort(String),
    /// The root session's primary agent.
    SwitchAgent(String),
    /// The custom system prompt (empty: remove it). Applies to the current
    /// session now and to every new one.
    SetSystem(String),
    /// Answer a permission request.
    Permission { session: String, id: String, reply: Reply },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Once,
    Always,
    Reject,
}

/// An agent the server offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Can be the session's primary agent.
    pub primary: bool,
    /// Can be delegated to.
    pub subagent: bool,
    /// `#rrggbb` the agent sets, if any.
    pub color: Option<String>,
    /// The agent's own system prompt, as the server runs it.
    pub system: String,
}

/// To the UI.
#[derive(Debug)]
pub enum Ev {
    Status(String),
    Agents(Vec<Agent>),
    /// A new root session became current; everything before it is gone.
    Root { id: String, title: String, agent: Option<String> },
    /// A subagent session spawned under a known session.
    Child { id: String, parent: String, title: String },
    Title { session: String, title: String },
    Agent(String),
    /// The model the root session uses (`provider/model`).
    Model(String),
    Busy { session: String, busy: bool },
    /// Insert or replace an item of a session's transcript.
    Item { session: String, item: Item },
    /// Mark an item done / failed / answered.
    ItemState { session: String, id: String, state: State },
    Usage { session: String, cost: f64, tokens: f64 },
    System(String),
    Error(String),
}

/// Starts the backend thread. It ends when the UI drops its sender.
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

/// What the event loop knows.
struct Live {
    root: SessionID,
    /// The root and every subagent session under it.
    sessions: HashSet<String>,
    /// Streaming text so far, per item id.
    text: HashMap<String, String>,
    /// Tool name per call id (from the input start).
    tools: HashMap<String, String>,
    /// Agent, model and start of each running step, per assistant message.
    steps: HashMap<String, (String, String, std::time::Instant)>,
    system: String,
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
    let _ = ev.send(Ev::Status(format!("Connected · server {}", connection.version)));

    match client.agent_list(&AgentListInput::default()).await {
        Ok(out) => {
            let agents = out
                .data
                .into_iter()
                .filter(|a| !a.hidden)
                .map(|a| Agent {
                    id: a.id.as_str().to_owned(),
                    primary: matches!(a.mode, AgentInfoMode::Primary | AgentInfoMode::All),
                    subagent: matches!(a.mode, AgentInfoMode::Subagent | AgentInfoMode::All),
                    name: a.name,
                    description: a.description.unwrap_or_default(),
                    color: a.color.as_ref().map(|c| c.as_str().to_owned()),
                    system: a.system.unwrap_or_default(),
                })
                .collect();
            let _ = ev.send(Ev::Agents(agents));
        }
        Err(e) => {
            let _ = ev.send(Ev::Error(format!("listing agents: {}", e.error_message())));
        }
    }

    // Subscribe first, so nothing the new session does is missed.
    let sub = client.event_subscribe(&EventSubscribeInput::default()).await.map_err(|e| e.error_message())?;
    let mut events = Box::pin(sub.events(|| {}));

    let mut live = Live { root: SessionID::default(), sessions: HashSet::new(), text: HashMap::new(), tools: HashMap::new(), steps: HashMap::new(), system: String::new() };
    new_root(&client, &mut live, &ev).await?;
    let _ = ev.send(Ev::Status("Ready".into()));

    loop {
        tokio::select! {
            cmd = cmds.recv() => match cmd {
                None => break,
                Some(cmd) => {
                    if let Err(e) = command(cmd, &client, &mut live, &ev).await {
                        let _ = ev.send(Ev::Error(e));
                    }
                }
            },
            item = events.next() => {
                let Some(item) = item else { return Err("The server's event stream closed".into()) };
                let item: V2Event = item.map_err(|e| e.error_message())?;
                on_event(item, &mut live, &ev);
            }
        }
    }
    drop(connection);
    Ok(())
}

async fn command(cmd: Cmd, client: &Client, live: &mut Live, ev: &Sender<Ev>) -> Result<(), String> {
    let err = |e: opencode_api::error::Error| e.error_message();
    match cmd {
        Cmd::NewSession => new_root(client, live, ev).await?,
        Cmd::Abort(session) => {
            client.session_interrupt(&SessionInterruptInput { session_id: SessionID(session), resume: None }).await.map_err(err)?;
        }
        Cmd::SwitchAgent(agent) => {
            client.session_switch_agent(&SessionSwitchAgentInput { session_id: live.root.clone(), agent: AgentID(agent.clone()) }).await.map_err(err)?;
            let _ = ev.send(Ev::Agent(agent));
        }
        Cmd::SetSystem(text) => {
            live.system = text;
            apply_system(client, &live.root, &live.system).await?;
            let _ = ev.send(Ev::System(live.system.clone()));
            let _ = ev.send(Ev::Status(if live.system.trim().is_empty() { "System prompt cleared".into() } else { "System prompt applied".into() }));
        }
        Cmd::Permission { session, id, reply } => {
            let decision = match reply {
                Reply::Once => PermissionReply::Once,
                Reply::Always => PermissionReply::Always,
                Reply::Reject => PermissionReply::Reject,
            };
            client
                .permission_reply(&PermissionReplyInput { session_id: SessionID(session.clone()), request_id: PermissionID(id.clone()), decision, message: None })
                .await
                .map_err(err)?;
            let state = if reply == Reply::Reject { State::Failed } else { State::Done };
            let _ = ev.send(Ev::ItemState { session, id, state });
        }
        Cmd::Prompt { text, delegate } => {
            let _ = ev.send(Ev::Busy { session: live.root.as_str().to_owned(), busy: true });
            let agents = (!delegate.is_empty()).then(|| delegate.into_iter().map(|name| PromptAgentAttachment { name, mention: None }).collect());
            let input = SessionPromptInput {
                session_id: live.root.clone(),
                id: Some(Some(SessionMessageID(opencode_api::id::message()))),
                text,
                agents,
                ..Default::default()
            };
            if let Err(e) = client.session_prompt(&input).await {
                let _ = ev.send(Ev::Busy { session: live.root.as_str().to_owned(), busy: false });
                return Err(e.error_message());
            }
        }
    }
    Ok(())
}

async fn new_root(client: &Client, live: &mut Live, ev: &Sender<Ev>) -> Result<(), String> {
    let info = client.session_create(&SessionCreateInput::default()).await.map_err(|e| e.error_message())?;
    live.root = info.id.clone();
    live.sessions.clear();
    live.sessions.insert(info.id.as_str().to_owned());
    live.text.clear();
    live.tools.clear();
    if let Some(model) = info.model.as_ref() {
        let _ = ev.send(Ev::Model(model_name(model)));
    }
    let _ = ev.send(Ev::Root {
        id: info.id.as_str().to_owned(),
        title: info.title.clone().unwrap_or_else(|| "New session".into()),
        agent: info.agent.as_ref().map(|a| a.as_str().to_owned()),
    });
    if !live.system.trim().is_empty() {
        apply_system(client, &live.root, &live.system).await?;
    }
    Ok(())
}

/// Sets (or, when blank, removes) this app's entry in the session's
/// instructions: the server adds it to the system prompt.
async fn apply_system(client: &Client, session: &SessionID, text: &str) -> Result<(), String> {
    let key = InstructionEntryKey(SYSTEM_KEY.to_owned());
    let r = if text.trim().is_empty() {
        client.experimental_session_instructions_entry_remove(&ExperimentalSessionInstructionsEntryRemoveInput { session_id: session.clone(), key }).await.map(drop)
    } else {
        client
            .experimental_session_instructions_entry_put(&ExperimentalSessionInstructionsEntryPutInput { session_id: session.clone(), key, value: serde_json::Value::String(text.to_owned()) })
            .await
            .map(drop)
    };
    r.map_err(|e| format!("system prompt: {}", e.error_message()))
}

/// A one-line summary of a tool call's input.
fn summarize(input: &indexmap::IndexMap<String, serde_json::Value>) -> String {
    for key in ["description", "command", "filePath", "path", "pattern", "url", "query", "prompt"] {
        if let Some(serde_json::Value::String(s)) = input.get(key) {
            return s.lines().next().unwrap_or_default().chars().take(160).collect();
        }
    }
    let s = serde_json::to_string(input).unwrap_or_default();
    s.chars().take(160).collect()
}

fn tool_text(content: &[ToolContent]) -> String {
    let mut out = String::new();
    for c in content {
        if let ToolContent::Text(t) = c {
            out.push_str(&t.text);
        }
    }
    let lines: Vec<&str> = out.lines().take(12).collect();
    let mut s = lines.join("\n");
    if out.lines().count() > 12 {
        s.push_str("\n…");
    }
    s
}

fn on_event(e: V2Event, live: &mut Live, ev: &Sender<Ev>) {
    let send = |x| drop(ev.send(x));
    let known = |s: &SessionID, live: &Live| live.sessions.contains(s.as_str());
    let item = |session: &SessionID, item: Item| Ev::Item { session: session.as_str().to_owned(), item };
    match e {
        V2Event::SessionCreated(c) => {
            if let Some(parent) = c.data.parent_id.as_ref().filter(|p| known(p, live)) {
                live.sessions.insert(c.data.session_id.as_str().to_owned());
                send(Ev::Child {
                    id: c.data.session_id.as_str().to_owned(),
                    parent: parent.as_str().to_owned(),
                    title: c.data.title.clone().unwrap_or_else(|| "Subagent".into()),
                });
            }
        }
        V2Event::SessionRenamed(r) if known(&r.data.session_id, live) => {
            send(Ev::Title { session: r.data.session_id.as_str().to_owned(), title: r.data.title.clone() });
        }
        V2Event::SessionModelSelected(s) if s.data.session_id == live.root => send(Ev::Model(model_name(&s.data.model))),
        V2Event::SessionStepStarted(s) if known(&s.data.session_id, live) => {
            let model = model_name(&s.data.model);
            if s.data.session_id == live.root {
                send(Ev::Model(model.clone()));
            }
            live.steps.insert(s.data.assistant_message_id.as_str().to_owned(), (s.data.agent.as_str().to_owned(), model, std::time::Instant::now()));
        }
        V2Event::SessionStepEnded(s) if known(&s.data.session_id, live) => {
            let id = s.data.assistant_message_id.as_str().to_owned();
            if let Some((agent, model, at)) = live.steps.remove(&id) {
                let secs = at.elapsed().as_secs_f64();
                let mut text = format!("{} · {model} · {secs:.1}s", title_case(&agent));
                if s.data.tokens.output > 0.0 && secs > 0.0 {
                    text.push_str(&format!(" · {:.1} tok/s", s.data.tokens.output / secs));
                }
                let mut it = Item::new(format!("footer:{id}"), Kind::Footer, &agent, text);
                it.state = State::Done;
                send(item(&s.data.session_id, it));
            }
        }
        V2Event::SessionAgentSelected(a) if a.data.session_id == live.root => send(Ev::Agent(a.data.agent.as_str().to_owned())),
        V2Event::SessionTextDelta(d) if known(&d.data.session_id, live) => {
            let id = format!("text:{}:{}", d.data.assistant_message_id.as_str(), d.data.ordinal);
            let text = live.text.entry(id.clone()).or_default();
            text.push_str(&d.data.delta);
            send(item(&d.data.session_id, Item::new(id, Kind::Assistant, "", text.clone())));
        }
        V2Event::SessionTextEnded(d) if known(&d.data.session_id, live) => {
            let id = format!("text:{}:{}", d.data.assistant_message_id.as_str(), d.data.ordinal);
            live.text.insert(id.clone(), d.data.text.clone());
            send(item(&d.data.session_id, Item::new(id, Kind::Assistant, "", d.data.text)));
        }
        V2Event::SessionReasoningDelta(d) if known(&d.data.session_id, live) => {
            let id = format!("reason:{}:{}", d.data.assistant_message_id.as_str(), d.data.ordinal);
            let text = live.text.entry(id.clone()).or_default();
            text.push_str(&d.data.delta);
            send(item(&d.data.session_id, Item::new(id, Kind::Reasoning, "Thinking", text.clone())));
        }
        V2Event::SessionToolInputStarted(t) if known(&t.data.session_id, live) => {
            live.tools.insert(t.data.id.clone(), t.data.name.clone());
            let mut it = Item::new(format!("tool:{}", t.data.id), Kind::Tool, &t.data.name, "");
            it.state = State::Running;
            send(item(&t.data.session_id, it));
        }
        V2Event::SessionToolCalled(t) if known(&t.data.session_id, live) => {
            let name = live.tools.get(&t.data.id).cloned().unwrap_or_else(|| "tool".into());
            let mut it = Item::new(format!("tool:{}", t.data.id), Kind::Tool, &name, summarize(&t.data.input));
            it.state = State::Running;
            send(item(&t.data.session_id, it));
        }
        V2Event::SessionToolSuccess(t) if known(&t.data.session_id, live) => {
            let name = live.tools.get(&t.data.id).cloned().unwrap_or_else(|| "tool".into());
            let mut it = Item::new(format!("tool:{}", t.data.id), Kind::Tool, &name, "");
            it.detail = tool_text(&t.data.content);
            it.state = State::Done;
            send(item(&t.data.session_id, it));
        }
        V2Event::SessionToolFailed(t) if known(&t.data.session_id, live) => {
            let name = live.tools.get(&t.data.id).cloned().unwrap_or_else(|| "tool".into());
            let mut it = Item::new(format!("tool:{}", t.data.id), Kind::Tool, &name, "");
            it.detail = t.data.error.message.clone();
            it.state = State::Failed;
            send(item(&t.data.session_id, it));
        }
        V2Event::PermissionAsked(p) if known(&p.data.session_id, live) => {
            let body = p.data.message.clone().unwrap_or_else(|| p.data.resources.join(", "));
            let mut it = Item::new(p.data.id.as_str().to_owned(), Kind::Permission, &p.data.action, body);
            it.state = State::Waiting;
            send(item(&p.data.session_id, it));
        }
        V2Event::SessionUsageUpdated(u) if known(&u.data.session_id, live) => {
            let t = &u.data.tokens;
            send(Ev::Usage { session: u.data.session_id.as_str().to_owned(), cost: u.data.cost, tokens: t.input + t.output + t.reasoning });
        }
        V2Event::SessionStatus(s) if known(&s.data.session_id, live) => {
            let session = s.data.session_id.as_str().to_owned();
            match s.data.status {
                SessionStatus::Busy(_) => send(Ev::Busy { session, busy: true }),
                SessionStatus::Idle(_) => send(Ev::Busy { session, busy: false }),
                SessionStatus::Retry(r) => send(Ev::Status(format!("Retrying (attempt {}): {}", r.attempt, r.message))),
                _ => {}
            }
        }
        V2Event::SessionIdle(s) if known(&s.data.session_id, live) => send(Ev::Busy { session: s.data.session_id.as_str().to_owned(), busy: false }),
        V2Event::SessionExecutionFailed(s) if known(&s.data.session_id, live) => {
            send(Ev::Busy { session: s.data.session_id.as_str().to_owned(), busy: false });
            send(item(&s.data.session_id, error_item(&format!("exec:{}", s.data.session_id.as_str()), &s.data.error.message)));
        }
        V2Event::SessionStepFailed(s) if known(&s.data.session_id, live) => {
            live.steps.remove(s.data.assistant_message_id.as_str());
            send(item(&s.data.session_id, error_item(&format!("step:{}", s.data.assistant_message_id.as_str()), &s.data.error.message)));
        }
        V2Event::SessionRetryScheduled(r) if known(&r.data.session_id, live) => {
            send(Ev::Status(format!("Retrying (attempt {}): {}", r.data.attempt, r.data.error.message)));
        }
        V2Event::SessionExecutionInterrupted(s) if known(&s.data.session_id, live) => {
            send(Ev::Busy { session: s.data.session_id.as_str().to_owned(), busy: false });
            send(Ev::Status("Interrupted".into()));
        }
        _ => {}
    }
}

fn model_name(m: &ModelRef) -> String {
    format!("{}/{}", m.provider_id.as_str(), m.id)
}

pub fn title_case(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// An error shown in the transcript (`Error: …`), once per id.
fn error_item(id: &str, message: &str) -> Item {
    let mut it = Item::new(id, Kind::Error, "", message);
    it.state = State::Failed;
    it
}
