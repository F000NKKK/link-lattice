//! Canonical link-layer value types.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod mac;
pub use mac::MacAddress;

/// Native link-layer capabilities, independent of permissions and driver policy.
///
/// Each flag describes a platform-neutral operation and its contract, never
/// a particular operating system, driver API, or implementation mechanism.
/// Backends advertise a flag only when they implement that contract. An absent
/// flag does not by itself establish that the operating system cannot support it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Capability(u32);

impl Capability {
    /// Read the effective MAC address.
    pub const MAC_READ: Self = Self(1 << 0);
    /// Request a change to the effective MAC address.
    pub const MAC_MUTATION: Self = Self(1 << 1);
    /// Configure a MAC address in durable interface configuration intended
    /// to survive interface recreation or system restart.
    ///
    /// This is distinct from changing the currently effective address.
    /// Applying the configuration may require a separate activation step.
    /// Device support and authorization must still be checked by the operation.
    pub const MAC_PERSISTENT_CONFIGURATION: Self = Self(1 << 2);
    /// Read interface MTU.
    pub const MTU_READ: Self = Self(1 << 3);
    /// Request an interface MTU change.
    pub const MTU_MUTATION: Self = Self(1 << 4);
    /// Request an administrative state change.
    pub const ADMIN_STATE: Self = Self(1 << 5);

    /// No native capabilities.
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Whether all requested capabilities are present.
    pub const fn contains(self, requested: Self) -> bool {
        self.0 & requested.0 == requested.0
    }

    /// Combine native capabilities.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Reports native capabilities without implying authorization or device support.
pub trait CapabilityProvider {
    /// Returns the currently available native capabilities.
    fn capabilities(&self) -> Capability;

    /// Checks whether every requested capability is available.
    fn supports(&self, requested: Capability) -> bool {
        self.capabilities().contains(requested)
    }
}

#[cfg(test)]
mod capability_tests {
    use super::*;

    #[test]
    fn native_capabilities_are_independent() {
        let flags = [
            Capability::MAC_READ,
            Capability::MAC_MUTATION,
            Capability::MAC_PERSISTENT_CONFIGURATION,
            Capability::MTU_READ,
            Capability::MTU_MUTATION,
            Capability::ADMIN_STATE,
        ];
        for (i, flag) in flags.iter().enumerate() {
            assert!(!Capability::empty().contains(*flag));
            for (j, other) in flags.iter().enumerate() {
                assert_eq!(flag.contains(*other), i == j);
            }
        }
        let combined = Capability::MAC_READ.union(Capability::MTU_READ);
        assert!(combined.contains(Capability::MAC_READ));
        assert!(combined.contains(Capability::MTU_READ));
        assert!(!combined.contains(Capability::MAC_MUTATION));
    }
}
