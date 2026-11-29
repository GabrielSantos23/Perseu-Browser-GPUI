//! The agent socket on Windows: not there yet.
//!
//! On macOS it is a Unix socket in the profile folder that only the same
//! user can reach, checked on both ends. Windows needs a named pipe with an
//! ACL for the same guarantee, and until that is written agents cannot
//! connect: turning Settings › Agents on logs why and does nothing else.

use std::{io, path::Path, sync::mpsc};

use futures::channel::mpsc::UnboundedSender;
use orbit_agent::protocol::Request;

/// Where a connection's replies go, one line each, without the newline.
pub type Replies = mpsc::Sender<String>;

/// What the socket's threads tell the main thread. Matched on, never made
/// while there is no socket.
#[allow(dead_code)]
pub enum Inbound {
    Opened { connection: u64, replies: Replies },
    Request { connection: u64, request: Request },
    Closed { connection: u64 },
}

/// The socket while it is served. Never made on Windows.
pub struct Serving {
    _never: (),
}

pub fn serve(_path: &Path, _inbound: UnboundedSender<Inbound>) -> io::Result<Serving> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "agents cannot connect on Windows yet: the socket needs a named pipe",
    ))
}

impl Serving {
    pub fn stop(self) {}
}
