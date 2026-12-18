# link-lattice-backend-darwin

macOS interface control by name, using native ioctls for existing interfaces.

## Installation

```toml
[dependencies]
link-lattice-backend-darwin = "0.1.0"
```

## Quick start

This backend is target-specific. Applications can select it through the Link facade instead.

```rust
use link_lattice_backend_darwin::NativeCapabilities;
use link_lattice_backend_darwin::mtu;

// The example compiles without requiring a device or changing its settings.
fn observed_mtu(name: &str) -> std::io::Result<u32> {
    let _backend = NativeCapabilities;
    mtu(name)
}
```

## Scope

This backend does not advertise carrier observation. Configuring MAC, MTU or administrative state depends on the device and process permissions. It does not create or own a device.

## License

MPL-2.0.
