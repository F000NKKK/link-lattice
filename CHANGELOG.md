# Changelog

## [0.3.0] - 2026-12-22

### Added

- Introduce Link Core as the canonical home of fundamental MAC address types.
- Add regression checks for model-independent Platform contracts.

### Changed

- Model re-exports Core address types; Platform and native providers use Core independently of Model.
- Refresh all crate READMEs and workspace documentation.

### Fixed

- Include Core in release publication order and synchronize workspace lockfiles.
- Honor registry Retry-After and support revision-verified publication recovery.

## [0.2.0] - 2026-12-18

### Added

- The facade can parse or edit ARP in place with a caller-defined VLAN tag
  budget. Budget exhaustion is distinct from malformed input and non-ARP
  payloads; the existing unbounded entry points are unchanged.

### Fixed

- Linux link lookups preserve MTU, administrative state and carrier for IPv4/IPv6
  tunnel, SIT, GRE and InfiniBand interfaces with valid native addresses.
  These addresses are not exposed as MAC addresses.

- Linux rejects a zero interface index or an extra link record before the ACK
  for a single-interface request instead of accepting ambiguous link properties.
  Lookups by index also reject a reply that identifies a different interface.

- Linux rejects invalid MAC changes before querying the interface; all verified
  changes validate inputs first and read back the requested attribute.

### Verification

- Added native Linux tests for SIT, IPv4 GRE and IPv6 GRE properties in an
  isolated network namespace, and a read-only Windows loopback check.
- Release verification compares the candidate against `origin/main` after
  preflight and runs the registry Quick Start both without a backend and
  with the host backend before creating the release tag.
- Netlink dependencies remain on Core 0.9 and Route 0.34.

## [0.1.0] - 2026-12-18

### Added

- Public `link-lattice` facade and seven component crates. The default profile
  selects no native backend; `linux`, `macos` and `windows` select only the
  matching provider.
- Canonical `MacAddress` and `EtherType`; borrowed, mutable and owning views for
  Ethernet II, VLAN and stacked VLAN (QinQ), with an optional tag-depth bound.
- Ethernet/IPv4 ARP decoding, encoding and in-place updates. The facade
  locates ARP behind zero or more VLAN tags without copying the payload.
- Native control of existing interfaces through portable `LinkControl` and
  Cap Potentia Core. MAC, MTU and administrative state are distinct from
  carrier observation. Windows separates persistent MAC staging and activation.

### Verification and limits

- Each archive includes its own README and tested Quick Start. Release CI also
  builds an external project from the archives, not from workspace source.
- Published Mem Materia and Async Lattice 0.5.0 are used in a separate
  ownership suite, including Miri and Tree Borrows. They are not Link
  production dependencies.
- No packet sockets, interface creation, neighbor-cache policy or IP routing.
  Darwin does not report carrier. Persistent MAC activation on Windows
  requires a compatible driver and separate validation on a disposable adapter.
- MSRV: Rust 1.100. See [reproducible benchmarks](BENCHMARKS.md) and the
  [preflight and publication order](CONTRIBUTING.md#release-verification).

[0.3.0]: https://github.com/F000NKKK/link-lattice/releases/tag/v.0.3.0
[0.2.0]: https://github.com/F000NKKK/link-lattice/releases/tag/v.0.2.0
[0.1.0]: https://github.com/F000NKKK/link-lattice/releases/tag/v.0.1.0
