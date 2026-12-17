//! Native Darwin MAC observation and mutation for existing Ethernet interfaces.
//! Interface creation, ownership, and administrative state remain with callers.
#![warn(missing_docs)]

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{mac_address, mac_from_sockaddr_dl, mtu, set_mac_address, set_mtu};
