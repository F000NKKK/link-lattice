//! Canonical link-layer value types.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod mac;
pub use mac::MacAddress;

#[cfg(feature = "capabilities")]
mod capabilities;

#[cfg(feature = "capabilities")]
pub use capabilities::{
    Addition, AdditionProvider, Capability, CapabilityProvider, DescribedSet, UnsupportedCapability,
};
