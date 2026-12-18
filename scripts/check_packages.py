#!/usr/bin/env python3
"""Verify packaged READMEs and run facade examples using packaged crates."""

import json
import re
from pathlib import Path
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory


def check_package(archive: Path, readme: Path) -> None:
    with tarfile.open(archive, "r:gz") as package:
        members = [
            member for member in package.getmembers()
            if member.name == f"{archive.stem}/README.md"
        ]
        if len(members) != 1 or not members[0].isfile():
            raise ValueError(f"{archive.name}: expected exactly one regular README.md")
        with package.extractfile(members[0]) as packaged:
            if packaged.read() != readme.read_bytes():
                raise ValueError(f"{archive.name}: README.md differs from the crate source")


def quick_start(readme: str) -> str:
    example = re.search(r"^## Quick start\n(.*?)(?=^## |\Z)", readme, re.M | re.S)
    snippets = re.findall(r"^```rust\n(.*?)^```$", example[1] if example else "", re.M | re.S)
    if len(snippets) != 1:
        raise ValueError("the packaged facade Quick start must have one Rust example")
    return snippets[0]


def host_backend_feature() -> str | None:
    return {"linux": "linux", "darwin": "macos", "win32": "windows"}.get(sys.platform)


def quick_start_manifest(version: str, feature: str | None) -> str:
    manifest = (
        '[package]\nname = "link-smoke"\nversion = "0.0.0"\nedition = "2024"\n'
        'default-run = "link-smoke"\n'
        f'\n[dependencies]\nlink-lattice = {{ version = "={version}", default-features = false }}\n'
    )
    if feature:
        manifest += f'\n[features]\nnative = ["link-lattice/{feature}"]\n'
    return manifest


def run_quick_start(root: Path, source: str, feature: str | None) -> None:
    subprocess.run(["cargo", "run", "--quiet"], cwd=root, check=True)
    print(f"{source} facade Quick start: passed", flush=True)
    if feature:
        subprocess.run(
            ["cargo", "run", "--quiet", "--locked", "--features", "native"],
            cwd=root,
            check=True,
        )
        print(f"{source} facade Quick start with {feature}: passed", flush=True)


def run_example(archives: dict[str, Path]) -> None:
    with TemporaryDirectory(prefix="link-archive-smoke-") as directory:
        root = Path(directory)
        for archive in archives.values():
            with tarfile.open(archive, "r:gz") as package:
                package.extractall(root / "archives", filter="data")

        facade = archives["link-lattice"].stem
        facade_root = root / "archives" / facade
        readme = (facade_root / "README.md").read_text(encoding="utf-8")
        snippet = quick_start(readme)

        version = facade.removeprefix("link-lattice-")
        feature = host_backend_feature()
        manifest = quick_start_manifest(version, feature)
        manifest += "\n[patch.crates-io]\n"
        manifest += "".join(
            f'{name} = {{ path = "archives/{archive.stem}" }}\n'
            for name, archive in archives.items()
        )
        (root / "Cargo.toml").write_text(manifest, encoding="utf-8")
        (root / "src").mkdir()
        (root / "src" / "main.rs").write_text(snippet, encoding="utf-8")

        run_quick_start(root, "packaged", feature)

        examples = root / "src" / "bin"
        examples.mkdir()
        (examples / "bounded_arp.rs").write_bytes(
            (facade_root / "examples" / "bounded_arp.rs").read_bytes()
        )
        subprocess.run(
            ["cargo", "run", "--quiet", "--locked", "--bin", "bounded_arp"],
            cwd=root, check=True,
        )
        print("packaged facade bounded ARP example: passed", flush=True)


def main() -> None:
    root = Path(__file__).resolve().parents[1]
    result = subprocess.run(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=root,
        check=True,
        stdout=subprocess.PIPE,
    )
    metadata = json.loads(result.stdout)
    workspace = set(metadata["workspace_members"])
    archives = Path(metadata["target_directory"]) / "package"
    packages = [
        package for package in metadata["packages"]
        if package["id"] in workspace and package["publish"] != []
    ]
    if not packages:
        raise ValueError("no publishable workspace packages")
    verified = {}
    for package in sorted(packages, key=lambda package: package["name"]):
        name = f'{package["name"]}-{package["version"]}'
        if package["readme"] != "README.md":
            raise ValueError(f"{name}: expected a crate-local README.md")
        archive = archives / f"{name}.crate"
        check_package(archive, Path(package["manifest_path"]).parent / "README.md")
        verified[package["name"]] = archive
        print(f"verified {archive.name}: README.md", flush=True)

    if "link-lattice" not in verified:
        raise ValueError("the publishable facade package is missing")
    run_example(verified)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, tarfile.TarError, subprocess.CalledProcessError) as error:
        sys.exit(f"Package verification failed: {error}")
