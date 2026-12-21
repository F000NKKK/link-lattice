# Link Lattice Core

Fundamental link-layer address types without protocol or platform dependencies.

## Quick start

```rust
use link_lattice_core::MacAddress;

let address = MacAddress::new([2, 0, 0, 0, 0, 1]);
assert!(address.is_interface_address());
assert_eq!(MacAddress::from_slice(&address.octets()), Some(address));
```

Decoding accepts exactly six octets without allocating. Interface-address validation is separate from decoding.

License: MPL-2.0.
