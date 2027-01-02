//! Chat titles (Help chats 1, section 8, R8.6, R8.7): a first question makes a one-off agent run
//! for a short title. One lane runs one title at a time, oldest question first, and the answer
//! never waits for it. A title is stored only while the chat's title is still the first words of
//! its first question. Any failure keeps those words and writes nothing into the chat.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pernix_engine::Core;
use tokio::sync::Notify;

use crate::assist::Assist;

/// Longest title the agent may make, in characters (section 8).
const MAX: usize = 60;

/// What the lane works with: the core, the assist slot of title runs and the core's wake.
pub(crate) struct Parts {
    pub core: Arc<Mutex<Core>>,
    pub assist: Arc<Assist>,
    pub wake: Arc<Notify>,
}

/// Runs the queued titles until pernixd stops.
pub(crate) async fn lane(p: Parts) {
    loop {
        p.wake.notified().await;
        while !p.assist.titles_stopped() {
            let Some(job) = crate::lock(&p.core).chat_next_title() else {
                break;
            };
            let entry = crate::lock(&p.core).ai_help_entry();
            let Some((made, dir)) = p.assist.title_run(&entry, &job.question).await else {
                eprintln!("pernixd: chat {}: no title run started", job.chat);
                p.assist.report_title(PathBuf::new());
                continue;
            };
            match made.as_deref().and_then(checked) {
                Some(t) => {
                    if let Err(e) = crate::lock(&p.core).chat_set_title(job.chat, &job.first, &t) {
                        eprintln!("pernixd: chat {}: title not stored: {e:?}", job.chat);
                    }
                }
                None => eprintln!("pernixd: chat {}: no usable title", job.chat),
            }
            p.assist.report_title(dir);
        }
    }
}

/// The agent's title when it fits: trimmed, one line, 1 to 60 characters.
fn checked(t: &str) -> Option<String> {
    let t = t.trim();
    let fits = !t.is_empty() && t.chars().count() <= MAX && !t.chars().any(char::is_control);
    fits.then(|| t.to_owned())
}

#[cfg(test)]
mod tests {
    use super::checked;

    #[test]
    fn title_fits_when_one_line_and_short() {
        assert_eq!(checked("  Retry budget  ").as_deref(), Some("Retry budget"));
        assert_eq!(checked(""), None);
        assert_eq!(checked("two\nlines"), None);
        assert_eq!(checked("tab\there"), None);
        assert_eq!(checked(&"x".repeat(61)), None);
        assert!(checked(&"x".repeat(60)).is_some());
    }
}
