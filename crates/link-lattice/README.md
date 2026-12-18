# Link Lattice

Borrow Ethernet II, VLAN and ARP directly from caller-owned bytes. The default
feature set does not select a native backend or start an executor.

## Installation

For the 0.1.0 release, add this dependency:

```toml
[dependencies]
link-lattice = "0.1.0"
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

## Native interface control

Opt into `linux`, `macos` or `windows` to expose the matching native backend.
Use `link_lattice::platform::LinkControl` for operations on an existing
interface. Capabilities describe implemented operations, not device support
or permissions. Packet I/O and interface creation remain the caller's
responsibility.

## License

MPL-2.0.
