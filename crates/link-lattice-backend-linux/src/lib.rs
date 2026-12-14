//! Linux link observation and mutation, using native rtnetlink.
#![cfg(target_os = "linux")]
#![warn(missing_docs)]

mod control;
pub use control::{Link, LinkChange, LinkQuery, RouteSocket};
