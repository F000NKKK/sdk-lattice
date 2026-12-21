#!/usr/bin/env python3
"""Check that integrated facade options map to the pinned Lattice packages."""

import json
import re
import subprocess
import tomllib
from pathlib import Path


WORKSPACE = Path(__file__).resolve().parents[1]
# Legacy upstream runtime adapters are deliberately not exposed by the SDK.
# Remove these exceptions as the owning libraries retire the adapters.
INTERNAL = {
    "dns-lattice": {
        "tokio-runtime", "async-io", "tls-stream", "tls-aws-lc", "tls-ring",
        "dot", "doh", "doq",
    },
}
FORBIDDEN_RUNTIMES = {
    "tokio", "tokio-macros", "tokio-util", "tokio-stream", "tokio-rustls",
    "async-io", "async-std", "smol", "async-executor",
}


def main():
    data = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--all-features"],
        cwd=WORKSPACE,
    ))
    sdk, = (package for package in data["packages"]
            if package["name"] == "sdk-lattice" and package["id"] in data["workspace_members"])
    errors = []
    with (WORKSPACE / "Cargo.toml").open("rb") as source:
        pins = tomllib.load(source)["workspace"]["dependencies"]
    for name in (
        "async-lattice", "link-lattice-model", "mem-materia",
        "mem-materia-core", "mem-materia-platform", "mem-materia-backend-native",
    ):
        options = [package for package in data["packages"] if package["name"] == name]
        if len(options) != 1:
            errors.append(f"{name}: expected one shared package identity, found {len(options)}")
        elif name.startswith("mem-materia") or name == "async-lattice":
            package = options[0]
            version = pins["async-lattice" if name == "async-lattice" else "mem-materia"]["version"]
            if (package["source"] != "registry+https://github.com/rust-lang/crates.io-index"
                    or "=" + package["version"] != version):
                errors.append(f"{name}: expected the shared crates.io release {version}")
    checked = 0
    switches = [item for group in sdk["features"].values() for item in group]
    for dep in sdk["dependencies"]:
        name = dep["name"]
        if dep["kind"] is not None or not (name.endswith("-lattice") or name == "mem-materia"):
            continue
        options = [package for package in data["packages"] if package["name"] == name]
        if len(options) != 1:
            errors.append(f"{name}: expected one package identity, found {len(options)}")
            continue
        if not dep["optional"] or dep["uses_default_features"]:
            errors.append(f"{name}: must remain optional with defaults disabled")
        alias = dep["rename"] or name
        if f"dep:{alias}" not in switches:
            errors.append(f"{name}: missing SDK facade switch")
        upstream = set(options[0]["features"]) - {"default"} - INTERNAL.get(name, set())
        forwarded = {item.split("/", 1)[1] for item in switches
                     if item.split("/", 1)[0].removesuffix("?") == alias and "/" in item}
        missing = upstream - forwarded
        unexpected = forwarded - upstream
        if missing:
            errors.append(f"{name}: missing switches: {', '.join(sorted(missing))}")
        if unexpected:
            errors.append(f"{name}: unsupported switches: {', '.join(sorted(unexpected))}")
        checked += len(upstream)
    # Platform flags are weak forwarding edges: no extra module or optional
    # dependency should become enabled merely by selecting the OS.
    aliases = {dep["rename"] or dep["name"] for dep in sdk["dependencies"]
               if dep["kind"] is None and dep["name"].endswith("-lattice")}
    for platform in ("linux", "windows", "macos"):
        expected = {f"{alias}?/{platform}" for alias in aliases}
        actual = set(sdk["features"].get(platform, []))
        if actual != expected:
            errors.append(f"{platform}: incorrect platform forwarding: {actual ^ expected}")
    guide = (WORKSPACE / "FEATURES.md").read_text(encoding="utf-8")
    described = set(re.findall(r"`([a-z0-9-]+)`", guide))
    undocumented = set(sdk["features"]) - {"default"} - described
    if undocumented:
        errors.append("SDK features missing from FEATURES.md: " + ", ".join(sorted(undocumented)))
    if sdk["features"].get("default"):
        errors.append("SDK defaults must stay empty")
    if errors:
        raise SystemExit("\n".join(errors))
    print(f"Checked {checked} public settings across the integrated Lattice facades.")



def check_platform_selection():
    targets = {
        "linux": "x86_64-unknown-linux-gnu",
        "windows": "x86_64-pc-windows-msvc",
        "macos": "aarch64-apple-darwin",
    }
    profiles = {
        None: (set(), set()),
        "http1": ({"http", "http1"}, {
            "async-lattice", "http-lattice", "transport-lattice", "link-lattice", "ip-lattice",
        }),
        "http3-wire": ({"http", "http3-wire"}, {
            "async-lattice", "http-lattice", "transport-lattice", "link-lattice", "ip-lattice",
        }),
        "http3": ({"http", "http3-wire", "http3"}, {
            "async-lattice", "http-lattice", "transport-lattice", "link-lattice", "ip-lattice",
        }),
        "dns-lattice-doq": ({"dns", "dns-lattice-doq"}, {"dns-lattice"}),
        "dns-lattice-http3": ({"dns", "dns-lattice-http3"}, {"dns-lattice"}),
        "tunnel-pmtu": ({"tunnel", "ip", "tunnel-pmtu"}, {"tunnel-lattice", "cap-potentia-core", "ip-lattice"}),
        "tunnel-ndp": ({"tunnel", "link", "ip", "tunnel-ndp"}, {"tunnel-lattice", "cap-potentia-core", "ip-lattice", "link-lattice"}),
        "net-async": ({"net", "net-async"}, {"net-lattice", "cap-potentia-core"}),
        "tunnel": ({"tunnel"}, {"tunnel-lattice", "cap-potentia-core"}),
    }
    for platform, target in targets.items():
        for capability, (public, expected) in profiles.items():
            features = ",".join(filter(None, (platform, capability)))
            # Metadata's resolve graph can include weak optional edges that
            # are not in the feature-resolved build (Cargo 1.100). Read the
            # actual normal dependency tree for this single target instead.
            view = subprocess.check_output(
                ["cargo", "tree", "--package", "sdk-lattice",
                 "--no-default-features", "--features", features,
                 "--target", target, "--edges", "normal", "--depth", "1",
                 "--prefix", "none", "--format", "{p}\t{f}"], cwd=WORKSPACE,
                text=True,
            )
            root, *children = view.splitlines()

            def entry(line):
                package, selected = line.split("\t", 1)
                return package.split()[0], set(filter(None, selected.split(",")))

            name, sdk_features = entry(root)
            assert name == "sdk-lattice", root
            direct = dict(map(entry, children))
            assert set(direct) == expected, (features, set(direct), expected)
            assert sdk_features == public | {platform}, (features, sdk_features)
            for name, selected in direct.items():
                if name == "cap-potentia-core":
                    assert not selected, (features, name, selected)
                    continue
                assert platform in selected, (features, name, selected)
            if capability == "http1":
                graph = subprocess.check_output(
                    ["cargo", "tree", "-p", "sdk-lattice",
                     "--no-default-features", "--features", features,
                     "--target", target, "--edges", "normal",
                     "--prefix", "none", "--format", "{p}"],
                    cwd=WORKSPACE, text=True,
                )
                packages = {line.split()[0] for line in graph.splitlines()}
                backend = "darwin" if platform == "macos" else platform
                for layer in ("async", "transport"):
                    assert f"{layer}-lattice-backend-{backend}" in packages, (features, packages)
                    for other in {"linux", "windows", "darwin"} - {backend}:
                        assert f"{layer}-lattice-backend-{other}" not in packages, (features, packages)
                assert not packages & FORBIDDEN_RUNTIMES, (
                    features, packages,
                )
            if capability in {"dns-lattice-doq", "dns-lattice-http3"}:
                graph = subprocess.check_output(
                    ["cargo", "tree", "-p", "sdk-lattice",
                     "--no-default-features", "--features", features,
                     "--target", target, "--edges", "normal,build",
                     "--prefix", "none", "--format", "{p}"],
                    cwd=WORKSPACE, text=True,
                )
                quic = {line.removesuffix(" (*)") for line in graph.splitlines()
                        if line.startswith("quic-lattice ")}
                assert len(quic) == 1, (features, quic)
                if capability == "dns-lattice-http3":
                    assert any(line.startswith("http-lattice-http3 ") for line in graph.splitlines()), (features, graph)
                packages = {line.split()[0] for line in graph.splitlines()}
                assert not packages & (FORBIDDEN_RUNTIMES | {
                    "quinn", "quinn-proto", "quinn-udp", "hyper", "rustls",
                }), (features, packages)
            if capability in {"tunnel", "tunnel-pmtu", "tunnel-ndp"}:
                selected = direct["tunnel-lattice"]
                assert "async" in selected and "tun-rs" not in selected, (features, direct)
                graph = subprocess.check_output(
                    ["cargo", "tree", "-p", "sdk-lattice",
                     "--no-default-features", "--features", features,
                     "--target", target, "--edges", "normal",
                     "--prefix", "none", "--format", "{p}"],
                    cwd=WORKSPACE, text=True,
                )
                packages = {line.split()[0] for line in graph.splitlines()}
                backend = "darwin" if platform == "macos" else platform
                assert {
                    f"tunnel-lattice-backend-{backend}",
                    f"async-lattice-backend-{backend}",
                } <= packages, (features, packages)
                assert not packages & (FORBIDDEN_RUNTIMES | {"tun-rs"}), (features, packages)
        # Even enabling all public SDK options must not introduce another runtime.
        graph = subprocess.check_output(
            ["cargo", "tree", "-p", "sdk-lattice", "--all-features",
             "--target", target, "--edges", "normal,build,dev",
             "--prefix", "none", "--format", "{p}"],
            cwd=WORKSPACE, text=True,
        )
        packages = {line.split()[0] for line in graph.splitlines()}
        assert not packages & FORBIDDEN_RUNTIMES, (platform, packages & FORBIDDEN_RUNTIMES)
    print("Checked platform selection and runtime isolation on Linux, Windows and macOS.")

if __name__ == "__main__":
    main()
    check_platform_selection()
