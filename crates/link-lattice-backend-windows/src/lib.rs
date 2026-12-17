//! Windows MAC observation and explicit driver-backed address changes.
#![cfg(windows)]
#![warn(missing_docs)]

mod mac;
pub use mac::{
    admin_up, carrier_up, configure_mac_address, mac_address, mac_from_physical_address, mtu,
    restart_and_verify_mac_address, set_admin_up, set_mtu,
};

use link_lattice_model::{Capability, CapabilityProvider};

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
