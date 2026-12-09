# OpenCode Native Shell

An agentic desktop interface for OpenCode, built on [Native Shell (nsh)](https://nsh.dev) with the platform's own
views (Win32 + Direct2D on Windows, AppKit on macOS, GTK 4 on Linux; UIKit/Android views and HTML through
`nsh package`), styled with `nsh-base` and its theme.

## The screen

| Column | What it does |
|---|---|
| **Sessions** | The orchestrator (root session) and every subagent session it spawns, as a live tree with busy state. Select one to read its transcript; total cost and running subagents at the bottom. |
| **Conversation** | Streaming assistant text, reasoning, tool-call cards (name, input summary, output, ✓/✗), and permission requests with *Allow once / Always allow / Reject*. The composer has **Delegate to** chips for subagents (sent as agent attachments, so the primary agent hands work to them), Send, and Stop (interrupts every busy session). |
| **Control** | Primary agent picker (`session.switchAgent`), a **system prompt** editor (stored as the session's `native-shell` instruction entry, re-applied to every new session), orchestration counters and token/cost usage. |

It is a client of the OpenCode server: it finds or starts it through `opencode-service` (the same discovery as the
terminal client; `OPENCODE_SERVER=<url>` overrides) and talks to it with `opencode-api`.

```
src/backend.rs     server connection on a tokio thread: sessions, subagents, events, commands
src/transcript.rs  the model: per-session items merged as they stream, the session tree
src/ui.rs          the three-column screen
src/lib.rs         the nsh root component (`App`, registered for `nsh.json`)
src/main.rs        native window on Windows, macOS and Linux
```

## Setup

nsh comes from the `omnixel-pixels` branch of
[realitymatrix/nsh-omnixel](https://github.com/realitymatrix/nsh-omnixel), checked out as `nsh-fork` beside this
repository:

```
<parent>/opencode     this repository
<parent>/nsh-fork     git clone -b omnixel-pixels https://github.com/realitymatrix/nsh-omnixel nsh-fork
```

## Run

```sh
cd packages/native-shell
cargo run                  # native window
cargo test
nsh package --target web   # static web build, with nsh-fork's nsh CLI
```
