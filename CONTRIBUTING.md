# Contributing to link-lattice

Read [AGENTS.md](AGENTS.md), [RULES.md](RULES.md) and
[ARCHITECTURE.md](ARCHITECTURE.md) before proposing a change.

## Development

- Keep domain contracts independent of platform and runtime. Preserve canonical
  types, explicit capabilities, ownership and compatibility.
- Prefer borrowing and small changes. Explain unavoidable allocations and
  copies; benchmark performance claims with a reproducible baseline.
- Include regression tests, public rustdoc and synchronized English/Russian
  documentation. Check manifest features and crate-local package contents.
- Run the applicable format, clippy, test, rustdoc and package checks from CI.
  Verify native platforms separately; privileged tests must be isolated and
  restore original state. Do not claim unrun checks succeeded.

Open a focused pull request with the rationale, affected contracts,
verification commands and remaining limitations. Do not publish releases or
change public API compatibility without authorization.

## Release verification

Run `python3 scripts/release.py` for a local preflight with no publication.
To publish an approved candidate, first finalize its entry in
[CHANGELOG.md](CHANGELOG.md) by removing `(unreleased)`. Then run
`python3 scripts/release.py --publish --expect <full-current-main-sha>`
from a clean checkout with crates.io and GitHub CLI credentials configured.
It runs the preflight, publishes missing crates in dependency order, runs
the external Quick Start against crates.io without a backend and, on supported
hosts, with the native backend. Only then does it create the tag and GitHub
release. The script waits and retries on crates.io rate limits.
If publication stops after some crates are uploaded, run the same command
again from the same commit once the published packages have been indexed.

Use the tracked lockfiles from a fresh checkout. When changing the
workspace version, update the root, Materia integration and comparison
benchmark lockfiles together. Use Python 3.12 or newer for archive verification.
The checker runs the facade Quick Start in an external project, first
without native features and then with the host backend when available.
It also runs the bounded ARP example from the packaged source.

```sh
cargo fmt --all --check
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --all-features --no-deps
cargo test --locked --manifest-path integration/materia/Cargo.toml
cargo package --locked --workspace --all-features
python3 scripts/check_packages.py
```

Before publication, confirm CI on the exact candidate revision for Linux,
macOS and Windows, plus Miri and packaging. Check that each of the eight
archives contains its current crate README. The standard macOS and Windows
jobs do not exercise privileged MAC writes; verify those separately on disposable
adapters before claiming that those operations have been tested. Prepare the
version entry in the [changelog](CHANGELOG.md). The preflight does not publish
packages or create tags.

When publication is authorized, publish and wait until the registry resolves
each group before moving to the next:

1. `link-lattice-model`.
2. `link-lattice-platform`, `link-lattice-ethernet`, `link-lattice-arp`.
3. `link-lattice-backend-linux`, `link-lattice-backend-darwin`,
   `link-lattice-backend-windows`.
4. `link-lattice`.

Create a release tag only after verifying that all eight versions are available
and an external project can build against the registry packages with no Git
overrides or local patches. Use the corresponding changelog entry in the GitHub release.
Then check docs.rs for the facade and each native backend: the default backend
documentation target must match its OS, and the facade should expose native APIs
on all three documented targets. Registry and download badges are per crate.

Contributions are licensed under [MPL-2.0](LICENSE).
