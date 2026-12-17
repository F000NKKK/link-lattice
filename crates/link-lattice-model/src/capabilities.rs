//! Native support declarations backed by Cap Potentia, not platform probes.

pub use cap_potentia_core::{AdditionProvider, CapabilityProvider, DescribedSet};
use cap_potentia_core::{CapabilitySet, additions, capabilities};

capabilities! {
    /// Native link-layer capabilities, independent of permissions and driver policy.
    ///
    /// Each flag describes a platform-neutral operation and its contract, never
    /// a particular operating system, driver API, or implementation mechanism.
    /// Backends advertise a flag only when they implement that contract. An absent
    /// flag does not by itself establish that the operating system cannot support it.
    pub Capability: u32 {
        /// Read the effective MAC address.
        MAC_READ = 1 << 0,
        /// Request a change to the effective MAC address.
        MAC_MUTATION = 1 << 1,
        /// Configure a MAC address in durable interface configuration intended
        /// to survive interface recreation or system restart.
        ///
        /// This is distinct from changing the currently effective address.
        /// Applying the configuration may require a separate activation step.
        /// Device support and authorization must still be checked by the operation.
        MAC_PERSISTENT_CONFIGURATION = 1 << 2,
        /// Read interface MTU.
        MTU_READ = 1 << 3,
        /// Request an interface MTU change.
        MTU_MUTATION = 1 << 4,
        /// Request an administrative state change.
        ADMIN_STATE = 1 << 5,
        /// Receive raw Ethernet frames from a selected interface.
        ///
        /// The native operation may require raw-packet privileges.
        FRAME_RECEIVE = 1 << 6,
        /// Transmit raw Ethernet frames through a selected interface.
        ///
        /// The native operation may require raw-packet privileges.
        FRAME_TRANSMIT = 1 << 7,
    }
}

additions! {
    /// Explicitly opt-in alternatives, kept separate from native support.
    ///
    /// Link currently declares no alternatives; discovery never enables one.
    ///
    /// ```compile_fail
    /// use link_lattice_model::{Addition, Capability};
    /// let _ = Capability::MAC_READ.require(Addition::empty());
    /// ```
    pub Addition: u32 {}
}

/// A native Link requirement that the selected backend does not implement.
pub type UnsupportedCapability = cap_potentia_core::Unsupported<Capability>;

impl Capability {
    /// Requires every requested capability, reporting the missing set on error.
    #[inline]
    pub fn require(self, requested: Self) -> Result<(), UnsupportedCapability> {
        CapabilitySet::require(self, requested)
    }
}

#[cfg(test)]
mod capability_tests {
    use super::*;

    #[test]
    fn default_provider_does_not_advertise_alternatives() {
        struct NativeOnly;
        impl AdditionProvider for NativeOnly {
            type Set = Addition;
        }
        assert!(NativeOnly.additions().is_empty());
        assert_eq!(NativeOnly.additions(), Addition::empty());
        assert_eq!(Addition::ALL, Addition::empty());
        assert!(Addition::from_bits(1).is_none());
        assert!(NativeOnly.require_additions(Addition::empty()).is_ok());
    }

    #[test]
    fn requirement_reports_only_missing_flags() {
        let available = Capability::MAC_READ;
        let requested = available.union(Capability::MTU_READ);
        let error = available.require(requested).unwrap_err();
        assert_eq!(error.requested(), requested);
        assert_eq!(error.available(), available);
        assert_eq!(error.missing(), Capability::MTU_READ);
        assert!(available.require(available).is_ok());
        assert!(available.require(Capability::empty()).is_ok());
    }

    #[test]
    fn native_capabilities_are_independent() {
        let flags = [
            Capability::MAC_READ,
            Capability::MAC_MUTATION,
            Capability::MAC_PERSISTENT_CONFIGURATION,
            Capability::MTU_READ,
            Capability::MTU_MUTATION,
            Capability::ADMIN_STATE,
            Capability::FRAME_RECEIVE,
            Capability::FRAME_TRANSMIT,
        ];
        for (i, flag) in flags.iter().enumerate() {
            assert!(!Capability::empty().contains(*flag));
            for (j, other) in flags.iter().enumerate() {
                assert_eq!(flag.contains(*other), i == j);
            }
        }
        assert_eq!(Capability::ALL.bits(), 0b1111_1111);
        assert!(Capability::from_bits(1 << 6).is_none());
        assert_eq!(Capability::named("MTU_READ"), Some(Capability::MTU_READ));
        let combined = Capability::MAC_READ.union(Capability::MTU_READ);
        assert!(combined.contains(Capability::MAC_READ));
        assert!(combined.contains(Capability::MTU_READ));
        assert!(!combined.contains(Capability::MAC_MUTATION));
    }
}
