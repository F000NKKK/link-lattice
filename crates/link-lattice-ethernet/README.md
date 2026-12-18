# link-lattice-ethernet

Allocation-free Ethernet II headers and VLAN/QinQ views over caller-owned bytes.

## Installation

```toml
[dependencies]
link-lattice-ethernet = "0.1.0"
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

## License

MPL-2.0.
