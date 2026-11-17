//! Fake runtime server thread. Task 7 fills the bodies.
#![allow(dead_code)] // stub: task 7 implements

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use super::Script;
use crate::method::Method;

/// State shared between the test thread and the server thread.
#[derive(Debug, Default)]
pub(super) struct Shared {
    pub fixtures: PathBuf,
    pub scripts: HashMap<Method, VecDeque<Script>>,
    pub calls: Vec<(Box<str>, Box<[u8]>)>,
    pub runtime_id: String,
    pub token: String,
    pub app_version: Option<String>,
    pub reject_token: bool,
    pub stopped: bool,
}
