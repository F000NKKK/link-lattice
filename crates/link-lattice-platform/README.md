# link-lattice-platform

Shared contracts for controlling an existing interface. Capabilities use Cap
Potentia; MAC addresses come from Link Model. No device creation, packet
sockets, executor, or backend selection live here.

```rust
use link_lattice_platform::{Capability, LinkControl};

fn report<B: LinkControl>(backend: &mut B, interface: &B::Interface) -> std::io::Result<u32> {
    if !backend.supports(Capability::MTU_READ) {
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    backend.mtu(interface)
}
```
