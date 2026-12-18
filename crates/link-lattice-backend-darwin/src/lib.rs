#![cfg_attr(target_os = "macos", doc = include_str!("../README.md"))]
#![cfg_attr(
    not(target_os = "macos"),
    doc = "Native link control is available on macOS."
)]
#![warn(missing_docs)]

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{
    admin_up, mac_address, mac_from_sockaddr_dl, mtu, set_admin_up, set_mac_address, set_mtu,
};

#[cfg(target_os = "macos")]
use link_lattice_platform::{Capability, CapabilityProvider, LinkControl};

/// Native backend capability descriptor.
/// Flags describe implemented mechanisms, not device-specific authorization.
#[cfg(target_os = "macos")]
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeCapabilities;

#[cfg(target_os = "macos")]
impl CapabilityProvider for NativeCapabilities {
    type Set = Capability;

    fn capabilities(&self) -> Capability {
        Capability::MAC_READ
            .union(Capability::MAC_MUTATION)
            .union(Capability::MTU_READ)
            .union(Capability::MTU_MUTATION)
            .union(Capability::ADMIN_STATE)
    }
}

#[cfg(target_os = "macos")]
impl LinkControl for NativeCapabilities {
    type Interface = str;

    fn mac_address(
        &mut self,
        interface: &Self::Interface,
    ) -> std::io::Result<link_lattice_model::MacAddress> {
        mac::mac_address(interface)
    }

    fn mtu(&mut self, interface: &Self::Interface) -> std::io::Result<u32> {
        mac::mtu(interface)
    }

    fn admin_up(&mut self, interface: &Self::Interface) -> std::io::Result<bool> {
        mac::admin_up(interface)
    }

    fn set_mtu(&mut self, interface: &Self::Interface, mtu: u32) -> std::io::Result<()> {
        mac::set_mtu(interface, mtu)
    }

    fn set_admin_up(&mut self, interface: &Self::Interface, up: bool) -> std::io::Result<()> {
        mac::set_admin_up(interface, up)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod capability_tests {
    use super::*;

    #[test]
    fn native_flags_match_implemented_operations() {
        let backend = NativeCapabilities;
        assert!(backend.supports(Capability::MAC_READ));
        assert!(backend.supports(Capability::MAC_MUTATION));
        assert!(!backend.supports(Capability::MAC_PERSISTENT_CONFIGURATION));
        assert!(backend.supports(Capability::MTU_READ));
        assert!(backend.supports(Capability::MTU_MUTATION));
        assert!(backend.supports(Capability::ADMIN_STATE));
        assert!(!backend.supports(Capability::CARRIER_READ));
    }
}
