//! Linux link observation and mutation, using native rtnetlink.
#![cfg(target_os = "linux")]
#![warn(missing_docs)]

mod control;
pub use control::{Link, LinkChange, LinkQuery, RouteSocket, link_config_message};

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
        assert!(!backend.supports(Capability::MAC_PERSISTENT_CONFIGURATION));
        assert!(backend.supports(Capability::MTU_READ));
        assert!(backend.supports(Capability::MTU_MUTATION));
        assert!(backend.supports(Capability::ADMIN_STATE));
        assert!(backend.supports(Capability::CARRIER_READ));
    }
}
