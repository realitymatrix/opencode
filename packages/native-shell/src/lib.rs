//! OpenCode on Native Shell (nsh): the client in the platform's own views
//! (Win32/Direct2D, AppKit, GTK 4, UIKit, Android views, HTML on the web).

pub mod backend;
pub mod transcript;
mod ui;

use std::sync::mpsc::channel;

use nsh_base::theme;
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

#[native_module("opencode-native-shell/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[component]
pub fn App() -> impl IntoElement {
    let (cmd_tx, cmd_rx) = channel();
    let (ev_tx, ev_rx) = channel();
    backend::spawn(cmd_rx, ev_tx);
    let ev_rx = std::rc::Rc::new(ev_rx);
    app_window()
        .id("main")
        .title("OpenCode Native Shell".to_owned())
        .content(move || view().flex_1().bg(move || theme().background).child(ui::screen(cmd_tx.clone(), ev_rx.clone())))
}
