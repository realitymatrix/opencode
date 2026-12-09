//! The OpenCode screen in native views: a header with the session title and
//! a New button, the conversation as a list, a status line and the prompt.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use nsh_base::{button, input, theme};
use nsh_core::element::Position;
use nsh_core::prelude::*;

use crate::backend::{Cmd, Ev};
use crate::transcript::{Message, Role, Transcript};

/// How often the UI drains the backend's events.
const POLL: Duration = Duration::from_millis(30);

#[derive(Clone, Default)]
struct State {
    transcript: Rc<RefCell<Transcript>>,
    /// Bumped on every transcript change, so readers re-run.
    version: u64,
    title: String,
    status: String,
    busy: bool,
}

pub fn screen(tx: Sender<Cmd>, rx: Rc<Receiver<Ev>>) -> impl IntoElement {
    let state = signal(State { title: "New session".into(), status: "Connecting to the OpenCode server…".into(), ..Default::default() });
    let draft = signal(String::new());
    let list = element_ref();

    let poll = set_interval(POLL, move || {
        let mut changed = false;
        while let Ok(ev) = rx.try_recv() {
            changed = true;
            state.update(|s| apply(s, ev));
        }
        if changed {
            list.scroll_to_end(true);
        }
    });
    // The poll lives as long as the window.
    std::mem::forget(poll);

    let tx_send = tx.clone();
    let send = Rc::new(move || {
        let text = draft.get_untracked().trim().to_owned();
        if text.is_empty() {
            return;
        }
        draft.set(String::new());
        if text == "/new" {
            let _ = tx_send.send(Cmd::NewSession);
            return;
        }
        state.update(|s| {
            s.transcript.borrow_mut().user(&text);
            s.version += 1;
        });
        let _ = tx_send.send(Cmd::Prompt(text));
    });
    let send2 = send.clone();
    let tx_new = tx.clone();
    let tx_stop = tx;

    let count = move || state.with(|s| { let _ = s.version; s.transcript.borrow().messages().len() });
    let keys = move || state.with(|s| { let _ = s.version; s.transcript.borrow().messages().iter().map(|m| m.id.clone()).collect::<Vec<_>>() });
    let row = move |at: Position| {
        let m = computed(move || state.with(|s| { let _ = s.version; s.transcript.borrow().messages().get(at.index()).cloned() }));
        message_row(m)
    };

    view()
        .flex_1()
        .bg(move || theme().background)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(text("OpenCode").font_weight(FontWeight::BOLD).text_color(move || theme().foreground))
                        .child(text(move || state.with(|s| s.title.clone())).text_color(move || theme().muted_foreground)),
                )
                .child(
                    button()
                        .on_press(move || drop(tx_new.send(Cmd::NewSession)))
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .border_1()
                        .border_color(move || theme().border)
                        .active(|s| s.opacity(0.6))
                        .child(text("New session").text_color(move || theme().foreground)),
                ),
        )
        .child(
            virtual_list(count, row)
                .keys(keys)
                .estimated_item_size(px(56.0))
                .element_ref(&list)
                .flex_1()
                .px_4(),
        )
        .child(
            text(move || state.with(|s| s.status.clone()))
                .px_4()
                .py_1()
                .text_color(move || theme().muted_foreground),
        )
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
                        .on_submit(move |_: &str| send2())
                        .placeholder("Ask anything…  (/new starts a session)")
                        .flex_1()
                        .px_3()
                        .py_2()
                        .border_1()
                        .border_color(move || theme().input)
                        .rounded(move || theme().radius)
                        .text_color(move || theme().foreground),
                )
                .child(when(
                    move || state.with(|s| s.busy),
                    move || {
                        let tx = tx_stop.clone();
                        button()
                            .on_press(move || drop(tx.send(Cmd::Abort)))
                            .px_4()
                            .py_2()
                            .rounded(move || theme().radius)
                            .bg(move || theme().muted)
                            .active(|s| s.opacity(0.6))
                            .child(text("Stop").text_color(move || theme().foreground))
                    },
                ))
                .child(
                    button()
                        .disabled(move || draft.with(|d| d.trim().is_empty()))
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

fn message_row(m: Memo<Option<Message>>) -> impl IntoElement {
    let role = move || m.get().map(|m| m.role).unwrap_or(Role::Assistant);
    view()
        .py_2()
        .gap_1()
        .child(
            text(move || match role() {
                Role::User => "You",
                Role::Assistant => "OpenCode",
                Role::Tool => "Tool",
                Role::Error => "Error",
            })
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || if role() == Role::User { theme().primary } else { theme().muted_foreground }),
        )
        .child(
            text(move || m.get().map(|m| m.text).unwrap_or_default())
                .selectable(true)
                .text_color(move || theme().foreground),
        )
}

impl PartialEq for State {
    fn eq(&self, o: &Self) -> bool {
        Rc::ptr_eq(&self.transcript, &o.transcript) && self.version == o.version && self.title == o.title && self.status == o.status && self.busy == o.busy
    }
}

fn apply(s: &mut State, ev: Ev) {
    match ev {
        Ev::Status(t) => s.status = t,
        Ev::Session { title } => {
            s.title = title;
            s.transcript.borrow_mut().clear();
            s.busy = false;
        }
        Ev::Title(t) => s.title = t,
        Ev::Busy(b) => {
            s.busy = b;
            if !b {
                s.status = "Ready".into();
            }
        }
        Ev::Part { id, role, text } => s.transcript.borrow_mut().upsert(&id, role, text),
        Ev::Error(e) => {
            s.status = "Error".into();
            s.transcript.borrow_mut().error(&e);
        }
    }
    s.version += 1;
}
