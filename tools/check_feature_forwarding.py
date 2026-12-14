#!/usr/bin/env python3
"""Check that integrated facade options map to the pinned Lattice packages."""

import json
import re
import subprocess
from pathlib import Path


WORKSPACE = Path(__file__).resolve().parents[1]
# This marker is selected by supported Tunnel runtime features, never directly.
INTERNAL = {"tunnel-lattice": {"async"}}


def main():
    data = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--all-features"],
        cwd=WORKSPACE,
    ))
    sdk, = (package for package in data["packages"]
            if package["name"] == "sdk-lattice" and package["id"] in data["workspace_members"])
    errors = []
    checked = 0
    switches = [item for group in sdk["features"].values() for item in group]
    for dep in sdk["dependencies"]:
        name = dep["name"]
        if dep["kind"] is not None or not name.endswith("-lattice"):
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
    expected_http = {"async-lattice", "http-lattice", "transport-lattice",
                     "link-lattice", "ip-lattice"}
    for platform, target in targets.items():
        for capability in (None, "http1"):
            features = ",".join(filter(None, (platform, capability)))
            data = json.loads(subprocess.check_output(
                ["cargo", "metadata", "--format-version", "1",
                 "--no-default-features", "--features", features,
                 "--filter-platform", target], cwd=WORKSPACE,
            ))
            sdk, = (p for p in data["packages"]
                    if p["name"] == "sdk-lattice" and p["id"] in data["workspace_members"])
            nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
            names = {package["id"]: package["name"] for package in data["packages"]}
            node = nodes[sdk["id"]]
            direct = {names[dep["pkg"]]: nodes[dep["pkg"]] for dep in node["deps"]}
            expected = expected_http if capability else set()
            assert set(direct) == expected, (features, set(direct), expected)
            public = {platform, "http", "http1"} if capability else {platform}
            assert set(node["features"]) == public, (features, node["features"])
            for name, dependency in direct.items():
                assert platform in dependency["features"], (features, name, dependency["features"])
            if capability and platform == "linux":
                for name in ("async-lattice", "transport-lattice"):
                    assert "native" in direct[name]["features"], (features, name)
    print("Checked platform-only and HTTP/1 feature isolation for Linux, Windows and macOS.")

if __name__ == "__main__":
    main()
    check_platform_selection()
