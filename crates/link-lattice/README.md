# Link Lattice

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/link-lattice.svg)](https://crates.io/crates/link-lattice)
[![Downloads](https://img.shields.io/crates/d/link-lattice.svg)](https://crates.io/crates/link-lattice)
[![docs.rs](https://docs.rs/link-lattice/badge.svg)](https://docs.rs/link-lattice/latest/link_lattice/)
[![MSRV 1.100](https://img.shields.io/badge/MSRV-1.100-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/Cargo.toml)
[![MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/F000NKKK/link-lattice/blob/main/LICENSE)

[Repository](https://github.com/F000NKKK/link-lattice) · [Architecture](https://github.com/F000NKKK/link-lattice/blob/main/ARCHITECTURE.md) · [Changelog](https://github.com/F000NKKK/link-lattice/blob/main/CHANGELOG.md)

Borrow Ethernet II, VLAN and ARP directly from caller-owned bytes. The default
feature set does not select a native backend or start an executor.

## Installation

For the 0.3.0 release, add this dependency:

```toml
[dependencies]
link-lattice = "0.3.0"
```

## Quick start

The example encodes one VLAN tag, then decodes it without copying its payload:

```rust
use link_lattice::{
    ethernet::{EtherType, EthernetFrameRef, VlanTag, encode_header},
    model::MacAddress,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = MacAddress::new([2, 0, 0, 0, 0, 1]);
    let destination = MacAddress::new([2, 0, 0, 0, 0, 2]);
    let tag = VlanTag::new(EtherType::VLAN, 42).expect("known VLAN TPID");
    let mut buffer = [0; 22];
    let payload = encode_header(&mut buffer, destination, source, &[tag], EtherType::IPV4)?;
    payload.copy_from_slice(&[0x45, 0, 0, 4]);

    let frame = EthernetFrameRef::parse(&buffer)?;
    let inner = frame.encapsulated_bounded(1)?;
    assert_eq!(frame.source(), source);
    assert_eq!(inner.ether_type(), EtherType::IPV4);
    assert_eq!(inner.tags().next().unwrap().id(), 42);
    assert!(std::ptr::eq(inner.payload(), &buffer[18..]));
    Ok(())
}
```

The payload is illustrative; Link does not validate IP packets or check the
Ethernet FCS. Supply frame bytes without the preamble or FCS.

## ARP with a VLAN budget

In Link 0.3, use `parse_arp_bounded` to read or `parse_arp_mut_bounded` to
edit ARP in the original frame. A budget of zero accepts untagged ARP only;
two allows QinQ. `BoundedArpFrameError::TagLimit` leaves mutable input unchanged.

The [bounded ARP example](examples/bounded_arp.rs) uses a local buffer and
does not send packets. From the repository, run
`cargo run -p link-lattice --example bounded_arp`.

## Native interface control

Opt into `linux`, `macos` or `windows` to expose the matching native backend.
Use `link_lattice::platform::LinkControl` for operations on an existing
interface. Capabilities describe implemented operations, not device support
or permissions. Packet I/O and interface creation remain the caller's
responsibility.

## Architecture and ownership

Core defines fundamental address types; Model exposes protocol-facing types; Platform defines native interface contracts independently of Model. Ethernet and ARP implement wire codecs, while optional native providers implement Platform contracts.

## License

MPL-2.0.
