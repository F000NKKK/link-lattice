#!/usr/bin/env python3
"""Check declared dependency and feature boundaries without resolving packages."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
FACADE = "link-lattice"
CORE = FACADE + "-core"
MODEL = FACADE + "-model"
PLATFORM = FACADE + "-platform"
CODEC = FACADE + "-ethernet"
ARP = FACADE + "-arp"
LINUX = FACADE + "-backend-linux"
DARWIN = FACADE + "-backend-darwin"
WINDOWS = FACADE + "-backend-windows"
TARGETS = {
    LINUX: 'cfg(target_os = "linux")',
    DARWIN: 'cfg(target_os = "macos")',
    WINDOWS: 'cfg(windows)',
}
CAPABILITY_ENGINE = "cap-potentia-core"
NETLINK = {"netlink-packet-core", "netlink-packet-route", "netlink-sys"}
POLICY = {
    CORE: set(),
    MODEL: {(CORE, None, False)},
    PLATFORM: {(CORE, None, False), (CAPABILITY_ENGINE, None, False)},
    CODEC: {(MODEL, None, False)},
    ARP: {(MODEL, None, False)},
    LINUX: {(name, TARGETS[LINUX], False) for name in NETLINK | {MODEL, PLATFORM, "libc"}},
    DARWIN: {(name, TARGETS[DARWIN], False) for name in (MODEL, PLATFORM, "libc")},
    WINDOWS: {(name, TARGETS[WINDOWS], False) for name in (MODEL, PLATFORM, "windows-sys")},
    FACADE: {(MODEL, None, False), (PLATFORM, None, False), (CODEC, None, False), (ARP, None, False),
             *((name, cfg, True) for name, cfg in TARGETS.items())},
}
FEATURES = {
    FACADE: {
        "linux": {f"dep:{LINUX}"},
        "macos": {f"dep:{DARWIN}"},
        "windows": {f"dep:{WINDOWS}"},
    },
}
DEP_FEATURES = {
    (WINDOWS, "windows-sys"): {
        "Win32_Foundation", "Win32_Devices_DeviceAndDriverInstallation",
        "Win32_NetworkManagement_IpHelper", "Win32_NetworkManagement_Ndis",
        "Win32_Networking_WinSock", "Win32_System_Registry",
    },
}
NO_DEFAULTS = (
    {(LINUX, name) for name in NETLINK}
    | {(name, MODEL) for name in (FACADE, CODEC, ARP, LINUX, DARWIN, WINDOWS)}
    | {(PLATFORM, CAPABILITY_ENGINE), (MODEL, CORE), (PLATFORM, CORE)}
)


def violations(metadata):
    members = set(metadata["workspace_members"])
    packages = [p for p in metadata["packages"] if p["id"] in members]
    by_name = {p["name"]: p for p in packages}
    errors = []
    if len(by_name) != len(packages) or len(packages) != len(members):
        errors.append("workspace package identities are missing or ambiguous")
    for name in sorted(POLICY.keys() - by_name.keys()):
        errors.append(f"{name}: expected workspace member missing")
    for name in sorted(by_name.keys() - POLICY.keys()):
        errors.append(f"{name}: new workspace member needs boundary review")
    for name, package in sorted(by_name.items()):
        if name not in POLICY:
            continue
        seen = set()
        for dep in package["dependencies"]:
            other = dep["name"]
            key = (other, dep["target"], dep["optional"])
            if dep["kind"] not in (None, "normal") or key not in POLICY[name]:
                errors.append(f"{name}: forbidden dependency {key!r} ({dep['kind']})")
                continue
            if key in seen:
                errors.append(f"{name}: duplicate dependency {key!r}")
            seen.add(key)
            if other in POLICY:
                if other not in by_name:
                    errors.append(f"{name}: missing workspace target {other}")
                else:
                    expected = Path(by_name[other]["manifest_path"]).parent
                    actual = dep.get("path")
                    if actual is None or Path(actual).resolve() != expected.resolve():
                        errors.append(f"{name}: {other} must refer to its workspace member")
            if other == CAPABILITY_ENGINE and (
                dep.get("source") != "registry+https://github.com/rust-lang/crates.io-index"
                or dep.get("req") != "=0.1.0"
                or dep.get("path") is not None
            ):
                errors.append(f"{name}: Cap Potentia must be published crates.io 0.1.0")
            expected = DEP_FEATURES.get((name, other), set())
            if set(dep["features"]) != expected:
                errors.append(f"{name}: unexpected feature requests on {other}")
            if dep["uses_default_features"] != ((name, other) not in NO_DEFAULTS):
                errors.append(f"{name}: unexpected default feature policy on {other}")
        for key in sorted(POLICY[name] - seen, key=repr):
            errors.append(f"{name}: required dependency declaration missing: {key!r}")
        actual = {key: set(value) for key, value in package["features"].items()}
        if not actual.get("default"):
            actual.pop("default", None)
        expected = FEATURES.get(name, {})
        for feature in sorted(actual.keys() | expected.keys()):
            if actual.get(feature) != expected.get(feature):
                errors.append(f"{name}: feature {feature!r} differs from policy")
    return errors


def fixture():
    packages = [
        {
            "id": name, "name": name,
            "manifest_path": str(ROOT / "crates" / name / "Cargo.toml"),
            "dependencies": [
                {"name": dep, "kind": None, "optional": opt, "target": cfg,
                 "features": sorted(DEP_FEATURES.get((name, dep), set())),
                 "uses_default_features": (name, dep) not in NO_DEFAULTS,
                 "path": str(ROOT / "crates" / dep) if dep in POLICY else None,
                 "source": "registry+https://github.com/rust-lang/crates.io-index"
                 if dep == CAPABILITY_ENGINE else None,
                 "req": "=0.1.0" if dep == CAPABILITY_ENGINE else None}
                for dep, cfg, opt in sorted(edges, key=repr)
            ],
            "features": {key: sorted(value)
                         for key, value in FEATURES.get(name, {}).items()},
        }
        for name, edges in POLICY.items()
    ]
    return {"workspace_members": list(POLICY), "packages": packages}


class BoundaryTests(unittest.TestCase):
    def setUp(self):
        self.data = fixture()

    def package(self, name):
        return next(p for p in self.data["packages"] if p["name"] == name)

    def dependency(self, name, other):
        return next(d for d in self.package(name)["dependencies"] if d["name"] == other)

    def test_allowed(self):
        self.package(FACADE)["features"]["default"] = []
        self.assertEqual(violations(self.data), [])

    def test_model_external_dependency(self):
        self.package(MODEL)["dependencies"].append({
            "name": "async-lattice", "kind": None, "optional": True, "target": None,
        })
        self.assertTrue(any("forbidden" in e for e in violations(self.data)))

    def test_capability_engine_requires_published_version(self):
        for key, value in (("source", "git+example"), ("req", "^0.1.0"),
                           ("path", "/tmp/local-cap-potentia")):
            with self.subTest(key=key):
                data = fixture()
                platform = next(p for p in data["packages"] if p["name"] == PLATFORM)
                next(d for d in platform["dependencies"] if d["name"] == CAPABILITY_ENGINE)[key] = value
                self.assertTrue(any("published crates.io" in e for e in violations(data)))

    def test_codec_cannot_enable_capability_engine(self):
        self.dependency(CODEC, MODEL)["features"] = ["capabilities"]
        self.assertTrue(any("unexpected feature requests" in e for e in violations(self.data)))

    def test_arp_cannot_enable_capability_engine(self):
        self.dependency(ARP, MODEL)["features"] = ["capabilities"]
        self.assertTrue(any("unexpected feature requests" in e for e in violations(self.data)))

    def test_platform_cannot_depend_on_a_native_backend(self):
        self.package(PLATFORM)["dependencies"].append({
            "name": LINUX, "kind": None, "optional": False, "target": None,
        })
        self.assertTrue(any("forbidden" in e for e in violations(self.data)))

    def test_codec_cannot_depend_on_platform(self):
        self.package(CODEC)["dependencies"].append({
            "name": PLATFORM, "kind": None, "optional": False, "target": None,
        })
        self.assertTrue(any("forbidden" in e for e in violations(self.data)))

    def test_codec_reverse_edge(self):
        self.package(CODEC)["dependencies"].append({
            "name": FACADE, "kind": None, "optional": False, "target": None,
        })
        self.assertTrue(any("forbidden" in e for e in violations(self.data)))

    def test_platform_rejects_protocol_dependencies(self):
        for name in (MODEL, CODEC, ARP, LINUX, DARWIN, WINDOWS):
            for kind in (None, "dev", "build"):
                with self.subTest(name=name, kind=kind):
                    data = fixture()
                    platform = next(p for p in data["packages"] if p["name"] == PLATFORM)
                    platform["dependencies"].append({
                        "name": name, "kind": kind, "optional": False, "target": None,
                    })
                    self.assertTrue(any("forbidden" in e for e in violations(data)))

    def test_build_and_dev_require_review(self):
        for kind in ("build", "dev"):
            with self.subTest(kind=kind):
                data = fixture()
                next(p for p in data["packages"] if p["name"] == MODEL)["dependencies"].append({
                    "name": "libc", "kind": kind, "optional": False, "target": None,
                })
                self.assertTrue(any("forbidden" in e for e in violations(data)))

    def test_external_shadow(self):
        self.dependency(FACADE, MODEL)["path"] = None
        self.assertTrue(any("workspace member" in e for e in violations(self.data)))

    def test_missing_edge(self):
        self.package(CODEC)["dependencies"].clear()
        self.assertTrue(any("declaration missing" in e for e in violations(self.data)))

    def test_default_features(self):
        self.package(FACADE)["features"]["default"] = ["linux"]
        self.assertTrue(any("feature 'default'" in e for e in violations(self.data)))

    def test_new_feature(self):
        self.package(FACADE)["features"]["native"] = ["linux"]
        self.assertTrue(any("feature 'native'" in e for e in violations(self.data)))

    def test_dependency_features(self):
        self.dependency(FACADE, MODEL)["features"] = ["extra"]
        self.assertTrue(any("feature requests" in e for e in violations(self.data)))

    def test_unknown_member(self):
        self.data["packages"].append({"id": "extra", "name": "extra"})
        self.data["workspace_members"].append("extra")
        self.assertTrue(any("boundary review" in e for e in violations(self.data)))

    def test_native_target(self):
        self.dependency(LINUX, "libc")["target"] = None
        self.assertTrue(any("forbidden" in e for e in violations(self.data)))

    def test_wrong_backend_selector(self):
        self.package(FACADE)["features"]["linux"] = [f"dep:{WINDOWS}"]
        self.assertTrue(any("feature 'linux'" in e for e in violations(self.data)))

    def test_native_optional(self):
        self.dependency(FACADE, WINDOWS)["optional"] = False
        self.assertTrue(any("forbidden" in e for e in violations(self.data)))

    def test_netlink_defaults(self):
        self.dependency(LINUX, "netlink-sys")["uses_default_features"] = True
        self.assertTrue(any("default feature policy" in e for e in violations(self.data)))

    def test_windows_capabilities(self):
        self.dependency(WINDOWS, "windows-sys")["features"].append("Win32_System_Threading")
        self.assertTrue(any("feature requests" in e for e in violations(self.data)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(BoundaryTests)
        return 0 if unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful() else 1
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        cwd=ROOT, text=True,
    ))
    errors = violations(metadata)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"Architecture boundaries verified for {len(POLICY)} workspace crates.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
