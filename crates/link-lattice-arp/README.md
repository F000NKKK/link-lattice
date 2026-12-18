# link-lattice-arp

Allocation-free ARP wire codec for Ethernet/IPv4, including mutable and owning views.

## Installation

```toml
[dependencies]
link-lattice-arp = "0.1.0"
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

## License

MPL-2.0.
