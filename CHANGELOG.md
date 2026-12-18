# Changelog

## Unreleased: 0.1.0

- Adds the Link Lattice facade, canonical MAC addresses, independent
  Ethernet II/VLAN/QinQ and Ethernet/IPv4 ARP codecs, and shared platform
  contracts for Linux, macOS and Windows backends.
- Provides borrowed and mutable views, caller-owned header encoding, optional
  VLAN depth limits and owning views that keep the caller's original storage.
  The codecs do not require a runtime or perform packet I/O.
- Uses Cap Potentia Core for link capabilities. Unknown carrier and lack of
  carrier support are distinct. On Windows, MAC activation is separate from
  staging persistent driver configuration.
- Checks ownership with published Mem Materia and Async Lattice 0.5 in the
  isolated integration workspace. Neither is required by production Link.
- Includes a crate-local README and a tested Quick Start with each package.
  See [Benchmarks](BENCHMARKS.md) for parsing measurements.

See [release verification and package order](CONTRIBUTING.md#release-verification).
