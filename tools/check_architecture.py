#!/usr/bin/env python3
"""Check SDK declarations and, optionally, resolved foundation identities."""
import argparse
import copy
import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[1]
COMPONENTS = set("async http transport tls net tunnel dns flow link ip quic".split())
PLATFORM_DEPS = {f"{name}-lattice" for name in COMPONENTS}
DEPS = PLATFORM_DEPS | {"mem-materia", "cap-potentia-core"}
PLATFORMS = ("linux", "windows", "macos")
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
FOUNDATIONS = {
    "ip-lattice": {"ip-lattice", "ip-lattice-model", "ip-lattice-ipv4", "ip-lattice-ipv6"},
    "link-lattice": {
        "link-lattice", "link-lattice-model", "link-lattice-platform",
        "link-lattice-ethernet", "link-lattice-arp",
        "link-lattice-backend-linux", "link-lattice-backend-darwin",
        "link-lattice-backend-windows",
    },
    "async-lattice": {
        "async-lattice",
        "async-lattice-core",
        "async-lattice-platform",
        "async-lattice-backend-native",
        "async-lattice-backend-linux",
        "async-lattice-backend-darwin",
        "async-lattice-backend-windows",
    },
    "mem-materia": {
        "mem-materia",
        "mem-materia-core",
        "mem-materia-platform",
        "mem-materia-backend-native",
    },
}
STACK = {f"dep:{name}-lattice" for name in ("async", "transport", "link", "ip")}

# Public module selection and private implementation activation are separate.
# A changed feature contract requires review, not automatic snapshot renewal.
FEATURES = {
    "memory": {"dep:mem-materia", "dep:cap-potentia-core"},
    "memory-native": {"memory", "mem-materia/native"},
    "memory-sharded-pool": {"memory-native", "mem-materia/sharded-pool"},
    "memory-aligned-pool": {"memory-native", "mem-materia/aligned-pool"},
    "memory-runtime-dispatch": {"memory-native", "mem-materia/runtime-dispatch"},
    "capabilities": {"memory", "runtime", "net", "tunnel"},
    "runtime": {"dep:async-lattice", "dep:cap-potentia-core"},
    "runtime-test-support": {"runtime", "async-lattice/test-support"},
    "runtime-materia-pool": {"runtime", "async-lattice/materia-pool"},
    "native-async": {"runtime", "async-lattice/native"},
    "transport": STACK,
    "transport-native": {"transport", "async-lattice/native", "transport-lattice/native"},
    "http": STACK | {"dep:http-lattice"},
    "http1": {"http", "http-lattice/http1"},
    "http2": {"http", "http-lattice/http2"},
    "http2-server": {"http2", "http-lattice/http2-server"},
    "http3-wire": {"http", "http-lattice/http3-wire"},
    "http3": {"http3-wire", "http-lattice/http3"},
    "http-hpack": {"http", "http-lattice/hpack"},
    "tls": {"dep:async-lattice", "dep:tls-lattice"},
    "https": {"http1", "dep:tls-lattice", "http-lattice/tls"},
    "net": {"dep:net-lattice", "dep:cap-potentia-core"},
    "net-async": {"net", "net-lattice/async"},
    "tunnel": {"dep:tunnel-lattice", "dep:cap-potentia-core"},
    "tunnel-ethernet": {"tunnel", "tunnel-lattice/ethernet"},
    "tunnel-pmtu": {"tunnel", "ip", "tunnel-lattice/async"},
    "tunnel-ndp": {"tunnel", "link", "ip", "tunnel-lattice/async"},
    "dns": {"dep:dns-lattice"},
    "dns-lattice-transport": STACK | {"dns", "dns-lattice/lattice-transport"},
    "dns-native-transport": {
        "dns-lattice-transport", "dns-lattice/native-transport",
        "async-lattice/native", "transport-lattice/native",
    },
    "dns-lattice-tls": {
        "dns-lattice-transport", "dns-lattice/lattice-tls", "dep:tls-lattice",
    },
    "dns-lattice-http": {"dns-lattice-tls", "dns-lattice/lattice-http", "http-lattice/tls"},
    "dns-lattice-http2": {"dns-lattice-http", "dns-lattice/lattice-http2"},
    "dns-lattice-http3": {"dns", "dns-lattice/lattice-http3"},
    "dns-lattice-doq": {"dns", "dns-lattice/lattice-doq"},
    "flow": {"dep:flow-lattice"},
    "link": {"dep:link-lattice"},
    "ip": {"dep:ip-lattice"},
    "quic": STACK | {"dep:quic-lattice"},
    **{os: {f"{dep}?/{os}" for dep in PLATFORM_DEPS} for os in PLATFORMS},
    **{name: {"dns", f"dns-lattice/{name}"}
       for name in ("dnssec-sha2", "dnssec-ring", "dnssec-validation")},
}
for provider in ("ring", "aws-lc"):
    FEATURES[f"tls-{provider}"] = {"tls", f"tls-lattice/rustls-{provider}"}
    FEATURES[f"https-tls-{provider}"] = {"https", f"tls-lattice/rustls-{provider}"}
    FEATURES[f"dns-lattice-tls-{provider}"] = {
        "dns-lattice-tls", f"dns-lattice/lattice-tls-{provider}",
        f"tls-lattice/rustls-{provider}",
    }
    FEATURES[f"quic-tls-{provider}"] = {"quic", f"quic-lattice/tls-rustls-{provider}"}


def violations(metadata, workspace, manifest):
    errors = []
    members = set(metadata["workspace_members"])
    packages = [p for p in metadata["packages"] if p["id"] in members]
    if len(members) != 1 or len(packages) != 1 or packages[0]["name"] != "sdk-lattice":
        return ["SDK must contain one facade crate; review any new crate boundary"]
    sdk = packages[0]
    seen = set()
    for dep in sdk["dependencies"]:
        name = dep["name"]
        if name in seen:
            errors.append(f"{name}: duplicate dependency")
        seen.add(name)
        if (name not in DEPS or dep["kind"] not in (None, "normal")
                or dep["target"] is not None or not dep["optional"]
                or dep["uses_default_features"] or dep["features"]
                or dep.get("rename") is not None):
            errors.append(f"{name}: invalid facade dependency declaration")
    if seen != DEPS:
        errors.append(f"SDK dependency names differ: {sorted(seen ^ DEPS)}")

    # The workspace owns released Async/Materia and development Git pins.
    # Coordinated revisions remain possible without changing the boundary.
    pins = workspace.get("workspace", {}).get("dependencies", {})
    if set(pins) != DEPS:
        errors.append("workspace dependency inventory differs from policy")
    for name in sorted(DEPS):
        pin = pins.get(name, {})
        if name in {"async-lattice", "mem-materia", "cap-potentia-core", "link-lattice", "ip-lattice"}:
            if (not isinstance(pin, dict)
                    or set(pin) != {"version", "default-features"}
                    or not re.fullmatch(r"=\d+\.\d+\.\d+", str(pin.get("version", "")))
                    or pin.get("default-features") is not False):
                errors.append(f"{name}: expected an exact crates.io release without defaults")
            continue
        if (not isinstance(pin, dict)
                or pin.get("git") != f"https://github.com/F000NKKK/{name}"
                or not re.fullmatch(r"[0-9a-f]{40}", str(pin.get("rev", "")))
                or pin.get("default-features") is not False
                or not pin.get("version")
                or set(pin) != {"git", "rev", "version", "default-features"}):
            errors.append(f"{name}: expected canonical pinned Git workspace source")
    declared = manifest.get("dependencies", {})
    if set(declared) != DEPS:
        errors.append("member dependency inventory differs from policy")
    for name in sorted(DEPS):
        if declared.get(name) != {"workspace": True, "optional": True}:
            errors.append(f"{name}: must inherit optional workspace dependency")
    # Local patch/replace overrides could defeat source identity. Review
    # such a change explicitly rather than silently accepting it.
    if workspace.get("patch") or workspace.get("replace"):
        errors.append("workspace source overrides require architecture review")

    actual = {name: set(edges) for name, edges in sdk["features"].items()}
    if not actual.get("default"):
        actual.pop("default", None)
    for name in sorted(FEATURES.keys() | actual.keys()):
        if FEATURES.get(name) != actual.get(name):
            errors.append(f"feature {name!r} differs from policy")
    return errors


def resolved_violations(metadata, workspace):
    """Verify every foundation package identity in the all-feature resolution.

    Cargo metadata is deliberately not filtered to a host platform: the SDK
    enables all three native Async providers in its complete feature profile.
    A matching package name/version is insufficient if its source differs.
    """
    errors = []
    pins = workspace["workspace"]["dependencies"]
    for facade, expected in FOUNDATIONS.items():
        pin = pins.get(facade, {})
        version = pin.get("version", "") if isinstance(pin, dict) else ""
        if not re.fullmatch(r"=\d+\.\d+\.\d+", version):
            errors.append(f"{facade}: missing exact foundation version")
            continue
        version = version[1:]
        family = {}
        for package in metadata["packages"]:
            name = package["name"]
            if name == facade or name.startswith(f"{facade}-"):
                family.setdefault(name, []).append(package)
        for name in sorted(expected | family.keys()):
            packages = family.get(name, [])
            if name not in expected:
                errors.append(f"{name}: unexpected foundation crate requires review")
            elif len(packages) != 1:
                errors.append(f"{name}: expected one package identity, found {len(packages)}")
            else:
                package = packages[0]
                if package["version"] != version or package.get("source") != REGISTRY:
                    errors.append(
                        f"{name}: expected crates.io {version}, got "
                        f'{package["version"]} from {package.get("source")}'
                    )
    # Every Git-backed family must resolve to the SDK's exact pinned source.
    # A different revision creates distinct Rust types even at equal versions.
    for facade in sorted(PLATFORM_DEPS - FOUNDATIONS.keys()):
        pin = pins.get(facade, {})
        if not isinstance(pin, dict) or not re.fullmatch(r"[0-9a-f]{40}", pin.get("rev", "")):
            errors.append(f"{facade}: missing exact Git revision")
            continue
        rev = pin["rev"]
        expected_source = f"git+{pin['git']}?rev={rev}#{rev}"
        family = {}
        for package in metadata["packages"]:
            name = package["name"]
            if name == facade or name.startswith(f"{facade}-"):
                family.setdefault(name, []).append(package)
        if facade not in family:
            errors.append(f"{facade}: missing resolved facade")
        for name, packages in sorted(family.items()):
            if len(packages) != 1:
                errors.append(f"{name}: expected one package identity, found {len(packages)}")
            for package in packages:
                if package.get("source") != expected_source:
                    errors.append(f"{name}: expected pinned Git source {expected_source}, got {package.get('source')}")
    cap = [p for p in metadata["packages"] if p["name"] == "cap-potentia-core"]
    if len(cap) != 1 or cap[0]["version"] != "0.1.0" or cap[0].get("source") != REGISTRY:
        errors.append("cap-potentia-core: expected one crates.io 0.1.0 identity")
    return errors


def resolved_fixture():
    _, workspace, _ = fixture()
    return {
        "packages": [
            {"name": name, "version": workspace["workspace"]["dependencies"][facade]["version"][1:], "source": REGISTRY}
            for facade, family in FOUNDATIONS.items()
            for name in sorted(family)
        ] + [{"name": "cap-potentia-core", "version": "0.1.0", "source": REGISTRY}] + [
            {"name": name, "version": "0.1.0",
             "source": f"git+https://github.com/F000NKKK/{name}?rev={'a' * 40}#{'a' * 40}"}
            for name in sorted(PLATFORM_DEPS - FOUNDATIONS.keys())
        ],
    }, workspace


def fixture():
    metadata = {
        "workspace_members": ["sdk"],
        "packages": [{
            "id": "sdk", "name": "sdk-lattice",
            "dependencies": [
                {"name": name, "kind": None, "target": None, "optional": True,
                 "uses_default_features": False, "features": [], "rename": None}
                for name in sorted(DEPS)
            ],
            "features": {name: sorted(edges) for name, edges in FEATURES.items()},
        }],
    }
    workspace = {"workspace": {"dependencies": {
        name: {"git": f"https://github.com/F000NKKK/{name}", "rev": "a" * 40,
               "version": "0.1.0", "default-features": False}
        for name in DEPS
    }}}
    for name in ("async-lattice", "mem-materia", "cap-potentia-core", "link-lattice", "ip-lattice"):
        workspace["workspace"]["dependencies"][name] = {
            "version": "=0.5.0", "default-features": False,
        }
    workspace["workspace"]["dependencies"]["cap-potentia-core"]["version"] = "=0.1.0"
    workspace["workspace"]["dependencies"]["link-lattice"]["version"] = "=0.1.0"
    workspace["workspace"]["dependencies"]["ip-lattice"]["version"] = "=0.1.0"
    manifest = {"dependencies": {
        name: {"workspace": True, "optional": True} for name in DEPS
    }}
    return metadata, workspace, manifest


class BoundaryTests(unittest.TestCase):
    def setUp(self):
        self.data, self.workspace, self.manifest = fixture()
        self.sdk = self.data["packages"][0]

    def errors(self):
        return violations(self.data, self.workspace, self.manifest)

    def test_allowed(self):
        self.sdk["features"]["default"] = []
        self.assertEqual(self.errors(), [])

    def test_default_native(self):
        self.sdk["features"]["default"] = ["native-async"]
        self.assertTrue(any("feature 'default'" in e for e in self.errors()))

    def test_platform_strong_forwarding(self):
        self.sdk["features"]["linux"] = ["async-lattice/linux"]
        self.assertTrue(any("feature 'linux'" in e for e in self.errors()))

    def test_platform_does_not_activate_memory(self):
        self.sdk["features"]["linux"].append("mem-materia/native")
        self.assertTrue(any("feature 'linux'" in e for e in self.errors()))

    def test_capability_profile_does_not_enable_native(self):
        self.sdk["features"]["capabilities"].append("memory-runtime-dispatch")
        self.assertTrue(any("feature 'capabilities'" in e for e in self.errors()))

    def test_http_opens_runtime(self):
        self.sdk["features"]["http"].append("runtime")
        self.assertTrue(any("feature 'http'" in e for e in self.errors()))

    def test_dns_opens_tls(self):
        self.sdk["features"]["dns-lattice-tls"].append("tls")
        self.assertTrue(any("feature 'dns-lattice-tls'" in e for e in self.errors()))

    def test_named_backend_wrong_provider(self):
        self.sdk["features"]["https-tls-ring"] = ["https", "tls-lattice/rustls-aws-lc"]
        self.assertTrue(any("feature 'https-tls-ring'" in e for e in self.errors()))

    def test_new_feature_requires_review(self):
        self.sdk["features"]["everything"] = ["http", "tls"]
        self.assertTrue(any("feature 'everything'" in e for e in self.errors()))

    def test_required_dependency(self):
        self.sdk["dependencies"][0]["optional"] = False
        self.assertTrue(any("invalid facade" in e for e in self.errors()))

    def test_upstream_defaults(self):
        self.sdk["dependencies"][0]["uses_default_features"] = True
        self.assertTrue(any("invalid facade" in e for e in self.errors()))

    def test_external_dependency(self):
        dep = copy.deepcopy(self.sdk["dependencies"][0])
        dep["name"] = "tokio"
        dep["kind"] = "dev"
        self.sdk["dependencies"].append(dep)
        self.assertTrue(any("invalid facade" in e for e in self.errors()))

    def test_unpinned_materia_version(self):
        self.workspace["workspace"]["dependencies"]["mem-materia"]["version"] = "0.3.0"
        self.assertTrue(any("exact crates.io release" in error for error in
                            violations(self.data, self.workspace, self.manifest)))

    def test_unpinned_async_version(self):
        self.workspace["workspace"]["dependencies"]["async-lattice"]["version"] = "0.3.0"
        self.assertTrue(any("exact crates.io release" in error for error in self.errors()))

    def test_wrong_git_source(self):
        self.workspace["workspace"]["dependencies"]["http-lattice"]["git"] = "https://example.org/http"
        self.assertTrue(any("canonical pinned" in e for e in self.errors()))

    def test_unpinned_revision(self):
        self.workspace["workspace"]["dependencies"]["http-lattice"]["rev"] = "main"
        self.assertTrue(any("canonical pinned" in e for e in self.errors()))

    def test_member_override(self):
        self.manifest["dependencies"]["async-lattice"]["features"] = ["native"]
        self.assertTrue(any("inherit optional" in e for e in self.errors()))

    def test_workspace_patch(self):
        self.workspace["patch"] = {"crates-io": {"async-lattice": {"path": "local"}}}
        self.assertTrue(any("source overrides" in e for e in self.errors()))

    def test_new_crate(self):
        self.data["workspace_members"].append("extra")
        self.data["packages"].append({"id": "extra", "name": "sdk-extra"})
        self.assertTrue(any("one facade" in e for e in self.errors()))


class ResolvedTests(unittest.TestCase):
    def setUp(self):
        self.data, self.workspace = resolved_fixture()

    def errors(self):
        return resolved_violations(self.data, self.workspace)

    def test_allowed(self):
        self.assertEqual(self.errors(), [])

    def test_release_bump_follows_manifest_and_rejects_stale_backend(self):
        for facade in FOUNDATIONS:
            self.workspace["workspace"]["dependencies"][facade]["version"] = "=0.6.0"
        for package in self.data["packages"]:
            if package["name"] != "cap-potentia-core" and package["source"] == REGISTRY:
                package["version"] = "0.6.0"
        self.assertEqual(self.errors(), [])
        backend = next(p for p in self.data["packages"]
                       if p["name"] == "async-lattice-backend-darwin")
        backend["version"] = "0.5.0"
        self.assertEqual(len(self.errors()), 1)
        self.assertIn("async-lattice-backend-darwin: expected crates.io 0.6.0", self.errors()[0])

    def test_same_version_different_source(self):
        for source in (
            "git+https://github.com/F000NKKK/async-lattice#deadbeef",
            "registry+https://example.invalid/index",
            None,
        ):
            with self.subTest(source=source):
                data, workspace = resolved_fixture()
                package = next(p for p in data["packages"] if p["name"] == "async-lattice-core")
                package["source"] = source
                self.assertTrue(any("expected crates.io" in e for e in
                                    resolved_violations(data, workspace)))

    def test_duplicate_protocol_revision(self):
        package = next(p for p in self.data["packages"] if p["name"] == "ip-lattice")
        self.data["packages"].append({**package, "source": "git+https://github.com/F000NKKK/ip-lattice#deadbeef"})
        self.assertTrue(any("ip-lattice: expected one package identity" in e for e in self.errors()))

    def test_protocol_subcrate_wrong_revision(self):
        self.data["packages"].append({
            "name": "ip-lattice-model", "version": "0.1.0",
            "source": f"git+https://github.com/F000NKKK/ip-lattice?rev={'b' * 40}#{'b' * 40}",
        })
        self.assertTrue(any("ip-lattice-model: expected one package identity" in e for e in self.errors()))

    def test_duplicate_foundation(self):
        package = next(p for p in self.data["packages"] if p["name"] == "mem-materia-core")
        self.data["packages"].append({**package, "version": "0.1.0"})
        self.assertTrue(any("found 2" in e for e in self.errors()))

    def test_duplicate_capability_engine(self):
        package = next(p for p in self.data["packages"] if p["name"] == "cap-potentia-core")
        self.data["packages"].append({**package, "source": None})
        self.assertTrue(any("cap-potentia-core" in e for e in self.errors()))

    def test_missing_platform_provider(self):
        self.data["packages"] = [
            p for p in self.data["packages"] if p["name"] != "async-lattice-backend-windows"
        ]
        self.assertTrue(any("found 0" in e for e in self.errors()))

    def test_wrong_version(self):
        package = next(p for p in self.data["packages"] if p["name"] == "mem-materia-platform")
        package["version"] = "0.2.1"
        self.assertTrue(any("expected crates.io 0.5.0" in e for e in self.errors()))

    def test_unreviewed_family_member(self):
        self.data["packages"].append({
            "name": "async-lattice-backend-extra", "version": "0.3.0", "source": REGISTRY,
        })
        self.assertTrue(any("unexpected foundation crate" in e for e in self.errors()))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--self-test", action="store_true")
    mode.add_argument("--resolved", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        suite = unittest.TestSuite(
            unittest.defaultTestLoader.loadTestsFromTestCase(case)
            for case in (BoundaryTests, ResolvedTests)
        )
        return 0 if unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful() else 1
    if args.resolved:
        with (ROOT / "Cargo.toml").open("rb") as file:
            workspace = tomllib.load(file)
        metadata = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--all-features", "--format-version", "1"],
            cwd=ROOT, text=True,
        ))
        errors = resolved_violations(metadata, workspace)
        if errors:
            print("\n".join(errors), file=sys.stderr)
            return 1
        print("Resolved registry foundations and pinned protocol identities verified.")
        return 0
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        cwd=ROOT, text=True,
    ))
    with (ROOT / "Cargo.toml").open("rb") as file:
        workspace = tomllib.load(file)
    with (ROOT / "crates/sdk-lattice/Cargo.toml").open("rb") as file:
        manifest = tomllib.load(file)
    errors = violations(metadata, workspace, manifest)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"SDK declarations verified: {len(DEPS)} dependencies, {len(FEATURES)} features.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
