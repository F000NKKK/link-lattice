//! Windows MAC observation and explicit driver-backed address changes.
#![cfg(windows)]
#![warn(missing_docs)]

mod mac;
pub use mac::{
    configure_mac_address, mac_address, mac_from_physical_address, restart_and_verify_mac_address,
};
