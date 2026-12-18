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

Current runs also include a single 802.1Q tag (`single-tagged`). Its cost
catches regressions that a two-tag-only comparison can miss. The reference
revision above predates this scenario and has no comparable single-tag result.

The `working_set` example instead walks consecutive frames in a larger working
set. The standalone `benchmarks/comparison` workspace measures untagged
headers by default and has separate VLAN traversal modes. Neither result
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

## Release-candidate recheck (codec at 8ea5d2e)

Linux x86_64, AMD EPYC 9V74, Rust 1.100.0, one pinned logical CPU.
The comparison ran twice in each of the six possible library orders, so
each library occupied each position four times. To reproduce, pin to an
available CPU (2 in this run):

```sh
cargo build --release --locked --manifest-path benchmarks/comparison/Cargo.toml
for round in 1 2; do
  for order in 0 1 2 3 4 5; do
    taskset -c 2 benchmarks/comparison/target/release/link-lattice-comparison "$order"
  done
done
```

Median ns/frame (observed min–max across the 12 process runs):

| Frame bytes | Link Lattice | etherparse 0.19.1 | pnet_packet 0.35.0 |
| ---: | ---: | ---: | ---: |
| 64 | 2.585 (2.54–3.02) | 2.565 (2.47–3.52) | 2.585 (2.49–3.41) |
| 1,514 | 2.555 (2.48–2.73) | 2.515 (2.47–3.04) | 2.590 (2.50–4.51) |
| 9,014 | 2.600 (2.50–2.87) | 2.515 (2.47–2.81) | 2.595 (2.51–3.26) |

The extra median digit comes from averaging two measurements printed to
two decimal places; it does not imply higher measurement precision.
The ranges overlap. These measurements do not establish a speed win.
The unchanged comparison binary at 8ea5d2e (nine runs, fixed order)
gave Link 2.58 / 2.59 / 2.63 ns/frame.

In a separate five-run median using the unchanged `working_set` example,
9,014-byte frames went from 13.50 to 23.38 ns untagged and from 14.71 to
29.93 ns with double VLAN as the number of consecutive buffers rose from
64 to 16,384. This includes encapsulation traversal; the comparison table
does not. At the same revision, `owned_views` measured 0.88 / 1.15 ns for a
cached versus fresh shared view, and 0.86 / 1.19 ns for a cached versus
fresh mutable view read through `as_ref()`. These are microbenchmarks on
in-memory frames, not measurements of network throughput.

## Cross-crate comparison across a working set

The optional second argument selects the number of frames: 1 (default),
64, 4,096 or 16,384. Every library walks the same contiguous, preallocated
corpus from the same starting frame. Frames have distinct destination MACs.
Their decoded fields are checked before timing; the timed loop includes
advancing the cursor and borrowing the next frame, but does not allocate or
scan the payload. This is sequential access, so CPU prefetching can help.

```sh
cargo build --release --locked --manifest-path benchmarks/comparison/Cargo.toml
for order in 0 1 2 3 4 5; do
  for buffers in 64 4096 16384; do
    taskset -c 2 benchmarks/comparison/target/release/link-lattice-comparison "$order" "$buffers"
  done
done
```

Median ns/frame across six process runs (one per order), on the same
AMD EPYC 9V74, Linux x86_64 and Rust 1.100.0 configuration as above:

| Buffers | Frame bytes | Link Lattice | etherparse 0.19.1 | pnet_packet 0.35.0 |
| ---: | ---: | ---: | ---: | ---: |
| 64 | 64 | 2.57 | 2.47 | 2.51 |
| 64 | 1,514 | 2.58 | 2.46 | 2.49 |
| 64 | 9,014 | 2.57 | 2.48 | 2.54 |
| 4,096 | 64 | 2.58 | 2.49 | 2.51 |
| 4,096 | 1,514 | 2.60 | 2.58 | 2.61 |
| 4,096 | 9,014 | 4.92 | 4.91 | 5.01 |
| 16,384 | 64 | 2.71 | 2.58 | 2.54 |
| 16,384 | 1,514 | 5.90 | 5.66 | 5.69 |
| 16,384 | 9,014 | 6.81 | 6.88 | 7.15 |

These runs compare untagged headers only. They are not measurements of
Ethernet wire throughput, and small differences do not establish a winner.

## Single VLAN and double VLAN (QinQ)

Use the third argument `vlan` for one 802.1Q tag or `qinq` for
802.1ad (outer) plus 802.1Q (inner). Each decoder obtains both MACs,
traverses the tags, and returns their count, the final EtherType,
and a borrowed payload. All three are checked against the fixture before
timing, including that the payload borrows the same bytes. This does not
compare malformed-frame policy, interpret tag priorities or validate FCS.

```sh
cargo build --release --locked --manifest-path benchmarks/comparison/Cargo.toml
for order in 0 1 2 3 4 5; do
  for buffers in 1 16384; do
    for mode in vlan qinq; do
      taskset -c 2 benchmarks/comparison/target/release/link-lattice-comparison "$order" "$buffers" "$mode"
    done
  done
done
```

### Tagged baseline

Linux x86_64, AMD EPYC 9V74, logical CPU 0, Rust 1.100.0. Six process
runs per row with every library order once, alternating VLAN and QinQ
mode order. Median ns/frame; the codec itself is unchanged from `cba9b78`.

| Buffers | Tags | Frame bytes | Link | etherparse | pnet_packet |
| ---: | :--- | ---: | ---: | ---: | ---: |
| 1 | VLAN | 64 | 2.92 | 2.83 | 4.91 |
| 1 | VLAN | 1,514 | 2.92 | 2.75 | 4.93 |
| 1 | VLAN | 9,014 | 2.98 | 2.77 | 5.53 |
| 1 | QinQ | 64 | 3.63 | 2.49 | 5.65 |
| 1 | QinQ | 1,514 | 3.40 | 2.43 | 5.83 |
| 1 | QinQ | 9,014 | 3.55 | 2.44 | 5.57 |
| 4,096 | VLAN | 64 | 3.24 | 2.92 | 5.82 |
| 4,096 | VLAN | 1,514 | 3.62 | 3.04 | 6.36 |
| 4,096 | VLAN | 9,014 | 6.28 | 6.88 | 12.02 |
| 4,096 | QinQ | 64 | 3.86 | 3.48 | 6.47 |
| 4,096 | QinQ | 1,514 | 4.46 | 3.35 | 7.04 |
| 4,096 | QinQ | 9,014 | 7.79 | 7.23 | 13.20 |

Small differences are inconclusive: at 4,096 buffers and 9,014 bytes,
the VLAN runs ranged from 5.75 to 8.48 ns/frame for Link and from 5.57
to 13.78 for etherparse.

### VLAN iterator experiment (not adopted)

A prototype carried the next TPID in the iterator instead of looking it up
from the previous chunk. Parser validation was unchanged. Compared with
`7ecf854`, eight alternating A/B pairs on AMD EPYC 9V74, logical CPU 0,
Rust 1.100.0. Both examples consume the full tags:

| 1,514-byte frames | Baseline, ns/frame | Prototype, ns/frame |
| :--- | ---: | ---: |
| Single VLAN, one frame | 2.935 | 3.405 |
| QinQ, one frame | 4.235 | 4.770 |
| QinQ, 4,096 buffers | 6.345 | 7.370 |

The stateful iterator made all three scenarios slower on this setup.
The production iterator remains unchanged.

### Historical QinQ inlining comparison

A/B on Linux x86_64, AMD EPYC 9V74, Rust 1.100.0, single pinned logical
CPU. The harness and fixture were identical in both builds; only the
`#[inline]` hints on Link's `encapsulated()` and `tags()` changed.
Six process runs per scenario, with library order rotated and A/B
order alternated. Values are median ns/frame. Competitor values are
from the same process as the inlined Link code.

| Buffers | Frame bytes | Link before | Link after | etherparse | pnet_packet |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 64 | 14.11 | 3.17 | 2.46 | 5.36 |
| 1 | 1,514 | 13.46 | 3.31 | 2.42 | 5.14 |
| 1 | 9,014 | 13.16 | 3.23 | 2.38 | 5.27 |
| 16,384 | 64 | 14.22 | 3.78 | 3.00 | 5.95 |
| 16,384 | 1,514 | 15.66 | 7.36 | 5.66 | 10.34 |
| 16,384 | 9,014 | 21.59 | 12.25 | 9.23 | 17.04 |

In the separate untagged single-frame control, Link went from
5.21 / 4.95 / 5.22 to 5.38 / 5.25 / 5.02 ns/frame
for 64 / 1,514 / 9,014 bytes, respectively. Neither run measures network I/O.

## 0.1.0 release candidate smoke measurements

[CI logs (c31eaf5)](https://github.com/F000NKKK/link-lattice/actions/runs/50292492186/job/155125878853)
record a Linux hosted runner with stable Rust, one frame per scenario and six
library orders. These medians are in ns/frame and must not be used to infer
a speedup versus runs on other hosts.

| Frame | Link Lattice | etherparse | pnet_packet |
| --- | ---: | ---: | ---: |
| 64 B, untagged | 1.19 | 1.31 | 2.50 |
| 1,514 B, untagged | 1.23 | 1.31 | 2.48 |
| 9,014 B, untagged | 1.18 | 1.31 | 2.48 |
| 64 B, QinQ | 2.60 | 2.12 | 3.94 |
| 1,514 B, QinQ | 2.61 | 2.10 | 3.92 |
| 9,014 B, QinQ | 2.62 | 2.12 | 3.92 |

Etherparse was faster in this QinQ comparison. These decode headers in
memory and do not measure throughput over a real network.
