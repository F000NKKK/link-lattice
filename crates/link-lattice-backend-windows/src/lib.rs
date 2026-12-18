#![cfg_attr(windows, doc = include_str!("../README.md"))]
#![cfg_attr(not(windows), doc = "Native link control is available on Windows.")]
#![cfg(windows)]
#![warn(missing_docs)]

mod mac;
pub use mac::{
    admin_up, carrier_up, configure_mac_address, mac_address, mac_from_physical_address, mtu,
    restart_and_verify_mac_address, set_admin_up, set_mtu,
};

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
            .union(Capability::MAC_PERSISTENT_CONFIGURATION)
            .union(Capability::MTU_READ)
            .union(Capability::MTU_MUTATION)
            .union(Capability::ADMIN_STATE)
            .union(Capability::CARRIER_READ)
    }
}

impl LinkControl for NativeCapabilities {
    type Interface = u64;

    fn mac_address(
        &mut self,
        interface: &Self::Interface,
    ) -> std::io::Result<link_lattice_model::MacAddress> {
        mac::mac_address(*interface)
    }

    fn mtu(&mut self, interface: &Self::Interface) -> std::io::Result<u32> {
        mac::mtu(*interface)
    }

    fn admin_up(&mut self, interface: &Self::Interface) -> std::io::Result<bool> {
        mac::admin_up(*interface)
    }

    fn carrier_up(&mut self, interface: &Self::Interface) -> std::io::Result<Option<bool>> {
        mac::carrier_up(*interface)
    }

    fn set_mtu(&mut self, interface: &Self::Interface, mtu: u32) -> std::io::Result<()> {
        mac::set_mtu(*interface, mtu).map(drop)
    }

    fn set_admin_up(&mut self, interface: &Self::Interface, up: bool) -> std::io::Result<()> {
        mac::set_admin_up(*interface, up).map(drop)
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
        assert!(backend.supports(Capability::MAC_PERSISTENT_CONFIGURATION));
        assert!(backend.supports(Capability::MTU_READ));
        assert!(backend.supports(Capability::MTU_MUTATION));
        assert!(backend.supports(Capability::ADMIN_STATE));
        assert!(backend.supports(Capability::CARRIER_READ));
    }
}
