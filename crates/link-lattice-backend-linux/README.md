# link-lattice-backend-linux

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/link-lattice-backend-linux.svg)](https://crates.io/crates/link-lattice-backend-linux)
[![Downloads](https://img.shields.io/crates/d/link-lattice-backend-linux.svg)](https://crates.io/crates/link-lattice-backend-linux)
[![docs.rs](https://docs.rs/link-lattice-backend-linux/badge.svg)](https://docs.rs/link-lattice-backend-linux/latest/link_lattice_backend_linux/)
[![MSRV 1.100](https://img.shields.io/badge/MSRV-1.100-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/Cargo.toml)
[![MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/LICENSE)

[Repository](https://github.com/F000NKKK/link-lattice) · [Architecture](https://github.com/F000NKKK/link-lattice/blob/main/ARCHITECTURE.md) · [Changelog](https://github.com/F000NKKK/link-lattice/blob/main/CHANGELOG.md)

Linux interface control through rtnetlink. A `RouteSocket` stays bound to its original network namespace.

## Installation

```toml
[dependencies]
link-lattice-backend-linux = "0.3.0"
```

## Quick start

This backend is target-specific. Applications can select it through the Link facade instead.

```rust
use link_lattice_backend_linux::link_config_message;

// Build one request, without opening a socket or changing the system.
let message = link_config_message(7, Some(1500), Some(true));
assert_eq!(message.header.index, 7);
```

## Scope

`RouteSocket` controls existing interfaces by index; direct queries may also use a name. MAC, MTU and administrative changes require permission. Carrier is distinct from administrative state. A combined kernel request may partially apply; read back state before retrying. Packet I/O is outside this crate.

## Architecture and ownership

The native provider implements Platform contracts independently of protocol models and codecs. Interface address validation uses the shared Core type.

## License

MPL-2.0.
