# link-lattice-ethernet

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/link-lattice-ethernet.svg)](https://crates.io/crates/link-lattice-ethernet)
[![Downloads](https://img.shields.io/crates/d/link-lattice-ethernet.svg)](https://crates.io/crates/link-lattice-ethernet)
[![docs.rs](https://docs.rs/link-lattice-ethernet/badge.svg)](https://docs.rs/link-lattice-ethernet/latest/link_lattice_ethernet/)
[![MSRV 1.100](https://img.shields.io/badge/MSRV-1.100-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/Cargo.toml)
[![MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/LICENSE)

[Repository](https://github.com/F000NKKK/link-lattice) · [Architecture](https://github.com/F000NKKK/link-lattice/blob/main/ARCHITECTURE.md) · [Changelog](https://github.com/F000NKKK/link-lattice/blob/main/CHANGELOG.md)

Allocation-free Ethernet II headers and VLAN/QinQ views over caller-owned bytes.

## Installation

```toml
[dependencies]
link-lattice-ethernet = "0.2.0"
```

## Quick start

```rust
use link_lattice_ethernet::{EtherType, EthernetFrameRef};

let mut bytes = [0; 18];
bytes[12..14].copy_from_slice(&0x8100u16.to_be_bytes());
bytes[14..16].copy_from_slice(&42u16.to_be_bytes());
bytes[16..18].copy_from_slice(&0x0800u16.to_be_bytes());

let frame = EthernetFrameRef::parse(&bytes)?;
let inner = frame.encapsulated_bounded(1)?;
assert_eq!(inner.ether_type(), EtherType::IPV4);
assert_eq!(inner.tags().next().unwrap().id(), 42);
assert!(std::ptr::eq(inner.payload(), &bytes[18..]));
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Scope

For owned storage use `EthernetFrame::from_owner`. Each view validates its current slice. Input excludes preamble and FCS; padding and inner protocol bytes are not interpreted.

## Architecture and ownership

Borrowed views avoid heap allocation and payload copies. Owning views retain caller storage, including pool-backed owners; validation is performed against the current slice. Bounded VLAN traversal limits tag processing.

## License

MPL-2.0.
