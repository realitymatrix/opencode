//! The OpenCode screen in native views, drawn like OpenCode's own TUI: its
//! default dark theme, monospace text, the logo on the home screen, the
//! message column with `┃` agent-coloured borders, inline tool rows, the
//! `Agent · model · time` footers, the prompt with its agent line, and the
//! sidebar on the right (title, context, agents, subagent sessions, system
//! prompt).
//!
//! The agents, their system prompts and the orchestration (the task tool
//! spawning subagent sessions) are the server's: this client shows them and
//! steers them, it never replaces them.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use nsh_base::{button, input};
use nsh_core::prelude::*;

use crate::backend::{title_case, Agent, Cmd, Ev, Reply};
use crate::transcript::{Item, Kind, Session, State, Workspace};

/// How often the UI drains the backend's events.
const POLL: Duration = Duration::from_millis(30);
/// One terminal cell, so the TUI's cell sizes carry over.
const CELL: f32 = 8.4;
/// `SESSION_SIDEBAR_WIDTH`: 42 cells.
const SIDEBAR: f32 = 42.0 * CELL;
/// One family: nsh takes a single name, not a CSS fallback list.
#[cfg(target_os = "windows")]
const MONO: &str = "Cascadia Mono";
#[cfg(target_os = "macos")]
const MONO: &str = "Menlo";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const MONO: &str = "DejaVu Sans Mono";

/// The `opencode` theme, dark (packages/tui/src/theme/assets/opencode.json).
mod c {
    pub const BACKGROUND: u32 = 0x0a0a0a;
    pub const PANEL: u32 = 0x141414;
    pub const ELEMENT: u32 = 0x1e1e1e;
    pub const BORDER_SUBTLE: u32 = 0x3c3c3c;
    pub const BORDER: u32 = 0x484848;
    pub const TEXT: u32 = 0xeeeeee;
    pub const MUTED: u32 = 0x808080;
    pub const PRIMARY: u32 = 0xfab283;
    pub const SECONDARY: u32 = 0x5c9cf5;
    pub const ACCENT: u32 = 0x9d7cd8;
    pub const ERROR: u32 = 0xe06c75;
    pub const WARNING: u32 = 0xf5a742;
    pub const SUCCESS: u32 = 0x7fd88f;
    pub const INFO: u32 = 0x56b6c2;
    /// Agent colours by position among the visible agents.
    pub const AGENTS: [u32; 6] = [SECONDARY, ACCENT, SUCCESS, WARNING, PRIMARY, INFO];
}

const LOGO_OPEN: [&str; 4] = ["                ", "█▀▀█ █▀▀█ █▀▀█ █▀▀▄", "█  █ █  █ █▀▀▀ █  █", "▀▀▀▀ █▀▀▀ ▀▀▀▀ ▀  ▀"];
const LOGO_CODE: [&str; 4] = ["             ▄", "█▀▀▀ █▀▀█ █▀▀█ █▀▀█", "█    █  █ █  █ █▀▀▀", "▀▀▀▀ ▀▀▀▀ ▀▀▀▀ ▀▀▀▀"];
const PLACEHOLDERS: [&str; 3] = ["Fix a TODO in the codebase", "What is the tech stack of this project?", "Fix broken tests"];

#[derive(Clone, Default, PartialEq)]
struct Model {
    ws: Workspace,
    /// The session whose transcript is shown (the root when empty).
    selected: String,
    agents: Vec<Agent>,
    agent: String,
    model: String,
    /// Subagents the next prompt delegates to.
    delegate: BTreeSet<String>,
    /// This app's extra instructions in force on the server.
    system: String,
    status: String,
    connected: bool,
    /// Show the selected agent's full system prompt in the sidebar.
    show_prompt: bool,
}

impl Model {
    fn root_id(&self) -> String {
        self.ws.root().map(|r| r.id.clone()).unwrap_or_default()
    }

    fn shown(&self) -> String {
        if self.selected.is_empty() { self.root_id() } else { self.selected.clone() }
    }

    fn items(&self) -> Vec<Item> {
        self.ws.transcripts.get(&self.shown()).map(|t| t.items().to_vec()).unwrap_or_default()
    }

    fn agent_color(&self, id: &str) -> u32 {
        let visible: Vec<&Agent> = self.agents.iter().collect();
        let Some(i) = visible.iter().position(|a| a.id == id || a.name == id) else { return c::AGENTS[0] };
        visible[i].color.as_deref().and_then(hex).unwrap_or(c::AGENTS[i % c::AGENTS.len()])
    }

    fn agent_name(&self) -> String {
        self.agents.iter().find(|a| a.id == self.agent).map(|a| title_case(&a.name)).unwrap_or_else(|| if self.agent.is_empty() { "auto".into() } else { title_case(&self.agent) })
    }

    fn busy(&self) -> bool {
        self.ws.sessions.iter().any(|s| s.busy)
    }
}

fn hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim_start_matches('#'), 16).ok().filter(|_| s.trim_start_matches('#').len() == 6)
}

type Out = Rc<dyn Fn(Cmd)>;

pub fn screen(tx: Sender<Cmd>, rx: Rc<Receiver<Ev>>) -> impl IntoElement {
    let m = signal(Model { status: "Connecting to the OpenCode server…".into(), ..Default::default() });
    let out: Out = Rc::new(move |c| drop(tx.send(c)));
    let list = element_ref();

    let poll = set_interval(POLL, move || {
        let mut changed = false;
        while let Ok(ev) = rx.try_recv() {
            changed = true;
            m.update(|m| apply(m, ev));
        }
        if changed {
            list.scroll_to_end(true);
        }
    });
    // The poll lives as long as the window.
    std::mem::forget(poll);

    let home = move || m.with(|m| m.items().is_empty() && m.selected.is_empty());
    view()
        .flex_1()
        .flex_row()
        .bg(rgb(c::BACKGROUND))
        .font_family(MONO)
        .child(
            view()
                .flex_1()
                .px(px(2.0 * CELL))
                .pb(px(CELL))
                // Home: the logo and the prompt centred together, as the TUI draws it.
                .justify_center()
                .child(when(home, move || home_logo()))
                .child(when(move || !home(), {
                    let out = out.clone();
                    move || messages(m, out.clone(), list)
                }))
                .child(prompt(m, out.clone(), home)),
        )
        .child(when(move || !home(), {
            let out = out.clone();
            move || sidebar(m, out.clone())
        }))
}

fn apply(m: &mut Model, ev: Ev) {
    match ev {
        Ev::Status(s) => {
            m.connected = true;
            m.status = s;
        }
        Ev::Agents(a) => {
            if m.agent.is_empty() {
                // The server's default: its first primary agent (build).
                m.agent = a.iter().find(|a| a.primary).map(|a| a.id.clone()).unwrap_or_default();
            }
            m.agents = a;
        }
        Ev::Root { id, title, agent } => {
            m.ws.reset(&id, &title);
            m.selected.clear();
            if let Some(a) = agent {
                m.agent = a;
            }
        }
        Ev::Child { id, parent, title } => m.ws.add_child(&id, &parent, &title),
        Ev::Title { session, title } => {
            if let Some(s) = m.ws.session(&session) {
                s.title = title;
            }
        }
        Ev::Agent(a) => m.agent = a,
        Ev::Model(model) => m.model = model,
        Ev::Busy { session, busy } => {
            if let Some(s) = m.ws.session(&session) {
                s.busy = busy;
            }
        }
        Ev::Item { session, item } => m.ws.transcript(&session).upsert(item),
        Ev::ItemState { session, id, state } => m.ws.transcript(&session).set_state(&id, state),
        Ev::Usage { session, cost, tokens } => {
            if let Some(s) = m.ws.session(&session) {
                s.cost = cost;
                s.tokens = tokens;
            }
        }
        Ev::System(s) => m.system = s,
        Ev::Error(e) => {
            let at = m.shown();
            m.ws.transcript(&at).error(&e);
        }
    }
}

// ── Home ──────────────────────────────────────────────────────────────────

fn home_logo() -> impl IntoElement {
    let half = |rows: [&'static str; 4], color: u32, bold: bool| {
        let mut v = view();
        for r in rows {
            v = v.child(text(r).font_weight(if bold { FontWeight::BOLD } else { FontWeight::NORMAL }).line_height(nsh_core::LineHeight::Multiple(1.0)).text_color(rgb(color)));
        }
        v
    };
    view()
        .items_center()
        .pb(px(CELL * 2.0))
        .child(view().flex_row().gap(px(CELL)).child(half(LOGO_OPEN, c::MUTED, false)).child(half(LOGO_CODE, c::TEXT, true)))
}

// ── Messages ──────────────────────────────────────────────────────────────

fn messages(m: Signal<Model>, out: Out, list: ElementRef) -> impl IntoElement {
    scroll().flex_1().element_ref(&list).child(
        view()
            .pt(px(CELL))
            .gap(px(CELL * 1.6))
            .child(when(
                move || m.with(|m| m.shown() != m.root_id()),
                move || {
                    button()
                        .on_press(move || m.update(|m| m.selected.clear()))
                        .pl(px(3.0 * CELL))
                        .child(text("← Back to the main session").text_color(rgb(c::MUTED)))
                },
            ))
            .child(each(move || m.with(|m| m.items()), |i: &Item| i.id.clone(), move |i, _| item_view(m, i, out.clone()))),
    )
}

fn item_view(m: Signal<Model>, i: ReadSignal<Item>, out: Out) -> AnyElement {
    match i.with_untracked(|i| i.kind) {
        Kind::User => user_message(m, i).into_element(),
        Kind::Assistant => text(move || i.with(|i| i.text.clone())).selectable(true).pl(px(3.0 * CELL)).text_color(rgb(c::TEXT)).into_element(),
        Kind::Reasoning => reasoning(i).into_element(),
        Kind::Tool => tool_row(m, i).into_element(),
        Kind::Permission => permission(m, i, out).into_element(),
        Kind::Footer => text(move || i.with(|i| i.text.clone())).pl(px(3.0 * CELL)).text_color(rgb(c::MUTED)).into_element(),
        Kind::Error => text(move || i.with(|i| format!("Error: {}", i.text))).selectable(true).pl(px(3.0 * CELL)).text_color(rgb(c::ERROR)).into_element(),
    }
}

/// `┃` in the agent's colour, on the panel background.
fn user_message(m: Signal<Model>, i: ReadSignal<Item>) -> impl IntoElement {
    view()
        .border_l(px(3.0))
        .border_l_color(move || rgb(m.with(|m| m.agent_color(&m.agent))))
        .bg(rgb(c::PANEL))
        .py(px(CELL))
        .px(px(2.0 * CELL))
        .child(text(move || i.with(|i| i.text.clone())).selectable(true).text_color(rgb(c::TEXT)))
}

fn reasoning(i: ReadSignal<Item>) -> impl IntoElement {
    view().pl(px(3.0 * CELL)).child(
        view()
            .border_l(px(3.0))
            .border_l_color(rgb(c::ELEMENT))
            .pl(px(CELL))
            .gap(px(CELL))
            .child(text("Thinking").text_color(rgb(c::WARNING)))
            .child(text(move || i.with(|i| i.text.clone())).selectable(true).text_color(rgb(c::MUTED))),
    )
}

/// The TUI's inline tool row: a 2-cell glyph column, then the label.
fn tool_row(m: Signal<Model>, i: ReadSignal<Item>) -> impl IntoElement {
    let task = move || i.with(|i| i.title == "task");
    let color = move || {
        i.with(|i| match i.state {
            State::Failed => c::ERROR,
            State::Waiting => c::WARNING,
            _ if i.title == "task" => c::INFO,
            _ => c::MUTED,
        })
    };
    view()
        .pl(px(3.0 * CELL))
        .gap(px(2.0))
        .child(
            button()
                .on_press(move || {
                    // A task row opens the subagent session it spawned, newest first.
                    if task() {
                        m.update(|m| {
                            if let Some(s) = m.ws.sessions.iter().rev().find(|s| s.parent.is_some()) {
                                m.selected = s.id.clone();
                            }
                        });
                    }
                })
                .flex_row()
                .child(text(move || i.with(|i| glyph(i).to_owned())).w(px(2.0 * CELL)).text_color(move || rgb(color())))
                .child(text(move || i.with(label)).flex_1().text_color(move || rgb(color()))),
        )
        .child(when(
            move || i.with(|i| i.state == State::Failed && !i.detail.is_empty()),
            move || text(move || i.with(|i| i.detail.clone())).selectable(true).pl(px(2.0 * CELL)).text_color(rgb(c::ERROR)),
        ))
}

fn glyph(i: &Item) -> &'static str {
    match (i.state, i.title.as_str()) {
        (State::Running, _) => "│",
        (State::Failed, _) => "✗",
        (_, "read" | "question" | "skill") => "→",
        (_, "write" | "edit" | "patch" | "apply_patch" | "multiedit") => "←",
        (_, "glob" | "grep" | "list") => "✱",
        (_, "webfetch") => "%",
        (_, "websearch" | "codesearch") => "◈",
        (_, "todowrite" | "todoread") => "⚙",
        (_, "bash" | "shell" | "execute") => "$",
        (_, "task") => "↳",
        _ => "✓",
    }
}

fn label(i: &Item) -> String {
    let name = match i.title.as_str() {
        "read" => "Read",
        "write" => "Write",
        "edit" | "multiedit" => "Edit",
        "patch" | "apply_patch" => "Patch",
        "glob" => "Glob",
        "grep" => "Grep",
        "list" => "List",
        "webfetch" => "WebFetch",
        "websearch" => "WebSearch",
        "codesearch" => "CodeSearch",
        "todowrite" => "Todos",
        "todoread" => "Todos",
        "bash" | "shell" | "execute" => "",
        "task" => "Task",
        other => other,
    };
    match (name.is_empty(), i.text.is_empty(), i.state) {
        (_, true, State::Running) => format!("{} {}…", if name.is_empty() { "Running" } else { name }, ""),
        (true, _, _) => i.text.clone(),
        (false, true, _) => name.to_owned(),
        (false, false, _) if i.title == "task" => format!("{name} · {}", i.text),
        _ => format!("{name} {}", i.text),
    }
}

/// `△ Permission required`, with the TUI's choices.
fn permission(m: Signal<Model>, i: ReadSignal<Item>, out: Out) -> impl IntoElement {
    let waiting = move || i.with(|i| i.state == State::Waiting);
    let reply: Rc<dyn Fn(Reply)> = Rc::new(move |reply| {
        let session = m.with_untracked(|m| m.shown());
        let id = i.with_untracked(|i| i.id.clone());
        out(Cmd::Permission { session, id, reply });
    });
    let choice = move |label: &'static str, r: Reply| {
        let reply = reply.clone();
        button()
            .on_press(move || reply(r))
            .px(px(CELL))
            .bg(rgb(if r == Reply::Once { c::PRIMARY } else { c::ELEMENT }))
            .active(|s| s.opacity(0.7))
            .child(text(label).text_color(rgb(if r == Reply::Once { c::BACKGROUND } else { c::TEXT })))
    };
    view()
        .bg(rgb(c::PANEL))
        .border_l(px(3.0))
        .border_l_color(move || rgb(if waiting() { c::PRIMARY } else { c::BORDER }))
        .gap(px(CELL))
        .child(
            view()
                .px(px(2.0 * CELL))
                .pt(px(CELL))
                .gap(px(4.0))
                .child(
                    view()
                        .flex_row()
                        .gap(px(CELL))
                        .child(text("△").text_color(rgb(c::WARNING)))
                        .child(text(move || match i.with(|i| i.state) {
                            State::Waiting => "Permission required".to_owned(),
                            State::Failed => "Permission rejected".to_owned(),
                            _ => "Permission granted".to_owned(),
                        }).text_color(rgb(c::TEXT))),
                )
                .child(text(move || i.with(|i| title_case(&i.title))).text_color(rgb(c::TEXT)))
                .child(text(move || i.with(|i| i.text.clone())).selectable(true).text_color(rgb(c::MUTED))),
        )
        .child(when(waiting, move || {
            view()
                .flex_row()
                .gap(px(CELL))
                .px(px(2.0 * CELL))
                .py(px(CELL))
                .bg(rgb(c::ELEMENT))
                .child(choice("Allow once", Reply::Once))
                .child(choice("Allow always", Reply::Always))
                .child(choice("Reject", Reply::Reject))
        }))
}

// ── Prompt ────────────────────────────────────────────────────────────────

fn prompt(m: Signal<Model>, out: Out, home: impl Fn() -> bool + Copy + 'static) -> impl IntoElement {
    let draft = signal(String::new());
    let send = {
        let out = out.clone();
        Rc::new(move || {
            let text = draft.get_untracked().trim().to_owned();
            if text.is_empty() {
                return;
            }
            draft.set(String::new());
            if text == "/new" {
                return out(Cmd::NewSession);
            }
            let (root, delegate) = m.with_untracked(|m| (m.root_id(), m.delegate.iter().cloned().collect::<Vec<_>>()));
            m.update(|m| {
                m.selected.clear();
                m.ws.transcript(&root).user(&text);
            });
            out(Cmd::Prompt { text, delegate });
        })
    };
    let cycle = {
        let out = out.clone();
        move || {
            let next = m.with_untracked(|m| {
                let primary: Vec<&Agent> = m.agents.iter().filter(|a| a.primary).collect();
                let at = primary.iter().position(|a| a.id == m.agent).map_or(0, |i| i + 1);
                primary.get(at % primary.len().max(1)).map(|a| a.id.clone())
            });
            if let Some(next) = next {
                m.update(|m| m.agent = next.clone());
                out(Cmd::SwitchAgent(next));
            }
        }
    };
    let stop = out;
    let placeholder = PLACEHOLDERS[(nsh_core::time::unix_ms() as usize / 1000) % PLACEHOLDERS.len()];
    let agent_color = move || rgb(m.with(|m| m.agent_color(&m.agent)));

    view()
        // maxWidth 75 cells on the home screen, the column's width in a session.
        .w(move || if home() { px(75.0 * CELL).into() } else { relative(1.0) })
        .self_center()
        .child(
            view()
                .border_l(px(3.0))
                .border_l_color(agent_color)
                .bg(rgb(c::ELEMENT))
                .px(px(2.0 * CELL))
                .pt(px(CELL))
                .pb(px(CELL))
                .gap(px(CELL))
                .child(
                    input()
                        .value(move || draft.get())
                        .on_change(move |v: &str| draft.set(v.to_owned()))
                        .on_submit({
                            let send = send.clone();
                            move |_: &str| send()
                        })
                        .on_key_down(move |e: &KeyEvent| match &*e.key {
                            "Tab" => cycle(),
                            "Escape" => {
                                for id in m.with_untracked(|m| m.ws.sessions.iter().filter(|s| s.busy).map(|s| s.id.clone()).collect::<Vec<_>>()) {
                                    stop(Cmd::Abort(id));
                                }
                            }
                            _ => {}
                        })
                        .placeholder(move || if home() { format!("Ask anything… \"{placeholder}\"") } else { "Ask anything…".to_owned() })
                        .font_family(MONO)
                        .text_color(rgb(c::TEXT)),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(CELL))
                        .child(text(move || m.with(|m| m.agent_name())).text_color(agent_color))
                        .child(when(move || m.with(|m| !m.model.is_empty()), move || text("·").text_color(rgb(c::MUTED))))
                        .child(text(move || m.with(|m| m.model.clone())).text_color(rgb(c::TEXT))),
                ),
        )
        .child(
            view()
                .flex_row()
                .justify_between()
                .pt(px(4.0))
                .child(delegates(m))
                .child(
                    view()
                        .flex_row()
                        .gap(px(2.0 * CELL))
                        .child(hint(move || if m.with(|m| m.busy()) { "esc" } else { "" }, move || if m.with(|m| m.busy()) { "interrupt" } else { "" }))
                        .child(hint(|| "tab", || "agents"))
                        .child(hint(|| "/new", || "session")),
                ),
        )
}

/// `@subagent` toggles: the next prompt asks the primary agent to delegate
/// to them (sent as agent mentions, as `@name` in the TUI's prompt).
fn delegates(m: Signal<Model>) -> impl IntoElement {
    view().flex_row().flex_wrap().gap(px(CELL)).child(each(
        move || m.with(|m| m.agents.iter().filter(|a| a.subagent && !a.primary).cloned().collect::<Vec<_>>()),
        |a: &Agent| a.id.clone(),
        move |a, _| {
            let name = move || a.with(|a| a.name.clone());
            let on = move || m.with(|m| m.delegate.contains(&name()));
            button()
                .on_press(move || {
                    let n = name();
                    m.update(|m| {
                        if !m.delegate.remove(&n) {
                            m.delegate.insert(n);
                        }
                    });
                })
                .child(text(move || format!("@{}", name())).text_color(move || rgb(if on() { m.with(|m| m.agent_color(&name())) } else { c::MUTED })))
        },
    ))
}

fn hint(key: impl Fn() -> &'static str + 'static, word: impl Fn() -> &'static str + 'static) -> impl IntoElement {
    view().flex_row().gap(px(CELL)).child(text(key).text_color(rgb(c::TEXT))).child(text(word).text_color(rgb(c::MUTED)))
}

// ── Sidebar ───────────────────────────────────────────────────────────────

fn sidebar(m: Signal<Model>, out: Out) -> impl IntoElement {
    let draft = signal(None::<String>);
    let apply = out.clone();
    let clear = out.clone();
    let pick = out.clone();
    let new = out;
    scroll().w(px(SIDEBAR)).flex_shrink_0().bg(rgb(c::PANEL)).child(
        view()
            .py(px(CELL))
            .px(px(2.0 * CELL))
            .gap(px(CELL * 1.6))
            .child(
                view()
                    .gap(px(4.0))
                    .child(text(move || m.with(|m| m.ws.root().map(|r| r.title.clone()).unwrap_or_default())).font_weight(FontWeight::BOLD).text_color(rgb(c::TEXT)))
                    .child(button().on_press(move || new(Cmd::NewSession)).child(text("+ New session").text_color(rgb(c::MUTED)))),
            )
            .child(
                section("Context")
                    .child(muted(move || m.with(|m| format!("{} tokens", group(m.ws.sessions.iter().map(|s| s.tokens).sum::<f64>() as u64)))))
                    .child(muted(move || m.with(|m| format!("${:.2} spent", m.ws.total_cost())))),
            )
            .child(
                section("Agents").child(each(
                    move || m.with(|m| m.agents.iter().filter(|a| a.primary).cloned().collect::<Vec<_>>()),
                    |a: &Agent| a.id.clone(),
                    move |a, _| {
                        let out = pick.clone();
                        let id = move || a.with(|a| a.id.clone());
                        let on = move || m.with(|m| m.agent == id());
                        button()
                            .on_press(move || {
                                let id = id();
                                m.update(|m| m.agent = id.clone());
                                out(Cmd::SwitchAgent(id));
                            })
                            .flex_row()
                            .gap(px(CELL))
                            .child(text(move || if on() { "●" } else { "○" }).text_color(move || rgb(m.with(|m| m.agent_color(&id())))))
                            .child(text(move || title_case(&a.with(|a| a.name.clone()))).text_color(move || rgb(if on() { c::TEXT } else { c::MUTED })))
                    },
                )),
            )
            .child(
                section("Subagents")
                    .child(when(move || m.with(|m| m.ws.sessions.len() <= 1), || muted(|| "None yet: the agent starts them with its task tool".to_owned())))
                    .child(each(
                        move || m.with(|m| m.ws.sessions.iter().filter(|s| s.parent.is_some()).cloned().collect::<Vec<_>>()),
                        |s: &Session| s.id.clone(),
                        move |s, _| {
                            let id = move || s.with(|s| s.id.clone());
                            let on = move || m.with(|m| m.shown() == id());
                            button()
                                .on_press(move || {
                                    let id = id();
                                    m.update(|m| m.selected = id);
                                })
                                .flex_row()
                                .gap(px(CELL))
                                .pl(move || px(CELL * 2.0 * (m.with(|m| m.ws.depth(&id())).saturating_sub(1)) as f32))
                                .child(text(move || if s.with(|s| s.busy) { "│" } else { "✓" }).text_color(move || rgb(if s.with(|s| s.busy) { c::INFO } else { c::SUCCESS })))
                                .child(text(move || s.with(|s| s.title.clone())).flex_1().text_color(move || rgb(if on() { c::TEXT } else { c::MUTED })))
                        },
                    )),
            )
            .child(
                section("System prompt")
                    .child(muted(move || m.with(|m| format!("{} runs OpenCode's own prompt for this agent.", m.agent_name()))))
                    .child(
                        button()
                            .on_press(move || m.update(|m| m.show_prompt = !m.show_prompt))
                            .child(text(move || if m.with(|m| m.show_prompt) { "- Hide prompt" } else { "+ Show prompt" }).text_color(rgb(c::SECONDARY))),
                    )
                    .child(when(
                        move || m.with(|m| m.show_prompt),
                        move || {
                            text(move || {
                                m.with(|m| {
                                    m.agents
                                        .iter()
                                        .find(|a| a.id == m.agent)
                                        .map(|a| if a.system.is_empty() { "(the default build prompt for the model's provider)".to_owned() } else { a.system.clone() })
                                        .unwrap_or_default()
                                })
                            })
                            .selectable(true)
                            .p(px(CELL))
                            .bg(rgb(c::ELEMENT))
                            .text_color(rgb(c::MUTED))
                        },
                    ))
                    .child(muted(|| "Extra instructions (added, never replacing):".to_owned()))
                    .child(
                        input()
                            .multiline(true)
                            .value(move || draft.get().unwrap_or_else(|| m.with(|m| m.system.clone())))
                            .on_change(move |v: &str| draft.set(Some(v.to_owned())))
                            .placeholder("e.g. Plan first, then delegate research to @explore.")
                            .h(px(120.0))
                            .p(px(CELL))
                            .bg(rgb(c::ELEMENT))
                            .font_family(MONO)
                            .text_color(rgb(c::TEXT)),
                    )
                    .child(
                        view()
                            .flex_row()
                            .gap(px(2.0 * CELL))
                            .child(button().on_press(move || apply(Cmd::SetSystem(draft.get_untracked().unwrap_or_else(|| m.with_untracked(|m| m.system.clone()))))).child(text("apply").text_color(rgb(c::PRIMARY))))
                            .child(
                                button()
                                    .on_press(move || {
                                        draft.set(Some(String::new()));
                                        clear(Cmd::SetSystem(String::new()));
                                    })
                                    .child(text("clear").text_color(rgb(c::MUTED))),
                            )
                            .child(muted(move || m.with(|m| if m.system.trim().is_empty() { "none active".to_owned() } else { "active".to_owned() }))),
                    ),
            )
            .child(muted(move || m.with(|m| m.status.clone()))),
    )
}

fn section(title: &'static str) -> View {
    view().gap(px(4.0)).child(text(title).font_weight(FontWeight::BOLD).text_color(rgb(c::TEXT)))
}

fn muted(f: impl Fn() -> String + 'static) -> impl IntoElement {
    text(f).text_color(rgb(c::MUTED))
}

fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_rows_read_like_the_tui() {
        let mut i = Item::new("t", Kind::Tool, "read", "src/main.rs");
        i.state = State::Done;
        assert_eq!(glyph(&i), "→");
        assert_eq!(label(&i), "Read src/main.rs");
        let mut g = Item::new("g", Kind::Tool, "grep", "TODO");
        g.state = State::Done;
        assert_eq!((glyph(&g), label(&g).as_str()), ("✱", "Grep TODO"));
        assert_eq!(group(1234567), "1,234,567");
    }
}
