# link-lattice-platform

Shared contracts for controlling an existing interface. Capabilities use Cap
Potentia; MAC addresses come from Link Model. No device creation, packet
sockets, executor, or backend selection live here.

## Installation

```toml
[dependencies]
link-lattice-platform = "0.1.0"
```

## Quick start

```rust
use link_lattice_platform::{Capability, LinkControl};

fn report<B: LinkControl>(backend: &mut B, interface: &B::Interface) -> std::io::Result<u32> {
    if !backend.supports(Capability::MTU_READ) {
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    backend.mtu(interface)
}
```

## Scope

An advertised operation does not guarantee current device support or authorization.
Unknown carrier state is `Ok(None)`; a backend with no mechanism returns
`Unsupported`. Changing and activating a MAC address stay native operations.

## License

MPL-2.0.
