//! The OpenCode screen in native views, in three columns:
//!
//! * **Sessions**: the root session and the subagent sessions it spawned,
//!   as a tree with live busy state (orchestration at a glance). Selecting
//!   one shows its transcript.
//! * **Conversation**: the selected session's messages, reasoning, tool
//!   calls with their input and output, and permission requests to answer;
//!   below it the composer, with the subagents to delegate to.
//! * **Control**: the primary agent, the session's custom system prompt,
//!   orchestration activity and usage.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use nsh_base::{button, input, theme};
use nsh_core::prelude::*;

use crate::backend::{Agent, Cmd, Ev, Reply};
use crate::transcript::{Item, Kind, Session, State, Workspace};

/// How often the UI drains the backend's events.
const POLL: Duration = Duration::from_millis(30);
const SIDE: f32 = 240.0;
const CONTROL: f32 = 300.0;

#[derive(Clone, Default, PartialEq)]
struct Model {
    ws: Workspace,
    /// The session whose transcript is shown (the root when empty).
    selected: String,
    agents: Vec<Agent>,
    agent: String,
    /// Subagents the next prompt delegates to.
    delegate: BTreeSet<String>,
    /// The system prompt in force on the server.
    system: String,
    status: String,
    connected: bool,
}

impl Model {
    fn root_id(&self) -> String {
        self.ws.root().map(|r| r.id.clone()).unwrap_or_default()
    }

    fn shown(&self) -> String {
        if self.selected.is_empty() { self.root_id() } else { self.selected.clone() }
    }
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

    view()
        .flex_1()
        .flex_row()
        .bg(move || theme().background)
        .child(sessions(m, out.clone()))
        .child(conversation(m, out.clone(), list))
        .child(control(m, out))
}

fn apply(m: &mut Model, ev: Ev) {
    match ev {
        Ev::Status(s) => {
            m.connected = true;
            m.status = s;
        }
        Ev::Agents(a) => m.agents = a,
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
        Ev::Busy { session, busy } => {
            if let Some(s) = m.ws.session(&session) {
                s.busy = busy;
            }
            if session == m.root_id() {
                m.status = if busy { "Working… (Stop interrupts)".into() } else { "Ready".into() };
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
            m.status = "Error".into();
            let at = m.shown();
            m.ws.transcript(&at).error(&e);
        }
    }
}

// ── Sessions ──────────────────────────────────────────────────────────────

fn sessions(m: Signal<Model>, out: Out) -> impl IntoElement {
    view()
        .w(px(SIDE))
        .flex_shrink_0()
        .border_r_1()
        .border_r_color(move || theme().border)
        .bg(move || theme().muted)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .p_3()
                .child(text("OpenCode").font_weight(FontWeight::BOLD).text_color(move || theme().foreground))
                .child(small_button("New", move || out(Cmd::NewSession))),
        )
        .child(section_label("SESSIONS"))
        .child(
            scroll().flex_1().child(
                view().px_2().gap_1().child(each(
                    move || m.with(|m| m.ws.sessions.clone()),
                    |s: &Session| s.id.clone(),
                    move |s, _| session_row(m, s),
                )),
            ),
        )
        .child(
            view()
                .p_3()
                .gap_1()
                .border_t_1()
                .border_t_color(move || theme().border)
                .child(muted(move || {
                    m.with(|m| match m.ws.active_subagents() {
                        0 => "No subagents running".to_owned(),
                        n => format!("{n} subagent(s) running"),
                    })
                }))
                .child(muted(move || m.with(|m| format!("Cost ${:.4}", m.ws.total_cost())))),
        )
}

fn session_row(m: Signal<Model>, s: ReadSignal<Session>) -> impl IntoElement {
    let id = move || s.with(|s| s.id.clone());
    let selected = move || m.with(|m| m.shown()) == id();
    let depth = move || m.with(|m| m.ws.depth(&id()));
    let busy = move || s.with(|s| s.busy);
    button()
        .on_press(move || {
            let id = id();
            m.update(|m| m.selected = id);
        })
        .flex_row()
        .items_center()
        .gap_2()
        .py_2()
        .pr_2()
        .pl(move || px(8.0 + 14.0 * depth() as f32))
        .rounded(move || theme().radius)
        .bg(move || if selected() { theme().background } else { theme().muted })
        .active(|st| st.opacity(0.7))
        .child(text(move || if busy() { "●" } else { "○" }).text_color(move || if busy() { theme().primary } else { theme().muted_foreground }))
        .child(
            view()
                .flex_1()
                .child(
                    text(move || s.with(|s| s.title.clone()))
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || theme().foreground),
                )
                .child(text(move || if depth() == 0 { "Orchestrator" } else { "Subagent" }).text_xs().text_color(move || theme().muted_foreground)),
        )
}

// ── Conversation ──────────────────────────────────────────────────────────

fn conversation(m: Signal<Model>, out: Out, list: ElementRef) -> impl IntoElement {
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
    let submit = send.clone();
    let stop = out.clone();
    let rows = out;

    view()
        .flex_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .px_4()
                .py_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    view()
                        .child(
                            text(move || {
                                m.with(|m| {
                                    let at = m.shown();
                                    m.ws.sessions.iter().find(|s| s.id == at).map(|s| s.title.clone()).unwrap_or_else(|| "New session".into())
                                })
                            })
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || theme().foreground),
                        )
                        .child(muted(move || m.with(|m| m.status.clone()))),
                )
                .child(when(
                    move || m.with(|m| m.shown() != m.root_id()),
                    move || small_button("Back to orchestrator", move || m.update(|m| m.selected.clear())),
                )),
        )
        .child(
            scroll().flex_1().element_ref(&list).child(
                view().px_4().py_3().gap_3().child(each(
                    move || m.with(|m| m.ws.transcripts.get(&m.shown()).map(|t| t.items().to_vec()).unwrap_or_default()),
                    |i: &Item| i.id.clone(),
                    move |i, _| item_view(m, i, rows.clone()),
                )),
            ),
        )
        .child(delegate_bar(m))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .p_3()
                .border_t_1()
                .border_t_color(move || theme().border)
                .child(
                    input()
                        .value(move || draft.get())
                        .on_change(move |v: &str| draft.set(v.to_owned()))
                        .on_submit(move |_: &str| submit())
                        .placeholder("Ask the orchestrator…   (/new starts a session)")
                        .flex_1()
                        .px_3()
                        .py_2()
                        .border_1()
                        .border_color(move || theme().input)
                        .rounded(move || theme().radius)
                        .text_color(move || theme().foreground),
                )
                .child(when(
                    move || m.with(|m| m.ws.sessions.iter().any(|s| s.busy)),
                    move || {
                        let out = stop.clone();
                        small_button("Stop", move || {
                            for id in m.with_untracked(|m| m.ws.sessions.iter().filter(|s| s.busy).map(|s| s.id.clone()).collect::<Vec<_>>()) {
                                out(Cmd::Abort(id));
                            }
                        })
                    },
                ))
                .child(
                    button()
                        .disabled(move || draft.with(|d| d.trim().is_empty()) || !m.with(|m| m.connected))
                        .on_press(move || send())
                        .px_4()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().primary)
                        .active(|s| s.opacity(0.6))
                        .disabled_style(|s| s.opacity(0.4))
                        .child(text("Send").text_color(move || theme().primary_foreground)),
                ),
        )
}

/// The subagents the next prompt may delegate to, as toggles.
fn delegate_bar(m: Signal<Model>) -> impl IntoElement {
    when(
        move || m.with(|m| m.agents.iter().any(|a| a.subagent)),
        move || {
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .px_3()
                .pt_2()
                .child(muted(|| "Delegate to:".to_owned()))
                .child(each(
                    move || m.with(|m| m.agents.iter().filter(|a| a.subagent).cloned().collect::<Vec<_>>()),
                    |a: &Agent| a.id.clone(),
                    move |a, _| {
                        let on = move || m.with(|m| m.delegate.contains(&a.with(|a| a.name.clone())));
                        button()
                            .on_press(move || {
                                let name = a.with_untracked(|a| a.name.clone());
                                m.update(|m| {
                                    if !m.delegate.remove(&name) {
                                        m.delegate.insert(name);
                                    }
                                });
                            })
                            .px_3()
                            .py_1()
                            .rounded(px(999.0))
                            .border_1()
                            .border_color(move || if on() { theme().primary } else { theme().border })
                            .bg(move || if on() { theme().primary } else { theme().background })
                            .active(|s| s.opacity(0.7))
                            .child(
                                text(move || a.with(|a| format!("@{}", a.name)))
                                    .text_sm()
                                    .text_color(move || if on() { theme().primary_foreground } else { theme().foreground }),
                            )
                    },
                ))
        },
    )
}

fn item_view(m: Signal<Model>, i: ReadSignal<Item>, out: Out) -> impl IntoElement {
    let kind = move || i.with(|i| i.kind);
    let state = move || i.with(|i| i.state);
    let carded = move || matches!(kind(), Kind::User | Kind::Tool | Kind::Permission | Kind::Error);
    let label = move || {
        i.with(|i| match i.kind {
            Kind::User => "You".to_owned(),
            Kind::Assistant => "Assistant".to_owned(),
            Kind::Reasoning => "Thinking".to_owned(),
            Kind::Tool => {
                let mark = match i.state {
                    State::Running => "⋯ ",
                    State::Done => "✓ ",
                    State::Failed => "✗ ",
                    _ => "",
                };
                format!("{mark}{}", i.title)
            }
            Kind::Permission => format!("Permission · {}", i.title),
            Kind::Error => "Error".to_owned(),
        })
    };
    view()
        .gap_1()
        .p(move || px(if carded() { 10.0 } else { 0.0 }))
        .rounded(move || theme().radius)
        .border(move || px(if matches!(kind(), Kind::Tool | Kind::Permission | Kind::Error) { 1.0 } else { 0.0 }))
        .border_color(move || match (kind(), state()) {
            (Kind::Error, _) | (_, State::Failed) => rgb(0xd0453a).into(),
            (Kind::Permission, State::Waiting) => theme().primary,
            _ => theme().border,
        })
        .bg(move || if kind() == Kind::User { theme().muted } else { theme().background })
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || if kind() == Kind::User { theme().primary } else { theme().muted_foreground }),
        )
        .child(when(
            move || i.with(|i| !i.text.is_empty()),
            move || {
                text(move || i.with(|i| i.text.clone()))
                    .selectable(true)
                    .text_sm()
                    .text_color(move || if kind() == Kind::Reasoning { theme().muted_foreground } else { theme().foreground })
            },
        ))
        .child(when(
            move || i.with(|i| !i.detail.is_empty()),
            move || {
                text(move || i.with(|i| i.detail.clone()))
                    .selectable(true)
                    .text_xs()
                    .p_2()
                    .rounded(move || theme().radius)
                    .bg(move || theme().muted)
                    .text_color(move || theme().muted_foreground)
            },
        ))
        .child(when(
            move || kind() == Kind::Permission && state() == State::Waiting,
            move || {
                let reply: Rc<dyn Fn(Reply)> = {
                    let out = out.clone();
                    Rc::new(move |reply| {
                        let session = m.with_untracked(|m| m.shown());
                        let id = i.with_untracked(|i| i.id.clone());
                        out(Cmd::Permission { session, id, reply });
                    })
                };
                let (a, b, c) = (reply.clone(), reply.clone(), reply);
                view()
                    .flex_row()
                    .gap_2()
                    .pt_1()
                    .child(primary_button("Allow once", move || a(Reply::Once)))
                    .child(small_button("Always allow", move || b(Reply::Always)))
                    .child(small_button("Reject", move || c(Reply::Reject)))
            },
        ))
}

// ── Control ───────────────────────────────────────────────────────────────

fn control(m: Signal<Model>, out: Out) -> impl IntoElement {
    // The editor's text; `None` until edited, so it shows the server's.
    let draft = signal(None::<String>);
    let apply = out.clone();
    let clear = out.clone();
    let pick = out;
    view()
        .w(px(CONTROL))
        .flex_shrink_0()
        .border_l_1()
        .border_l_color(move || theme().border)
        .child(
            scroll().flex_1().child(
                view()
                    .gap_2()
                    .pb_4()
                    .child(section_label("AGENT"))
                    .child(
                        view().px_3().gap_1().child(each(
                            move || m.with(|m| m.agents.iter().filter(|a| a.primary).cloned().collect::<Vec<_>>()),
                            |a: &Agent| a.id.clone(),
                            move |a, _| {
                                let out = pick.clone();
                                let on = move || m.with(|m| m.agent == a.with(|a| a.id.clone()));
                                button()
                                    .on_press(move || out(Cmd::SwitchAgent(a.with_untracked(|a| a.id.clone()))))
                                    .p_2()
                                    .gap_1()
                                    .rounded(move || theme().radius)
                                    .border_1()
                                    .border_color(move || if on() { theme().primary } else { theme().border })
                                    .active(|s| s.opacity(0.7))
                                    .child(text(move || a.with(|a| a.name.clone())).text_sm().font_weight(FontWeight::SEMIBOLD).text_color(move || theme().foreground))
                                    .child(when(
                                        move || a.with(|a| !a.description.is_empty()),
                                        move || text(move || a.with(|a| a.description.clone())).text_xs().text_color(move || theme().muted_foreground),
                                    ))
                            },
                        )),
                    )
                    .child(section_label("SYSTEM PROMPT"))
                    .child(
                        view()
                            .px_3()
                            .gap_2()
                            .child(muted(|| "Added to the agent's instructions, for this session and every new one.".to_owned()))
                            .child(
                                input()
                                    .multiline(true)
                                    .value(move || draft.get().unwrap_or_else(|| m.with(|m| m.system.clone())))
                                    .on_change(move |v: &str| draft.set(Some(v.to_owned())))
                                    .placeholder("e.g. You are a careful senior engineer. Plan first, delegate research to subagents, then make small, tested changes.")
                                    .h(px(180.0))
                                    .px_3()
                                    .py_2()
                                    .border_1()
                                    .border_color(move || theme().input)
                                    .rounded(move || theme().radius)
                                    .text_sm()
                                    .text_color(move || theme().foreground),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .gap_2()
                                    .child(primary_button("Apply", move || {
                                        let text = draft.get_untracked().unwrap_or_else(|| m.with_untracked(|m| m.system.clone()));
                                        apply(Cmd::SetSystem(text));
                                    }))
                                    .child(small_button("Clear", move || {
                                        draft.set(Some(String::new()));
                                        clear(Cmd::SetSystem(String::new()));
                                    })),
                            )
                            .child(muted(move || {
                                m.with(|m| if m.system.trim().is_empty() { "No custom system prompt".to_owned() } else { format!("Active · {} characters", m.system.chars().count()) })
                            })),
                    )
                    .child(section_label("ORCHESTRATION"))
                    .child(
                        view()
                            .px_3()
                            .gap_1()
                            .child(muted(move || m.with(|m| format!("{} session(s) in this run", m.ws.sessions.len()))))
                            .child(muted(move || m.with(|m| format!("{} subagent(s) working", m.ws.active_subagents()))))
                            .child(muted(move || {
                                m.with(|m| format!("{} tool call(s) running", m.ws.transcripts.values().map(|t| t.running()).sum::<usize>()))
                            }))
                            .child(muted(move || {
                                m.with(|m| {
                                    if m.delegate.is_empty() {
                                        "Delegation: the agent decides".to_owned()
                                    } else {
                                        format!("Delegating to {}", m.delegate.iter().map(|d| format!("@{d}")).collect::<Vec<_>>().join(", "))
                                    }
                                })
                            })),
                    )
                    .child(section_label("USAGE"))
                    .child(
                        view()
                            .px_3()
                            .gap_1()
                            .child(muted(move || m.with(|m| format!("{} tokens", m.ws.sessions.iter().map(|s| s.tokens).sum::<f64>() as u64))))
                            .child(muted(move || m.with(|m| format!("${:.4}", m.ws.total_cost())))),
                    ),
            ),
        )
}

// ── Pieces ────────────────────────────────────────────────────────────────

fn section_label(s: &'static str) -> impl IntoElement {
    text(s).text_xs().font_weight(FontWeight::SEMIBOLD).px_3().pt_3().pb_1().text_color(move || theme().muted_foreground)
}

fn muted(f: impl Fn() -> String + 'static) -> impl IntoElement {
    text(f).text_xs().text_color(move || theme().muted_foreground)
}

fn small_button(label: &'static str, on: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(on)
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().background)
        .active(|s| s.opacity(0.6))
        .child(text(label).text_sm().text_color(move || theme().foreground))
}

fn primary_button(label: &'static str, on: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(on)
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().primary)
        .active(|s| s.opacity(0.6))
        .child(text(label).text_sm().text_color(move || theme().primary_foreground))
}
