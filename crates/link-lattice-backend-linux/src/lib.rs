#![cfg_attr(target_os = "linux", doc = include_str!("../README.md"))]
#![cfg_attr(
    not(target_os = "linux"),
    doc = "Native link control is available on Linux."
)]
#![cfg(target_os = "linux")]
#![warn(missing_docs)]

mod control;
pub use control::{Link, LinkChange, LinkQuery, RouteSocket, link_config_message};

use link_lattice_platform::{Capability, CapabilityProvider, LinkControl};

/// Native backend capability descriptor.
/// Flags describe implemented mechanisms, not device-specific authorization.
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeCapabilities;

impl CapabilityProvider for NativeCapabilities {
    type Set = Capability;

    fn capabilities(&self) -> Capability {
        Capability::MAC_READ
            .union(Capability::MAC_MUTATION)
            .union(Capability::MTU_READ)
            .union(Capability::MTU_MUTATION)
            .union(Capability::ADMIN_STATE)
            .union(Capability::CARRIER_READ)
    }
}

impl CapabilityProvider for RouteSocket {
    type Set = Capability;

    fn capabilities(&self) -> Capability {
        NativeCapabilities.capabilities()
    }
}

impl LinkControl for RouteSocket {
    type Interface = u32;

    fn mac_address(
        &mut self,
        interface: &Self::Interface,
    ) -> std::io::Result<link_lattice_model::MacAddress> {
        RouteSocket::mac_address(self, *interface)
    }

    fn mtu(&mut self, interface: &Self::Interface) -> std::io::Result<u32> {
        RouteSocket::mtu(self, *interface)
    }

    fn admin_up(&mut self, interface: &Self::Interface) -> std::io::Result<bool> {
        RouteSocket::admin_up(self, *interface)
    }

    fn carrier_up(&mut self, interface: &Self::Interface) -> std::io::Result<Option<bool>> {
        RouteSocket::carrier_up(self, *interface)
    }

    fn set_mtu(&mut self, interface: &Self::Interface, mtu: u32) -> std::io::Result<()> {
        RouteSocket::set_mtu(self, *interface, mtu)
    }

    fn set_admin_up(&mut self, interface: &Self::Interface, up: bool) -> std::io::Result<()> {
        RouteSocket::set_admin_up(self, *interface, up)
    }
}

#[cfg(test)]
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
        assert!(backend.supports(Capability::CARRIER_READ));
    }
}
