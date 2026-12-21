# link-lattice-backend-darwin

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/link-lattice-backend-darwin.svg)](https://crates.io/crates/link-lattice-backend-darwin)
[![Downloads](https://img.shields.io/crates/d/link-lattice-backend-darwin.svg)](https://crates.io/crates/link-lattice-backend-darwin)
[![docs.rs](https://docs.rs/link-lattice-backend-darwin/badge.svg)](https://docs.rs/link-lattice-backend-darwin/latest/link_lattice_backend_darwin/)
[![MSRV 1.100](https://img.shields.io/badge/MSRV-1.100-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/Cargo.toml)
[![MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/LICENSE)

[Repository](https://github.com/F000NKKK/link-lattice) · [Architecture](https://github.com/F000NKKK/link-lattice/blob/main/ARCHITECTURE.md) · [Changelog](https://github.com/F000NKKK/link-lattice/blob/main/CHANGELOG.md)

macOS interface control by name, using native ioctls for existing interfaces.

## Installation

```toml
[dependencies]
link-lattice-backend-darwin = "0.3.0"
```

## Quick start

This backend is target-specific. Applications can select it through the Link facade instead.

```rust
use link_lattice_backend_darwin::NativeCapabilities;
use link_lattice_backend_darwin::mtu;

// The example compiles without requiring a device or changing its settings.
fn observed_mtu(name: &str) -> std::io::Result<u32> {
    let _backend = NativeCapabilities;
    mtu(name)
}
```

## Scope

This backend does not advertise carrier observation. Configuring MAC, MTU or administrative state depends on the device and process permissions. It does not create or own a device.

## Architecture and ownership

The native provider implements Platform contracts without depending on protocol models or codecs. Select it only on the supported target.

## License

MPL-2.0.
