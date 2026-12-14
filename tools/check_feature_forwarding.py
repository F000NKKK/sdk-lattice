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


if __name__ == "__main__":
    main()
