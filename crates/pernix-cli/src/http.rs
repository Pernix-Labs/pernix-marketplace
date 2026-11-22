//! Hand-written HTTP/1.1 client over `Conn` (DC1, DC4).

use std::fs::File;

use crate::conn::Conn;
use crate::exit::Local;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
}

/// Request headers beyond `Host`, `Content-Length`, `Content-Type`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Headers<'a> {
    pub token: &'a [u8],
    pub terminal: Option<&'a str>,
    pub agent: Option<&'a str>,
    pub key: Option<&'a str>,
}

#[derive(Debug)]
pub enum Body<'a> {
    Empty,
    Json(&'a [u8]),
    File(&'a mut File, u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    pub status: u16,
    pub len: u64,
    pub json: bool,
}

/// Writes one request, parses the response head from a 4 KiB stack buffer.
pub fn request(
    conn: &mut Conn,
    method: Method,
    path: &str,
    headers: &Headers<'_>,
    body: Body<'_>,
) -> Result<Head, Local> {
    let _ = (conn, method, path, headers, body);
    todo!("task 5")
}

/// Exactly `head.len` bytes into one presized `Vec`.
pub fn read_body(conn: &mut Conn, head: &Head) -> Result<Vec<u8>, Local> {
    let _ = (conn, head);
    todo!("task 5")
}
