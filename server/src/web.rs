//! Delivers the client to browsers (architecture: building block `web`).
//!
//! Interface stub for US-001; the behaviour follows with the implementation.

use std::io;
use std::net::SocketAddr;
use std::path::Path;

/// A running web server.
#[derive(Debug)]
pub struct WebServer {}

impl WebServer {
    /// Starts serving the client files in `assets` on `addr` (port 0: any free port).
    pub fn start(_addr: SocketAddr, _assets: &Path) -> io::Result<Self> {
        todo!("FR-008")
    }

    /// The address the server listens on.
    pub fn local_addr(&self) -> SocketAddr {
        todo!("FR-008")
    }
}
