#!/usr/bin/env python3
"""Check that each publishable workspace archive ships its current README."""

import json
from pathlib import Path
import subprocess
import sys
import tarfile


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
    for package in sorted(packages, key=lambda package: package["name"]):
        name = f'{package["name"]}-{package["version"]}'
        if package["readme"] != "README.md":
            raise ValueError(f"{name}: expected a crate-local README.md")
        archive = archives / f"{name}.crate"
        check_package(archive, Path(package["manifest_path"]).parent / "README.md")
        print(f"verified {archive.name}: README.md")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, tarfile.TarError, subprocess.CalledProcessError) as error:
        sys.exit(f"Package verification failed: {error}")
