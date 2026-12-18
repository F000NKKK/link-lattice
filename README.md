<div align="center">

<a id="top"></a>

# 🔗 Link Lattice

### Typed Ethernet frames and native link-layer contracts

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2024-orange.svg)](Cargo.toml)

🇺🇸 **English** | 🇷🇺 [Русский](README.ru.md)

[Architecture](ARCHITECTURE.md) • [Benchmarks](BENCHMARKS.md) • [Changelog](CHANGELOG.md) • [Crates](crates/)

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

## 💻 Supported platforms

| Facade feature | Backend | Carrier observation |
| --- | --- | --- |
| `linux` | Linux, rtnetlink | When reported by the kernel |
| `macos` | Darwin, ioctl | Unsupported |
| `windows` | Windows, IP Helper | When reported by the driver |

No native backend is selected by default. Windows stages persistent MAC
configuration separately from restart and activation.

## 📦 Installation

For the 0.1.0 release. Minimum supported Rust: **1.100**.

```toml
[dependencies]
link-lattice = "0.1.0"
```

## 🎓 Quick start

The [zero-copy VLAN example](crates/link-lattice/README.md#quick-start) is a
runnable doctest. Supply frames without the preamble or FCS. Link does not
validate the IP packet carried inside Ethernet.

## 🧩 Workspace crates

| Crate | Responsibility |
| --- | --- |
| [link-lattice](crates/link-lattice/README.md) | Public facade and feature selection |
| [link-lattice-model](crates/link-lattice-model/README.md) | Canonical MAC address |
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
```

CI covers Linux, macOS, Windows, Miri, fuzzing and packaging. See
[benchmarks](BENCHMARKS.md) for parsing measurements, not wire throughput.

## 📄 License

[MPL-2.0](LICENSE).
