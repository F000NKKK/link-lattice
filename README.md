<div align="center">

<a id="top"></a>

# 🔗 Link Lattice

### Typed Ethernet frames and native link-layer contracts

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/link-lattice.svg)](https://crates.io/crates/link-lattice)
[![Downloads](https://img.shields.io/crates/d/link-lattice.svg)](https://crates.io/crates/link-lattice)
[![docs.rs](https://docs.rs/link-lattice/badge.svg)](https://docs.rs/link-lattice/latest/link_lattice/)
[![MSRV 1.100](https://img.shields.io/badge/MSRV-1.100-blue.svg)](Cargo.toml)
[![MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)

🇺🇸 **English** | 🇷🇺 [Русский](README.ru.md)

[Architecture](ARCHITECTURE.md) • [Benchmarks](BENCHMARKS.md) • [Changelog](CHANGELOG.md) • [Crates](crates/) • [Release checklist](CONTRIBUTING.md#release-verification)

</div>

---

## 📖 Overview

Link Lattice provides link-layer codecs and typed control of existing
interfaces. The codecs open no sockets and start no runtime.
[Tunnel Lattice](https://github.com/F000NKKK/tunnel-lattice) owns TUN/TAP packet
I/O. [Net Lattice](https://github.com/F000NKKK/net-lattice) owns interface
inventory, IP addresses and routes.

## 🌟 Key features

- Ethernet II, VLAN and QinQ: borrow payload bytes, cap tag depth, and encode
  headers into caller-owned storage.
- Ethernet/IPv4 ARP: read, encode and edit fields in place.
- `EthernetFrame::from_owner` and `ArpPacket::from_owner` retain the original
  storage owner. A separate integration suite checks Materia and Async Lattice
  0.5 compatibility; the codecs do not require either package.
- `LinkControl` distinguishes administrative state from carrier. Native
  capabilities use Cap Potentia Core 0.1.0 and do not imply authorization.

## 💻 Features and platforms

| Selection | Use | Interface identity | Carrier observation |
| --- | --- | --- | --- |
| No features | Portable codecs, models and contracts; no native backend | Not required | No backend |
| `linux` | Existing-interface control through rtnetlink | Index | When reported by the kernel |
| `macos` | Existing-interface control through Darwin ioctls | Name | Unsupported |
| `windows` | IP Helper and driver configuration | LUID | When reported by the driver |

MTU, MAC and administrative state apply to an existing interface. `LinkControl`
distinguishes unknown carrier (`Ok(None)`) from an unsupported observation
(`Unsupported`). Advertising an operation does not guarantee device support or
permissions. Windows stages persistent MAC configuration separately from
restart and activation.

## 📦 Installation

The examples below target Link Lattice 0.2.0.

Minimum supported Rust: **1.100** (edition 2024). For portable codecs:

```toml
[dependencies]
link-lattice = "0.2.0"
```

For native control, opt into the matching platform. On Linux:

```toml
[dependencies]
link-lattice = { version = "0.2.0", features = ["linux"] }
```

For a multi-platform application, select features in the appropriate Cargo
`target` dependency sections. Registry and docs badges display live data after
publication and indexing.

## 🎓 Quick start

Write a VLAN header in caller-owned storage, read the tag and verify that the
decoded payload still references the original bytes.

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

Input is Ethernet II without the preamble or FCS. The IPv4 bytes are
illustrative: Link does not validate the inner IP packet. For in-place ARP
updates see the [ARP example](crates/link-lattice-arp/README.md#quick-start).
For interface control see the
[portable capability check](crates/link-lattice-platform/README.md#quick-start).

## Project boundaries

Link decodes frames and exposes link attributes. It does not capture or transmit
Ethernet frames, create virtual interfaces, manage neighbor caches or change
routes. Tunnel and Net own those responsibilities. A Materia or Async Lattice
buffer can supply the owner, but neither dependency is required to build Link.

## 🧩 Workspace crates

| Crate | Responsibility |
| --- | --- |
| [link-lattice](crates/link-lattice/README.md) | Public facade and feature selection |
| [link-lattice-core](crates/link-lattice-core/README.md) | Canonical MAC address and fundamental types |
| [link-lattice-model](crates/link-lattice-model/README.md) | Protocol-facing re-export of Core types |
| [link-lattice-ethernet](crates/link-lattice-ethernet/README.md) | Borrowed and owning Ethernet II/VLAN views |
| [link-lattice-arp](crates/link-lattice-arp/README.md) | Ethernet/IPv4 ARP codec |
| [link-lattice-platform](crates/link-lattice-platform/README.md) | LinkControl and Cap Potentia contracts |
| [link-lattice-backend-linux](crates/link-lattice-backend-linux/README.md) | rtnetlink control |
| [link-lattice-backend-darwin](crates/link-lattice-backend-darwin/README.md) | Darwin interface ioctls |
| [link-lattice-backend-windows](crates/link-lattice-backend-windows/README.md) | Windows IP Helper and driver configuration |

## 🧪 Testing

```sh
cargo generate-lockfile
cargo fmt --all --check
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo package --locked --workspace --all-features
python3 scripts/check_packages.py
```

CI covers Linux, macOS, Windows, Miri, fuzzing and packaging. See
[benchmarks](BENCHMARKS.md) for parsing measurements, not wire throughput.

## 📄 License

[MPL-2.0](LICENSE).
