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

/// A requested native capability is not implemented by the selected backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsupportedCapability {
    requested: Capability,
    available: Capability,
}

impl UnsupportedCapability {
    /// Returns the full requested capability set.
    pub const fn requested(self) -> Capability {
        self.requested
    }

    /// Returns the available capability set at the time of the check.
    pub const fn available(self) -> Capability {
        self.available
    }

    /// Returns only the requested capabilities that were missing.
    pub const fn missing(self) -> Capability {
        Capability(self.requested.0 & !self.available.0)
    }
}

impl core::fmt::Display for UnsupportedCapability {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "unsupported native link capabilities: {:#x}",
            self.missing().0
        )
    }
}

impl core::error::Error for UnsupportedCapability {}

impl Capability {
    /// Requires every requested capability, reporting the missing set on error.
    pub const fn require(self, requested: Self) -> Result<(), UnsupportedCapability> {
        if self.contains(requested) {
            Ok(())
        } else {
            Err(UnsupportedCapability {
                requested,
                available: self,
            })
        }
    }
}

/// Reports native capabilities without implying authorization or device support.
pub trait CapabilityProvider {
    /// Returns the currently available native capabilities.
    fn capabilities(&self) -> Capability;

    /// Requires every requested capability before attempting a native operation.
    fn require(&self, requested: Capability) -> Result<(), UnsupportedCapability> {
        self.capabilities().require(requested)
    }

    /// Checks whether every requested capability is available.
    fn supports(&self, requested: Capability) -> bool {
        self.capabilities().contains(requested)
    }
}

/// Explicitly opt-in alternatives with weaker guarantees than native capabilities.
///
/// No alternatives are currently implemented. This set is deliberately
/// independent of Capability; discovering an addition never activates it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Addition(u32);

impl Addition {
    /// No available alternatives.
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Whether every requested alternative is available.
    pub const fn contains(self, requested: Self) -> bool {
        self.0 & requested.0 == requested.0
    }

    /// Whether no alternatives are available.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// Discovers explicitly opt-in alternatives without activating them.
pub trait AdditionProvider {
    /// Returns implemented alternatives, or none by default.
    fn additions(&self) -> Addition {
        Addition::empty()
    }
}

#[cfg(test)]
mod capability_tests {
    use super::*;

    #[test]
    fn default_provider_does_not_advertise_alternatives() {
        struct NativeOnly;
        impl AdditionProvider for NativeOnly {}
        assert!(NativeOnly.additions().is_empty());
        assert_eq!(NativeOnly.additions(), Addition::empty());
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
