//! The conversation as shown: per session, ordered items (messages,
//! reasoning, tool calls, permission requests), each keyed by the server's
//! id so streaming updates replace it in place.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    User,
    Assistant,
    Reasoning,
    Tool,
    Permission,
    /// `Agent · model · time` after an assistant step; `title` is the agent.
    Footer,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    None,
    Running,
    Waiting,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    /// Tool name, permission action, or a label.
    pub title: String,
    pub text: String,
    /// Tool output or error.
    pub detail: String,
    pub state: State,
}

impl Item {
    pub fn new(id: impl Into<String>, kind: Kind, title: &str, text: impl Into<String>) -> Self {
        Self { id: id.into(), kind, title: title.to_owned(), text: text.into(), detail: String::new(), state: State::None }
    }
}

/// One session's items.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Transcript {
    items: Vec<Item>,
    local: usize,
}

impl Transcript {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// A prompt the user just sent.
    pub fn user(&mut self, text: &str) {
        self.local += 1;
        self.items.push(Item::new(format!("local:{}", self.local), Kind::User, "", text));
    }

    pub fn error(&mut self, text: &str) {
        self.local += 1;
        self.items.push(Item::new(format!("local:{}", self.local), Kind::Error, "", text));
    }

    /// Inserts `item`, or merges it into the item with its id: empty fields
    /// of an update keep what was there (a tool's result keeps its input).
    pub fn upsert(&mut self, item: Item) {
        if let Some(m) = self.items.iter_mut().find(|m| m.id == item.id) {
            if !item.title.is_empty() {
                m.title = item.title;
            }
            if !item.text.is_empty() {
                m.text = item.text;
            }
            if !item.detail.is_empty() {
                m.detail = item.detail;
            }
            if item.state != State::None {
                m.state = item.state;
            }
            return;
        }
        self.items.push(item);
    }

    pub fn set_state(&mut self, id: &str, state: State) {
        if let Some(m) = self.items.iter_mut().find(|m| m.id == id) {
            m.state = state;
        }
    }

    /// Tool calls still running.
    pub fn running(&self) -> usize {
        self.items.iter().filter(|i| i.kind == Kind::Tool && i.state == State::Running).count()
    }
}

/// A session in the orchestration tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub id: String,
    pub parent: Option<String>,
    pub title: String,
    pub busy: bool,
    pub cost: f64,
    pub tokens: f64,
}

/// Every session of the current run: the root first, then its subagents in
/// the order they spawned.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Workspace {
    pub sessions: Vec<Session>,
    pub transcripts: HashMap<String, Transcript>,
}

impl Workspace {
    pub fn reset(&mut self, root: &str, title: &str) {
        self.sessions = vec![Session { id: root.to_owned(), parent: None, title: title.to_owned(), busy: false, cost: 0.0, tokens: 0.0 }];
        self.transcripts.clear();
    }

    pub fn root(&self) -> Option<&Session> {
        self.sessions.first()
    }

    pub fn session(&mut self, id: &str) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    pub fn add_child(&mut self, id: &str, parent: &str, title: &str) {
        if self.sessions.iter().any(|s| s.id == id) {
            return;
        }
        self.sessions.push(Session { id: id.to_owned(), parent: Some(parent.to_owned()), title: title.to_owned(), busy: true, cost: 0.0, tokens: 0.0 });
    }

    /// How deep `id` sits under the root.
    pub fn depth(&self, id: &str) -> usize {
        let mut d = 0;
        let mut at = id.to_owned();
        while let Some(p) = self.sessions.iter().find(|s| s.id == at).and_then(|s| s.parent.clone()) {
            d += 1;
            at = p;
            if d > 16 {
                break;
            }
        }
        d
    }

    pub fn transcript(&mut self, id: &str) -> &mut Transcript {
        self.transcripts.entry(id.to_owned()).or_default()
    }

    pub fn total_cost(&self) -> f64 {
        self.sessions.iter().map(|s| s.cost).sum()
    }

    pub fn active_subagents(&self) -> usize {
        self.sessions.iter().filter(|s| s.parent.is_some() && s.busy).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_result_keeps_its_input() {
        let mut t = Transcript::default();
        let mut call = Item::new("tool:1", Kind::Tool, "bash", "ls -la");
        call.state = State::Running;
        t.upsert(call);
        let mut done = Item::new("tool:1", Kind::Tool, "", "");
        done.detail = "a\nb".into();
        done.state = State::Done;
        t.upsert(done);
        assert_eq!(t.items().len(), 1);
        assert_eq!(t.items()[0].text, "ls -la");
        assert_eq!(t.items()[0].state, State::Done);
        assert_eq!(t.running(), 0);
    }

    #[test]
    fn subagents_nest_under_the_root() {
        let mut w = Workspace::default();
        w.reset("root", "Root");
        w.add_child("a", "root", "explore");
        w.add_child("b", "a", "nested");
        assert_eq!(w.depth("b"), 2);
        assert_eq!(w.active_subagents(), 2);
    }
}
