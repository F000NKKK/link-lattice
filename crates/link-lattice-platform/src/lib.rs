//! Portable link control and capability contracts. No socket or runtime.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod capabilities;
pub use capabilities::{
    Addition, AdditionProvider, Capability, CapabilityProvider, DescribedSet, UnsupportedCapability,
};
use link_lattice_model::MacAddress;
use std::io;

/// Shared contract for controlling an existing interface.
///
/// The backend chooses its native interface identity. A capability describes
/// the implementation, not device support, authorization or current state.
/// MAC configuration and activation remain explicit backend operations.
pub trait LinkControl: CapabilityProvider<Set = Capability> {
    /// Native interface identifier or name.
    type Interface: ?Sized;

    /// Reads the effective hardware address.
    fn mac_address(&mut self, interface: &Self::Interface) -> io::Result<MacAddress>;
    /// Reads the interface MTU.
    fn mtu(&mut self, interface: &Self::Interface) -> io::Result<u32>;
    /// Reads the administrative state, not the physical carrier state.
    fn admin_up(&mut self, interface: &Self::Interface) -> io::Result<bool>;
    /// Observes carrier; `Ok(None)` means the backend reported no known state.
    ///
    /// An implementation without a carrier mechanism returns `Unsupported`.
    fn carrier_up(&mut self, _interface: &Self::Interface) -> io::Result<Option<bool>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    /// Requests an MTU change. On error callers may need to re-read state.
    fn set_mtu(&mut self, interface: &Self::Interface, mtu: u32) -> io::Result<()>;
    /// Requests an administrative state change.
    fn set_admin_up(&mut self, interface: &Self::Interface, up: bool) -> io::Result<()>;
}

/// Rejects addresses that cannot be configured on an interface.
pub fn validate_interface_mac(mac: MacAddress) -> io::Result<()> {
    if mac.is_interface_address() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "MAC must be nonzero unicast",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_zero_and_group_addresses_but_accepts_local_unicast() {
        for bytes in [[0; 6], [0xff; 6], [1, 0, 0, 0, 0, 1]] {
            assert_eq!(
                validate_interface_mac(MacAddress::new(bytes))
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::InvalidInput
            );
        }
        assert!(validate_interface_mac(MacAddress::new([2, 0, 0, 0, 0, 1])).is_ok());
    }
}
