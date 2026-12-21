# link-lattice-arp

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/link-lattice-arp.svg)](https://crates.io/crates/link-lattice-arp)
[![Downloads](https://img.shields.io/crates/d/link-lattice-arp.svg)](https://crates.io/crates/link-lattice-arp)
[![docs.rs](https://docs.rs/link-lattice-arp/badge.svg)](https://docs.rs/link-lattice-arp/latest/link_lattice_arp/)
[![MSRV 1.100](https://img.shields.io/badge/MSRV-1.100-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/Cargo.toml)
[![MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/LICENSE)

[Repository](https://github.com/F000NKKK/link-lattice) · [Architecture](https://github.com/F000NKKK/link-lattice/blob/main/ARCHITECTURE.md) · [Changelog](https://github.com/F000NKKK/link-lattice/blob/main/CHANGELOG.md)

Allocation-free ARP wire codec for Ethernet/IPv4, including mutable and owning views.

## Installation

```toml
[dependencies]
link-lattice-arp = "0.3.0"
```

## Quick start

```rust
use link_lattice_arp::{ArpPacketMut, ArpPacketRef, Operation, PACKET_LEN};

let mut bytes = [0; PACKET_LEN + 4];
bytes[..8].copy_from_slice(&[0, 1, 8, 0, 6, 4, 0, 1]);
ArpPacketMut::parse(&mut bytes)?.set_target_ip([192, 0, 2, 1]);
let packet = ArpPacketRef::parse(&bytes)?;
assert_eq!(packet.operation(), Operation::REQUEST);
assert_eq!(packet.target_ip_bytes(), &[192, 0, 2, 1]);
assert!(std::ptr::eq(packet.padding(), &bytes[PACKET_LEN..]));
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Scope

`encode_packet` writes into caller storage. `ArpPacket::from_owner` retains the owner; `into_owner` returns it. This crate does not resolve neighbors, manage a cache or send replies.

## Architecture and ownership

Borrowed and mutable views operate on the original packet bytes. Owning views preserve caller storage and padding; rejected input can be recovered without replacing the owner.

## License

MPL-2.0.
