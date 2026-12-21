# link-lattice-model

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/link-lattice-model.svg)](https://crates.io/crates/link-lattice-model)
[![Downloads](https://img.shields.io/crates/d/link-lattice-model.svg)](https://crates.io/crates/link-lattice-model)
[![docs.rs](https://docs.rs/link-lattice-model/badge.svg)](https://docs.rs/link-lattice-model/latest/link_lattice_model/)
[![MSRV 1.100](https://img.shields.io/badge/MSRV-1.100-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/Cargo.toml)
[![MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/LICENSE)

[Repository](https://github.com/F000NKKK/link-lattice) · [Architecture](https://github.com/F000NKKK/link-lattice/blob/main/ARCHITECTURE.md) · [Changelog](https://github.com/F000NKKK/link-lattice/blob/main/CHANGELOG.md)

Protocol-facing MAC-address re-export. No OS, runtime or capability dependency.

## Installation

```toml
[dependencies]
link-lattice-model = "0.3.0"
```

## Quick start

```rust
use link_lattice_model::MacAddress;

let mac = MacAddress::new([2, 0, 0, 0, 0, 1]);
assert!(mac.is_interface_address());
assert_eq!(mac.octets(), [2, 0, 0, 0, 0, 1]);
assert!(!MacAddress::new([255; 6]).is_interface_address());
```

## Scope

Addresses can represent multicast, broadcast or zero values. Only use the interface-address predicate when choosing a configurable unicast address.

## Architecture and ownership

Model re-exports the canonical `MacAddress` from Link Core; it does not define a second address type. Platform contracts do not depend on Model.

## License

MPL-2.0.
