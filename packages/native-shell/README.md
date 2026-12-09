# OpenCode Native Shell

OpenCode as a native desktop/mobile/web app, built on [Native Shell (nsh)](https://nsh.dev):
real platform views (Win32 + Direct2D on Windows, AppKit on macOS, GTK 4 on Linux, UIKit/Android views on
phones, HTML on the web), styled with `nsh-base` and its theme.

It is a thin client: it finds or starts the local OpenCode server through `opencode-service`
(the same discovery the terminal client uses; `OPENCODE_SERVER=<url>` overrides), opens a session, sends
prompts and streams the assistant's text from the server's event stream with `opencode-api`.

```
src/backend.rs     server connection on a tokio thread: session, prompt, interrupt, events
src/transcript.rs  the conversation model (parts streamed in place)
src/ui.rs          the screen: header + New session, message list, status line, prompt + Send/Stop
src/lib.rs         the nsh root component (`App`, registered for `nsh.json`)
src/main.rs        native window on Windows, macOS and Linux
```

## Setup

nsh is used from the `omnixel-pixels` branch of
[realitymatrix/nsh-omnixel](https://github.com/realitymatrix/nsh-omnixel), checked out as `nsh-fork`
next to this repository:

```
<parent>/opencode          this repo
<parent>/nsh-fork          git clone -b omnixel-pixels https://github.com/realitymatrix/nsh-omnixel nsh-fork
```

## Run

```sh
cd packages/native-shell
cargo run                              # native window
nsh package --target web               # static web build (with nsh-fork's nsh CLI)
```

Keys: Enter sends; `/new` (or the button) starts a new session; Stop interrupts the running turn.
