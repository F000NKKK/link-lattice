# link-lattice-backend-windows

Windows link control for existing adapters, addressed by interface LUID.

## Installation

```toml
[dependencies]
link-lattice-backend-windows = "0.1.0"
```

## Quick start

This backend is target-specific. Applications can select it through the Link facade instead.

```rust
use link_lattice_backend_windows::mtu;

// The caller supplies a LUID belonging to an existing adapter.
fn observed_mtu(luid: u64) -> std::io::Result<u32> {
    mtu(luid)
}
```

## Scope

MTU writes can partially apply across IP address families. MAC changes stage a persistent driver property when supported; activation uses an explicit restart and verification. Do not treat successful staging as a change to the live address. Packet I/O is outside this crate.

## License

MPL-2.0.
