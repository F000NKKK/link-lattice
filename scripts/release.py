#!/usr/bin/env python3
"""Check or publish one prepared Link Lattice release from a clean main."""

import argparse
from hashlib import sha256
from io import BytesIO
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile
import time
from urllib.error import HTTPError
from urllib.request import Request, urlopen

sys.dont_write_bytecode = True
from check_packages import quick_start


ROOT = Path(__file__).resolve().parents[1]
REPO = "F000NKKK/link-lattice"
PACKAGES = (
    "link-lattice-model",
    "link-lattice-platform",
    "link-lattice-ethernet",
    "link-lattice-arp",
    "link-lattice-backend-linux",
    "link-lattice-backend-darwin",
    "link-lattice-backend-windows",
    "link-lattice",
)


def run(*args, cwd=ROOT, capture=False, env=None) -> str:
    result = subprocess.run(
        args, cwd=cwd, check=True, text=True, capture_output=capture, env=env
    )
    return result.stdout.strip() if capture else ""


def published(name: str, version: str) -> str | None:
    url = f"https://index.crates.io/{name[:2]}/{name[2:4]}/{name}"
    request = Request(url, headers={"Cache-Control": "no-cache", "User-Agent": REPO})
    try:
        with urlopen(request, timeout=15) as result:
            for line in result:
                entry = json.loads(line)
                if entry["vers"] == version:
                    if entry["yanked"]:
                        raise ValueError(f"{name} {version} is yanked")
                    return entry["cksum"]
    except HTTPError as error:
        if error.code != 404:
            raise
    return None


def verify_archive(name: str, version: str, sha: str, checksum: str) -> None:
    stem = f"{name}-{version}"
    url = f"https://static.crates.io/crates/{name}/{stem}.crate"
    with urlopen(Request(url, headers={"User-Agent": REPO}), timeout=20) as response:
        payload = response.read()
    if sha256(payload).hexdigest() != checksum:
        raise ValueError(f"{stem}: published archive fails registry checksum")
    with tarfile.open(fileobj=BytesIO(payload), mode="r:gz") as archive:
        info = archive.extractfile(f"{stem}/.cargo_vcs_info.json")
        with info:
            vcs = json.load(info)["git"]
    if vcs["sha1"] != sha or vcs.get("dirty"):
        raise ValueError(f"{stem}: published archive does not match {sha}")


def remote_tag(tag: str) -> str | None:
    base = f"refs/tags/{tag}"
    rows = run("git", "ls-remote", "--tags", "origin", base, f"{base}^{{}}", capture=True)
    refs = {ref: sha for sha, ref in (line.split() for line in rows.splitlines())}
    return refs.get(f"{base}^{{}}", refs.get(base))


def check_workspace() -> tuple[str, str]:
    run("cargo", "generate-lockfile")
    metadata = json.loads(run("cargo", "metadata", "--locked", "--no-deps", "--format-version", "1", capture=True))
    packages = {p["name"]: p for p in metadata["packages"] if p["id"] in metadata["workspace_members"]}
    if set(packages) != set(PACKAGES):
        raise ValueError("review publication order: unexpected workspace members")
    versions = {p["version"] for p in packages.values()}
    if len(versions) != 1:
        raise ValueError("Link workspace versions differ")
    for pos, name in enumerate(PACKAGES):
        package = packages[name]
        if package["publish"] not in (None, ["crates-io"]):
            raise ValueError(f"{name} is not publishable to crates.io")
        internal = {dep["name"] for dep in package["dependencies"] if dep["name"] in packages}
        if not internal.issubset(PACKAGES[:pos]):
            raise ValueError(f"review publication order for {name}: {sorted(internal)}")
    version = versions.pop()
    changelog = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    heading = re.search(rf"^## {re.escape(version)}(?: \(unreleased\))?\s*$", changelog, re.M)
    if heading is None:
        raise ValueError(f"CHANGELOG.md has no entry for {version}")
    notes = re.split(r"^## ", changelog[heading.end():], maxsplit=1, flags=re.M)[0].strip()
    if not notes:
        raise ValueError("release notes are empty")
    return version, notes


def preflight() -> None:
    run("cargo", "fmt", "--all", "--check")
    run("cargo", "test", "--locked", "--workspace", "--all-features")
    run("cargo", "clippy", "--locked", "--workspace", "--all-targets", "--all-features", "--", "-D", "warnings")
    run("cargo", "doc", "--locked", "--workspace", "--all-features", "--no-deps",
        env={**os.environ, "RUSTDOCFLAGS": "-D warnings"})
    run(sys.executable, "scripts/check_architecture.py")
    run("cargo", "test", "--manifest-path", "integration/materia/Cargo.toml")
    run("cargo", "package", "--locked", "--workspace", "--all-features")
    run(sys.executable, "scripts/check_packages.py")


def publish(sha: str, version: str, notes: str) -> None:
    tag = f"v.{version}"
    before = remote_tag(tag)
    if before not in (None, sha):
        raise ValueError(f"existing tag {tag} points to a different commit")
    run("gh", "auth", "status", "--hostname", "github.com")
    for name in PACKAGES:
        checksum = published(name, version)
        if checksum:
            print(f"Already published: {name} {version}", flush=True)
        else:
            run("cargo", "publish", "--locked", "--registry", "crates-io", "-p", name)
            for _ in range(24):
                checksum = published(name, version)
                if checksum:
                    break
                time.sleep(5)
            else:
                raise ValueError(f"registry did not index {name} {version}; retry once it appears")
        verify_archive(name, version, sha, checksum)

    with tempfile.TemporaryDirectory(prefix="link-registry-smoke-") as directory:
        root = Path(directory)
        (root / "src").mkdir()
        (root / "Cargo.toml").write_text(
            '[package]\nname = "link-registry-smoke"\nversion = "0.0.0"\nedition = "2024"\n'
            f'\n[dependencies]\nlink-lattice = {{ version = "={version}", registry = "crates-io" }}\n',
            encoding="utf-8",
        )
        readme = (ROOT / "crates/link-lattice/README.md").read_text(encoding="utf-8")
        (root / "src/main.rs").write_text(quick_start(readme), encoding="utf-8")
        run("cargo", "run", "--quiet", cwd=root)
        notes_path = root / "notes.md"
        notes_path.write_text(notes + "\n", encoding="utf-8")
        existing = subprocess.run(
            ["gh", "release", "view", tag, "--repo", REPO], cwd=ROOT, capture_output=True
        )
        if existing.returncode == 0:
            if remote_tag(tag) != sha:
                raise ValueError(f"release {tag} does not match the candidate commit")
            print(f"GitHub release already exists: {tag}")
        else:
            options = ("--verify-tag",) if remote_tag(tag) == sha else ("--target", sha)
            run("gh", "release", "create", tag, "--repo", REPO, *options,
                "--title", f"Link Lattice {version}", "--notes-file", str(notes_path))
            if remote_tag(tag) != sha:
                raise ValueError(f"GitHub tag {tag} did not resolve to the candidate commit")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--publish", action="store_true", help="publish crates and create the GitHub release")
    parser.add_argument("--expect", metavar="SHA", help="require this exact commit for publication")
    args = parser.parse_args()
    sha = None
    if args.publish:
        sha = run("git", "rev-parse", "HEAD", capture=True)
        if args.expect != sha or run("git", "status", "--porcelain", capture=True):
            raise ValueError("publication requires a clean checkout at the exact --expect commit")
        origin = run("git", "ls-remote", "origin", "refs/heads/main", capture=True).split()
        if not origin or origin[0] != sha:
            raise ValueError("the candidate must be current origin/main")
    version, notes = check_workspace()
    print(f"Checking Link Lattice {version}: {', '.join(PACKAGES)}", flush=True)
    preflight()
    if args.publish:
        publish(sha, version, notes)
    else:
        print("Preflight passed; no packages or tags were published.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, KeyError, ValueError, tarfile.TarError, subprocess.CalledProcessError) as error:
        sys.exit(f"Release failed: {error}")
