#!/usr/bin/env python3
"""Check or publish one prepared Link Lattice release from a clean main."""

import argparse
from email.utils import parsedate_to_datetime
from hashlib import sha256
from io import BytesIO
import json
from math import ceil
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile
import time
import tomllib
from urllib.error import HTTPError
from urllib.request import Request, urlopen

sys.dont_write_bytecode = True
from check_packages import host_backend_feature, quick_start, quick_start_manifest, run_quick_start


ROOT = Path(__file__).resolve().parents[1]
REPO = "F000NKKK/link-lattice"
PACKAGES = (
    "link-lattice-core",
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


def archive_contents(archive: tarfile.TarFile, stem: str, version: str) -> dict:
    entries = {}
    for member in archive:
        if member.name == f"{stem}/.cargo_vcs_info.json":
            continue
        if not member.isfile() or not member.name.startswith(f"{stem}/") or member.name in entries:
            raise ValueError(f"{stem}: unexpected archive member {member.name}")
        with archive.extractfile(member) as file:
            contents = file.read()
        if member.name == f"{stem}/Cargo.lock":
            contents = tomllib.loads(contents.decode("utf-8"))
            # Workspace packaging stages these crates in a temporary registry. Their
            # archive digests differ from crates.io because of the recorded Git SHA.
            for dep in contents.get("package", []):
                if (dep["name"] in PACKAGES and dep["version"] == version
                        and dep.get("source") == "registry+https://github.com/rust-lang/crates.io-index"):
                    dep.pop("checksum", None)
        entries[member.name] = contents
    return entries


def verify_archive(name: str, version: str, sha: str, checksum: str, *,
                   resume_from: str | None = None, package_dir: Path | None = None) -> None:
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
        from_predecessor = resume_from is not None and vcs["sha1"] == resume_from
        if vcs.get("dirty") or (vcs["sha1"] != sha and not from_predecessor):
            raise ValueError(f"{stem}: published archive does not match the candidate or approved predecessor")
        if from_predecessor:
            with tarfile.open(package_dir / f"{stem}.crate", "r:gz") as local:
                previous = archive_contents(archive, stem, version)
                candidate = archive_contents(local, stem, version)
            differences = sorted(key for key in previous.keys() | candidate.keys()
                                 if previous.get(key) != candidate.get(key))
            if differences:
                raise ValueError(f"{stem}: already published with different package contents: {', '.join(differences)}")


def origin_main() -> str | None:
    result = run("git", "ls-remote", "origin", "refs/heads/main", capture=True)
    ref = result.split()
    return ref[0] if ref else None


def remote_tag(tag: str) -> str | None:
    base = f"refs/tags/{tag}"
    rows = run("git", "ls-remote", "--tags", "origin", base, f"{base}^{{}}", capture=True)
    refs = {ref: sha for sha, ref in (line.split() for line in rows.splitlines())}
    return refs.get(f"{base}^{{}}", refs.get(base))


def check_workspace(*, require_finalized: bool = False) -> tuple[str, str]:
    if not (ROOT / "Cargo.lock").exists():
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
    return version, release_notes(changelog, version, require_finalized=require_finalized)


def release_notes(changelog: str, version: str, *, require_finalized: bool = False) -> str:
    label = re.escape(version)
    heading = re.search(
        rf"^## (?:{label}|\[{label}\])(?P<draft> \(unreleased\))?"
        r"(?: - [0-9]{4}-[0-9]{2}-[0-9]{2})?[ \t]*$",
        changelog,
        re.M,
    )
    if heading is None:
        raise ValueError(f"CHANGELOG.md has no entry for {version}")
    if require_finalized and heading["draft"]:
        raise ValueError(f"{version} is marked unreleased in CHANGELOG.md; publication was not started")
    notes = re.split(r"^## ", changelog[heading.end():], maxsplit=1, flags=re.M)[0].strip()
    # The version references at the end of the changelog are navigation,
    # not release-note content.
    notes = re.sub(r"^\[[0-9]+\.[0-9]+\.[0-9]+\]:[^\n]*\n?", "", notes, flags=re.M).strip()
    if not notes:
        raise ValueError("release notes are empty")
    return notes


def preflight() -> None:
    run(sys.executable, "-B", "scripts/test_release.py")
    run("cargo", "fmt", "--all", "--check")
    run("cargo", "test", "--locked", "--workspace", "--all-features")
    run("cargo", "clippy", "--locked", "--workspace", "--all-targets", "--all-features", "--", "-D", "warnings")
    run("cargo", "doc", "--locked", "--workspace", "--all-features", "--no-deps",
        env={**os.environ, "RUSTDOCFLAGS": "-D warnings"})
    run(sys.executable, "scripts/check_architecture.py")
    integration_lock = ("--locked",) if (ROOT / "integration/materia/Cargo.lock").exists() else ()
    run("cargo", "test", "--manifest-path", "integration/materia/Cargo.toml", *integration_lock)
    run("cargo", "package", "--locked", "--workspace", "--all-features")
    run(sys.executable, "scripts/check_packages.py")


def retry_delay(stderr: str, now: float) -> int | None:
    if not re.search(r"\b(?:status 429|429 Too Many Requests)\b", stderr, re.I):
        return None
    match = re.search(r"try again after ([^\n]+? GMT)\b", stderr, re.I)
    if match:
        try:
            delay = ceil(parsedate_to_datetime(match[1]).timestamp() - now)
            if delay > 0:
                return delay + 5
        except (ValueError, OverflowError):
            pass
    # A stale timestamp can come from rounding or a difference in server clocks.
    return 60


def upload(name: str, version: str) -> str:
    for attempt in range(1, 9):
        checksum = published(name, version)
        if checksum:
            return checksum
        result = subprocess.run(
            ["cargo", "publish", "--locked", "--registry", "crates-io", "-p", name],
            cwd=ROOT, text=True, stderr=subprocess.PIPE,
        )
        print(result.stderr, end="", file=sys.stderr, flush=True)
        if result.returncode == 0:
            break
        delay = retry_delay(result.stderr, time.time())
        if delay is None:
            raise ValueError(f"cargo publish failed for {name} (exit {result.returncode})")
        if attempt == 8:
            raise ValueError(f"crates.io still rate-limits {name}; rerun the same command after the limit resets")
        print(f"crates.io rate limit: retrying {name} in {delay}s (attempt {attempt + 1}/8)", flush=True)
        time.sleep(delay)
    for _ in range(24):
        checksum = published(name, version)
        if checksum:
            return checksum
        time.sleep(5)
    raise ValueError(f"registry did not index {name} {version}; retry once it appears")


def registry_quick_start(root: Path, version: str) -> None:
    feature = host_backend_feature()
    (root / "Cargo.toml").write_text(quick_start_manifest(version, feature), encoding="utf-8")
    (root / "src").mkdir()
    readme = (ROOT / "crates/link-lattice/README.md").read_text(encoding="utf-8")
    (root / "src/main.rs").write_text(quick_start(readme), encoding="utf-8")
    run_quick_start(root, "registry", feature)


def publish(sha: str, version: str, notes: str, resume_from: str | None = None) -> None:
    tag = f"v.{version}"
    before = remote_tag(tag)
    if before not in (None, sha):
        raise ValueError(f"existing tag {tag} points to a different commit")
    package_dir = None
    if resume_from:
        metadata = json.loads(run("cargo", "metadata", "--locked", "--no-deps", "--format-version", "1", capture=True))
        package_dir = Path(metadata["target_directory"]) / "package"
    run("gh", "auth", "status", "--hostname", "github.com")
    # Check every archive already on the index before making an irreversible upload.
    existing = {}
    for name in PACKAGES:
        checksum = published(name, version)
        if checksum:
            verify_archive(name, version, sha, checksum, resume_from=resume_from, package_dir=package_dir)
            existing[name] = checksum
            print(f"Already published and verified: {name} {version}", flush=True)

    for name in PACKAGES:
        if name not in existing:
            checksum = upload(name, version)
            verify_archive(name, version, sha, checksum, resume_from=resume_from, package_dir=package_dir)

    with tempfile.TemporaryDirectory(prefix="link-registry-smoke-") as directory:
        root = Path(directory)
        registry_quick_start(root, version)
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
    parser.add_argument("--resume-from", metavar="SHA",
                        help="accept matching published archives from this exact ancestor")
    args = parser.parse_args()
    if args.resume_from and not args.publish:
        parser.error("--resume-from requires --publish")
    sha = None
    if args.publish:
        sha = run("git", "rev-parse", "HEAD", capture=True)
        if args.expect != sha or run("git", "status", "--porcelain", capture=True):
            raise ValueError("publication requires a clean checkout at the exact --expect commit")
        if origin_main() != sha:
            raise ValueError("the candidate must be current origin/main")
        if args.resume_from:
            predecessor = args.resume_from
            if (not re.fullmatch(r"[0-9a-f]{40}", predecessor) or predecessor == sha
                    or subprocess.run(["git", "merge-base", "--is-ancestor", predecessor, sha],
                                      cwd=ROOT).returncode):
                raise ValueError("--resume-from must be the full SHA of an ancestor; use a full clone")
    version, notes = check_workspace(require_finalized=args.publish)
    print(f"Checking Link Lattice {version}: {', '.join(PACKAGES)}", flush=True)
    preflight()
    if args.publish:
        if run("git", "rev-parse", "HEAD", capture=True) != sha or run("git", "status", "--porcelain", capture=True):
            raise ValueError("preflight changed the checkout; publication aborted")
        if origin_main() != sha:
            raise ValueError("origin/main changed during preflight; publication was not started")
        publish(sha, version, notes, args.resume_from)
    else:
        print("Preflight passed; no packages or tags were published.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, KeyError, ValueError, tarfile.TarError, subprocess.CalledProcessError) as error:
        sys.exit(f"Release failed: {error}")
