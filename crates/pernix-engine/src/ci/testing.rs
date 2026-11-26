//! Scripted GitHub port for engine tests.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use super::port::{Fail, GitHub};

type Reply = Result<Vec<u8>, Fail>;

/// Queue of replies per login; records every `(login, body)` call. An unscripted call fails the test.
#[derive(Default)]
pub struct Scripted {
    replies: Mutex<HashMap<Box<str>, VecDeque<Reply>>>,
    calls: Mutex<Vec<(Box<str>, Vec<u8>)>>,
}

impl Scripted {
    pub fn push(&self, login: &str, reply: Reply) {
        let mut q = self.replies.lock().unwrap_or_else(|e| e.into_inner());
        q.entry(login.into()).or_default().push_back(reply);
    }

    pub fn calls(&self) -> Vec<(Box<str>, Vec<u8>)> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl GitHub for Scripted {
    fn round(&self, login: &str, body: &[u8], _cancel: &AtomicBool) -> Reply {
        let mut calls = self.calls.lock().unwrap_or_else(|e| e.into_inner());
        calls.push((login.into(), body.to_vec()));
        let mut q = self.replies.lock().unwrap_or_else(|e| e.into_inner());
        match q.get_mut(login).and_then(VecDeque::pop_front) {
            Some(r) => r,
            None => panic!("unscripted GitHub round for {login}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripted_replays_in_order_and_records() {
        let s = Scripted::default();
        s.push("alpha", Ok(b"1".to_vec()));
        s.push("alpha", Err(Fail::Offline));
        let c = AtomicBool::new(false);
        assert_eq!(s.round("alpha", b"q", &c), Ok(b"1".to_vec()));
        assert_eq!(s.round("alpha", b"q", &c), Err(Fail::Offline));
        assert_eq!(s.calls().len(), 2);
    }
}
