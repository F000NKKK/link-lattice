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

Typed link-layer protocols and replaceable native link-control providers.

| Capability | Current scope |
|---|---|
| MAC addresses | Canonical typed model |
| Ethernet II | Borrowed, mutable and owned frame views |
| VLAN / QinQ | Borrowed stacked-tag traversal and in-place header encoding |
| ARP | Borrowed, mutable and owned Ethernet/IPv4 packet views; in-place encoding |
| Native link control | MAC, MTU and administrative state on Linux, Darwin and Windows; carrier observation on Linux and Windows |

The standalone Ethernet codec still has no external dependencies. Native support uses the typed sets and provider contracts of Cap Potentia Core 0.1.0; this does not imply permissions or device readiness. Windows stages the driver property and explicitly restarts/verifies the adapter. Linux exposes synchronous rtnetlink control; `RouteSocket::mtu`, `admin_up`, `carrier_up`, `set_mtu`, `set_mac_address` and `set_admin_up` observe or verify effective interface state. Linux reports carrier separately through `IFLA_CARRIER`, while Windows reads IP Helper `MediaConnectState`; `None` means the kernel, operating system or driver did not provide a known state. These are control-plane operations, not packet I/O. Frame I/O is outside Link: [Tunnel Lattice](https://github.com/F000NKKK/tunnel-lattice) owns TUN/TAP packet and frame transmission.

## 🧩 Architecture

Model and Ethernet codec are independent of platform-specific providers. The facade composes these layers without requiring an executor.

The shared `link_lattice::platform::LinkControl` contract exposes MAC reads, MTU, administrative state and carrier observation. Native capabilities use Cap Potentia. Direct users of the old `link_lattice_model::Capability` import it from `link_lattice_platform`; the facade still exports it.

## 🎓 Usage

[Quick start: encode and borrow a VLAN frame](crates/link-lattice/README.md#quick-start).

Use `link_lattice::ethernet::EthernetFrameRef::parse(&bytes)` to validate a frame, then `encapsulated()` to inspect inner EtherType, VLAN tags and the borrowed payload.
`EthernetFrame::from_owner(owner)` retains arbitrary byte storage without
converting it to a vector. `view()` and `view_mut()` borrow it, while
`destination_bytes()` and `source_bytes()` borrow the original MAC fields.

Use `link_lattice::arp::ArpPacketRef::parse(&payload)` to inspect an ARP packet,
`ArpPacketMut::parse(&mut payload)` to update its address fields in place, or
`encode_packet()` to serialize into caller-owned storage.
`ArpPacket::from_owner(owner)` retains the original byte owner and its padding;
`view()` and `view_mut()` validate the current borrowed slice, and `into_owner()`
returns the same owner. The facade's
`link_lattice::parse_arp(&frame)` also decodes ARP through Ethernet/VLAN frames.
`EthernetFrameMut::encapsulated_mut()` validates stacked tags and permits
in-place TCI and inner-payload mutation; `encapsulated_mut_bounded()` enforces a
caller-defined tag limit. `link_lattice::parse_arp_mut(&mut frame)` edits ARP
inside Ethernet/VLAN/QinQ without moving the original packet.

Pass Ethernet frame bytes or their original owner from a Tunnel TAP device
to Link's codecs. Link does not open packet sockets or send frames.

Provider implementations now declare `type Set = Capability` using the shared
Cap Potentia trait. `Capability::require` retains its typed error and is no longer
a const operation.

## 🛠️ Development

```sh
cargo check --workspace
cargo test --workspace
```

See the architecture and repository CI for the supported feature matrix, including fuzzing of Ethernet/VLAN and ARP decoders.
