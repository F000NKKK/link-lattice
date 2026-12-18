# link-lattice-model

Canonical MAC-address value type. No OS, runtime or capability dependency.

## Installation

```toml
[dependencies]
link-lattice-model = "0.1.0"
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

## License

MPL-2.0.
