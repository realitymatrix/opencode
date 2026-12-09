//! The conversation as shown: ordered messages, each a streaming part keyed
//! by the server's part id so deltas replace in place.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    Tool,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub id: String,
    pub role: Role,
    pub text: String,
}

#[derive(Default)]
pub struct Transcript {
    messages: Vec<Message>,
    local: usize,
}

impl Transcript {
    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    pub fn clear(&mut self) {
        self.messages.clear();
    }

    /// A prompt the user just sent (shown before the server echoes it).
    pub fn user(&mut self, text: &str) {
        self.local += 1;
        self.messages.push(Message { id: format!("local:{}", self.local), role: Role::User, text: text.to_owned() });
    }

    pub fn error(&mut self, text: &str) {
        self.local += 1;
        self.messages.push(Message { id: format!("local:{}", self.local), role: Role::Error, text: text.to_owned() });
    }

    /// Sets part `id`'s whole text, adding it at the end when new. A user
    /// part from the server replaces the matching local echo instead.
    pub fn upsert(&mut self, id: &str, role: Role, text: String) {
        if let Some(m) = self.messages.iter_mut().find(|m| m.id == id) {
            m.text = text;
            return;
        }
        if role == Role::User {
            if let Some(m) = self.messages.iter_mut().find(|m| m.id.starts_with("local:") && m.role == Role::User && m.text == text) {
                m.id = id.to_owned();
                return;
            }
        }
        self.messages.push(Message { id: id.to_owned(), role, text });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_replaces_in_place() {
        let mut t = Transcript::default();
        t.user("hi");
        t.upsert("p1", Role::User, "hi".into());
        t.upsert("p2", Role::Assistant, "Hel".into());
        t.upsert("p2", Role::Assistant, "Hello".into());
        assert_eq!(t.messages().len(), 2);
        assert_eq!(t.messages()[0].id, "p1");
        assert_eq!(t.messages()[1].text, "Hello");
    }
}
