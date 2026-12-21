# link-lattice-backend-windows

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/link-lattice-backend-windows.svg)](https://crates.io/crates/link-lattice-backend-windows)
[![Downloads](https://img.shields.io/crates/d/link-lattice-backend-windows.svg)](https://crates.io/crates/link-lattice-backend-windows)
[![docs.rs](https://docs.rs/link-lattice-backend-windows/badge.svg)](https://docs.rs/link-lattice-backend-windows/latest/link_lattice_backend_windows/)
[![MSRV 1.100](https://img.shields.io/badge/MSRV-1.100-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/Cargo.toml)
[![MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/LICENSE)

[Repository](https://github.com/F000NKKK/link-lattice) · [Architecture](https://github.com/F000NKKK/link-lattice/blob/main/ARCHITECTURE.md) · [Changelog](https://github.com/F000NKKK/link-lattice/blob/main/CHANGELOG.md)

Windows link control for existing adapters, addressed by interface LUID.

## Installation

```toml
[dependencies]
link-lattice-backend-windows = "0.2.0"
```

## Quick start

This backend is target-specific. Applications can select it through the Link facade instead.

```rust
use link_lattice_backend_windows::mtu;

// The caller supplies a LUID belonging to an existing adapter.
fn observed_mtu(luid: u64) -> std::io::Result<u32> {
    mtu(luid)
}
```

## Scope

MTU writes can partially apply across IP address families. MAC changes stage a persistent driver property when supported; activation uses an explicit restart and verification. Do not treat successful staging as a change to the live address. Packet I/O is outside this crate.

## Architecture and ownership

The native provider implements Platform contracts independently of protocol models and codecs. Adapter configuration is separate from packet processing.

## License

MPL-2.0.
