# link-lattice-platform

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/link-lattice-platform.svg)](https://crates.io/crates/link-lattice-platform)
[![Downloads](https://img.shields.io/crates/d/link-lattice-platform.svg)](https://crates.io/crates/link-lattice-platform)
[![docs.rs](https://docs.rs/link-lattice-platform/badge.svg)](https://docs.rs/link-lattice-platform/latest/link_lattice_platform/)
[![MSRV 1.100](https://img.shields.io/badge/MSRV-1.100-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/Cargo.toml)
[![MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/LICENSE)

[Repository](https://github.com/F000NKKK/link-lattice) · [Architecture](https://github.com/F000NKKK/link-lattice/blob/main/ARCHITECTURE.md) · [Changelog](https://github.com/F000NKKK/link-lattice/blob/main/CHANGELOG.md)

Shared contracts for controlling an existing interface. Capabilities use Cap
Potentia; MAC addresses come from Link Core. No device creation, packet
sockets, executor, or backend selection live here.

## Installation

```toml
[dependencies]
link-lattice-platform = "0.2.0"
```

## Quick start

```rust
use link_lattice_platform::{Capability, LinkControl};

fn report<B: LinkControl>(backend: &mut B, interface: &B::Interface) -> std::io::Result<u32> {
    if !backend.supports(Capability::MTU_READ) {
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    backend.mtu(interface)
}
```

## Scope

An advertised operation does not guarantee current device support or authorization.
Unknown carrier state is `Ok(None)`; a backend with no mechanism returns
`Unsupported`. Changing and activating a MAC address stay native operations.

## Architecture and ownership

Platform depends on Core for fundamental addresses and Cap Potentia for capabilities, not on Model or protocol codecs.

## License

MPL-2.0.
