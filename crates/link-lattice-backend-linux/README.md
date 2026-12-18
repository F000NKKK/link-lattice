# link-lattice-backend-linux

Linux interface control through rtnetlink. A `RouteSocket` stays bound to its original network namespace.

## Installation

```toml
[dependencies]
link-lattice-backend-linux = "0.1.0"
```

## Quick start

This backend is target-specific. Applications can select it through the Link facade instead.

```rust
use link_lattice_backend_linux::link_config_message;

// Build one request, without opening a socket or changing the system.
let message = link_config_message(7, Some(1500), Some(true));
assert_eq!(message.header.index, 7);
```

## Scope

`RouteSocket` controls existing interfaces by index; direct queries may also use a name. MAC, MTU and administrative changes require permission. Carrier is distinct from administrative state. A combined kernel request may partially apply; read back state before retrying. Packet I/O is outside this crate.

## License

MPL-2.0.
