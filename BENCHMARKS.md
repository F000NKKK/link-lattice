# Link Lattice benchmark baselines

## Hot Ethernet decoding

Reference revision: [08db918](https://github.com/F000NKKK/link-lattice/commit/08db9180ef835e510dfedde619680d73ece36b27).

```sh
cargo run --release -p link-lattice-ethernet --example throughput
```

Linux x86_64, AMD EPYC 9V74, Rust 1.100.0. Median of five process runs;
100,000 warm-up iterations and 10,000,000 measured iterations per scenario.

| Frame bytes | Untagged, ns/frame | Double VLAN, ns/frame |
| ---: | ---: | ---: |
| 64 | 14.07 | 14.73 |
| 1,514 | 13.91 | 14.85 |
| 9,014 | 13.90 | 14.69 |

Each scenario reuses one frame. It measures header decoding, MAC and EtherType
access, VLAN traversal and creation of a borrowed payload view, not scanning the
payload bytes or receiving traffic from a device. These are reference
measurements, not CI pass/fail thresholds.

The `working_set` example instead walks consecutive frames in a larger working
set. The standalone `benchmarks/comparison` workspace compares untagged
headers, without the additional encapsulation traversal above. Neither result
should be substituted for an end-to-end wire throughput measurement.

## Cross-crate header comparison

```sh
cargo run --release --locked --manifest-path benchmarks/comparison/Cargo.toml
```

All three implementations verify the expected fixture fields before timing.
The benchmark compares access to the MAC addresses, EtherType and payload view
of an untagged frame, without reading its payload or checking an FCS. It does
not assert that the libraries reject the same malformed inputs. Link preserves
its Ethernet II type validation.

Same Rust and CPU as above; one pinned logical CPU, nine runs per revision
with the run order rotated. Median Link time in ns/frame:

| Revision | 64 B | 1,514 B | 9,014 B |
| --- | ---: | ---: | ---: |
| 5c86ea2 (before Ethernet inlining) | 4.09 | 4.02 | 4.12 |
| 077318b (Ethernet inlining) | 2.61 | 2.67 | 2.63 |
| 1027fbf (also inline MAC operations) | 2.68 | 2.60 | 2.67 |

On the 1027fbf runs, etherparse 0.19.1 gave 2.57 / 2.60 / 2.56 and
pnet_packet 0.35.0 gave 2.64 / 2.59 / 2.69 ns/frame, respectively.

## Repeated owner views

```sh
cargo run --release -p link-lattice-ethernet --example owned_views
```

This compares reading from one cached validated borrow with obtaining a fresh
shared or mutable view per iteration of the same stable array owner. A cached
borrow removes repeated validation within that borrow; it does not certify
what an arbitrary owner may expose on a later call.
