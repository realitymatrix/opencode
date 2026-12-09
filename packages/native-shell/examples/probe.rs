//! Drives the backend without a window: sends one prompt and prints every
//! event the UI would get, for checking against a live server.
//! `cargo run --example probe -- "Say hi"`

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use opencode_native_shell::backend::{spawn, Cmd, Ev};

fn main() {
    let text = std::env::args().nth(1).unwrap_or_else(|| "Reply with the single word: pong".into());
    let (cmd_tx, cmd_rx) = channel();
    let (ev_tx, ev_rx) = channel();
    spawn(cmd_rx, ev_tx);
    let start = Instant::now();
    let mut sent = false;
    while start.elapsed() < Duration::from_secs(180) {
        match ev_rx.recv_timeout(Duration::from_millis(200)) {
            Ok(ev) => {
                let done = matches!(&ev, Ev::Busy { busy: false, .. }) && sent;
                if !matches!(ev, Ev::Agents(_)) {
                    println!("{:>6.1}s {ev:?}", start.elapsed().as_secs_f32());
                }
                if matches!(ev, Ev::Root { .. }) && !sent {
                    sent = true;
                    let _ = cmd_tx.send(Cmd::Prompt { text: text.clone(), delegate: vec![] });
                }
                if done {
                    return;
                }
            }
            Err(_) => {}
        }
    }
    println!("timed out");
}
