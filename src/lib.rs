//! Everything StreamStitch does, without its UI.

pub mod core;
pub mod engine;
#[cfg(all(test, unix))]
mod test_server;
