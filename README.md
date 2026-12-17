<div align="center">

<a id="top"></a>

# 🔗 Link Lattice

### Typed Ethernet frames and native link-layer contracts

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2024-orange.svg)](Cargo.toml)

🇺🇸 **English** | 🇷🇺 [Русский](README.ru.md)

[Architecture](ARCHITECTURE.md) • [Source](crates/) • [Development](#-development)

</div>

---

## 📖 Overview

Typed link-layer protocols and replaceable frame I/O backends.

| Capability | Current scope |
|---|---|
| MAC addresses | Canonical typed model |
| Ethernet II | Borrowed, mutable and owned frame views |
| VLAN / QinQ | Borrowed stacked-tag traversal and in-place header encoding |
| ARP | Borrowed and mutable Ethernet/IPv4 packet views; in-place encoding |
| Native MAC management | Linux, Darwin and Windows providers |
| Native frame I/O | Nonblocking Linux AF_PACKET send/receive with caller-owned buffers |

The standalone Ethernet codec still has no external dependencies. Native support uses the typed sets and provider contracts of Cap Potentia Core 0.1.0; this does not imply permissions or device readiness. Windows stages the driver property and explicitly restarts/verifies the adapter. Linux raw frame I/O uses a nonblocking AF_PACKET socket and requires CAP_NET_RAW. Darwin and Windows raw frame I/O remain planned. Privileged packet round-trip validation runs against a disposable Linux interface in CI.

## 🧩 Architecture

Model and Ethernet codec are independent of platform-specific providers. The facade composes these layers without requiring an executor.

## 🎓 Usage

Use `link_lattice::ethernet::EthernetFrameRef::parse(&bytes)` to validate a frame, then `encapsulated()` to inspect inner EtherType, VLAN tags and the borrowed payload.
`EthernetFrame::from_owner(owner)` retains arbitrary byte storage without
converting it to a vector. `view()` and `view_mut()` borrow it, while
`destination_bytes()` and `source_bytes()` borrow the original MAC fields.

Use `link_lattice::arp::ArpPacketRef::parse(&payload)` to inspect an ARP packet,
`ArpPacketMut::parse(&mut payload)` to update its address fields in place, or
`encode_packet()` to serialize into caller-owned storage. The facade's
`link_lattice::parse_arp(&frame)` also decodes ARP through Ethernet/VLAN frames.

With the Linux feature enabled, `native::FrameSocket::open("eth0")` opens a
nonblocking raw packet socket. `open_protocol("eth0", 0x0800)` lets the kernel
filter received frames by EtherType. `try_send(&frame)` transmits from a
borrowed buffer and `try_receive(&mut buffer)` fills caller-owned storage;
inspect the returned `truncated` flag before parsing a received frame.

Provider implementations now declare `type Set = Capability` using the shared
Cap Potentia trait. `Capability::require` retains its typed error and is no longer
a const operation.

## 🛠️ Development

```sh
cargo check --workspace
cargo test --workspace
```

See the architecture and repository CI for the supported feature matrix, including fuzzing of Ethernet/VLAN and ARP decoders.
