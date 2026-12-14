//! Link-layer facade.
#![forbid(unsafe_code)]

pub use link_lattice_ethernet as ethernet;
pub use link_lattice_model as model;

#[cfg(all(target_os = "linux", feature = "linux"))]
pub use link_lattice_backend_linux as native;
#[cfg(all(target_os = "macos", feature = "macos"))]
pub use link_lattice_backend_darwin as native;
#[cfg(all(windows, feature = "windows"))]
pub use link_lattice_backend_windows as native;
