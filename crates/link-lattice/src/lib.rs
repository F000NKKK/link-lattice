//! Link-layer facade.
#![forbid(unsafe_code)]

pub use link_lattice_arp as arp;
pub use link_lattice_ethernet as ethernet;
pub use link_lattice_model as model;

#[cfg(all(target_os = "macos", feature = "macos"))]
pub use link_lattice_backend_darwin as native;
#[cfg(all(target_os = "linux", feature = "linux"))]
pub use link_lattice_backend_linux as native;
#[cfg(all(windows, feature = "windows"))]
pub use link_lattice_backend_windows as native;

pub use model::{Capability, CapabilityProvider};

/// Reports capabilities of the selected native backend.
/// Returns an empty set when no matching native backend is enabled.
pub fn capabilities() -> Capability {
    #[cfg(any(
        all(target_os = "linux", feature = "linux"),
        all(target_os = "macos", feature = "macos"),
        all(windows, feature = "windows"),
    ))]
    {
        native::NativeCapabilities.capabilities()
    }
    #[cfg(not(any(
        all(target_os = "linux", feature = "linux"),
        all(target_os = "macos", feature = "macos"),
        all(windows, feature = "windows"),
    )))]
    {
        Capability::empty()
    }
}

/// Checks whether the selected backend implements every requested capability.
pub fn supports(requested: Capability) -> bool {
    capabilities().contains(requested)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facade_reports_selected_backend() {
        #[cfg(any(
            all(target_os = "linux", feature = "linux"),
            all(target_os = "macos", feature = "macos"),
            all(windows, feature = "windows"),
        ))]
        assert_eq!(capabilities(), native::NativeCapabilities.capabilities());
        #[cfg(not(any(
            all(target_os = "linux", feature = "linux"),
            all(target_os = "macos", feature = "macos"),
            all(windows, feature = "windows"),
        )))]
        assert_eq!(capabilities(), Capability::empty());
        assert_eq!(
            supports(Capability::MAC_READ),
            capabilities().contains(Capability::MAC_READ)
        );
    }
}
