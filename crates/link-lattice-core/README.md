# link-lattice-core

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/link-lattice-core.svg)](https://crates.io/crates/link-lattice-core)
[![Downloads](https://img.shields.io/crates/d/link-lattice-core.svg)](https://crates.io/crates/link-lattice-core)
[![docs.rs](https://docs.rs/link-lattice-core/badge.svg)](https://docs.rs/link-lattice-core/latest/link_lattice_core/)
[![MSRV 1.100](https://img.shields.io/badge/MSRV-1.100-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/Cargo.toml)
[![MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/LICENSE)

[Repository](https://github.com/F000NKKK/link-lattice) · [Architecture](https://github.com/F000NKKK/link-lattice/blob/main/ARCHITECTURE.md) · [Changelog](https://github.com/F000NKKK/link-lattice/blob/main/CHANGELOG.md)

Fundamental link-layer address types without protocol or platform dependencies.

## Installation

```toml
[dependencies]
link-lattice-core = "0.2.0"
```

## Quick start

```rust
use link_lattice_core::MacAddress;

let address = MacAddress::new([2, 0, 0, 0, 0, 1]);
assert!(address.is_interface_address());
assert_eq!(MacAddress::from_slice(&address.octets()), Some(address));
```

Decoding accepts exactly six octets without allocating. Interface-address validation is separate from decoding.

## Scope

Core has no protocol-model or native-provider dependency. `MacAddress` stores six octets in transmission order; decoding accepts broadcast and multicast values, while interface validation requires nonzero unicast.

## License

MPL-2.0.
