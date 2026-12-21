#!/usr/bin/env python3
"""Check that dependencies pulled in for implementation don't open SDK APIs."""

import json
from pathlib import Path
import subprocess
import tempfile


SDK = Path(__file__).resolve().parents[1] / "crates" / "sdk-lattice"
LOWER = {"async-lattice", "transport-lattice", "ip-lattice", "link-lattice"}


def check(root, feature, facade, hidden, expected):
    project = root / feature
    project.mkdir()
    src = project / "src"
    src.mkdir()
    manifest = project / "Cargo.toml"
    extra = {"runtime", "transport", "ip", "link", "tls", "http", "quic"}
    if feature == "http3-wire":
        extra.add("http3")
    for explicit in (False, True):
        switches = [feature] + (sorted(extra - {feature}) if explicit else [])
        manifest.write_text(
            '[package]\nname = "sdk-visibility-probe"\nversion = "0.0.0"\nedition = "2024"\n'
            f'[dependencies]\nsdk-lattice = {{ path = {json.dumps(str(SDK))}, '
            f'default-features = false, features = {json.dumps(switches)} }}\n'
        )
        source = src / "lib.rs"
        source.write_text(f"pub use sdk_lattice::{facade};\n")
        cmd = ["cargo", "check", "--manifest-path", str(manifest), "--target-dir", str(root / "target")]
        visible = subprocess.run(cmd, capture_output=True, text=True)
        assert visible.returncode == 0, visible.stdout + visible.stderr
        if explicit and feature == "dns-lattice-doq":
            source.write_text(r'''
use sdk_lattice::{
    protocols::{
        dns::{core::Result, model::Message, server::RequestHandler,
              upstream::resolve_lattice_doq_on_connection},
        quic::platform::Connection,
    },
    runtime::runtime::timer::Clock,
};
use std::time::Duration;

pub async fn client_query(
    connection: &impl Connection,
    clock: &impl Clock,
    query: &Message,
    timeout: Duration,
) -> Result<Message> {
    resolve_lattice_doq_on_connection(connection, clock, timeout, query).await
}

pub async fn server_exchange(
    handler: &RequestHandler,
    connection: &impl Connection,
    clock: &impl Clock,
    timeout: Duration,
) -> Result<bool> {
    handler.serve_lattice_doq_exchange(connection, clock, timeout).await
}
'''.lstrip())
            composed = subprocess.run(cmd, capture_output=True, text=True)
            assert composed.returncode == 0, composed.stdout + composed.stderr
        if not explicit:
            meta = subprocess.check_output(
                ["cargo", "metadata", "--format-version", "1", "--manifest-path", str(manifest)],
                text=True,
            )
            data = json.loads(meta)
            package = next(p for p in data["packages"] if p["name"] == "sdk-lattice")
            node = next(n for n in data["resolve"]["nodes"] if n["id"] == package["id"])
            deps = {d["name"].replace("_", "-") for d in node["deps"]}
            assert expected <= deps, f"{feature} missing private dependencies {expected - deps}"
            assert {module.rsplit("::", 1)[-1] for module in hidden}.isdisjoint(node["features"]), (feature, node["features"])
        source.write_text("".join(f"pub use sdk_lattice::{module};\n" for module in hidden))
        result = subprocess.run(cmd + ["--message-format=json"], capture_output=True, text=True)
        if explicit:
            assert result.returncode == 0, result.stdout + result.stderr
        else:
            errors = [
                item["message"]
                for line in result.stdout.splitlines()
                if (item := json.loads(line)).get("reason") == "compiler-message"
                and (item["message"].get("code") or {}).get("code") == "E0432"
            ]
            assert result.returncode != 0 and len(errors) == len(hidden), result.stdout + result.stderr
            lines = {span["line_start"] for error in errors for span in error["spans"] if span["is_primary"]}
            assert lines == set(range(1, len(hidden) + 1)), errors



def check_complete_facade(root):
    project = root / "complete"
    (project / "src").mkdir(parents=True)
    facades = {
        "runtime": "runtime",
        "transport": "network::transport",
        "link": "network::link",
        "ip": "network::ip",
        "net": "network::net",
        "tunnel": "network::tunnel",
        "dns": "protocols::dns",
        "http": "protocols::http",
        "tls": "protocols::tls",
        "quic": "protocols::quic",
        "flow": "policy::flow",
    }
    manifest = project / "Cargo.toml"
    manifest.write_text(
        '[package]\nname = "sdk-full-probe"\nversion = "0.0.0"\nedition = "2024"\n'
        f'[dependencies]\nsdk-lattice = {{ path = {json.dumps(str(SDK))}, '
        f'default-features = false, features = {json.dumps(list(facades))} }}\n'
    )
    source = project / "src/lib.rs"
    source.write_text("".join(f"pub use sdk_lattice::{path};\n" for path in facades.values()))
    cmd = ["cargo", "check", "--manifest-path", str(manifest), "--target-dir", str(root / "target")]
    result = subprocess.run(cmd, capture_output=True, text=True)
    assert result.returncode == 0, result.stdout + result.stderr
    source.write_text("pub use sdk_lattice::{http, ip, flow};\n")
    result = subprocess.run(cmd, capture_output=True, text=True)
    assert result.returncode != 0 and "E0432" in result.stderr, result.stdout + result.stderr


def main():
    with tempfile.TemporaryDirectory(prefix="lattice-visibility-") as tmp:
        root = Path(tmp)
        stack = ["runtime", "network::transport", "network::ip", "network::link"]
        check(root, "http", "protocols::http", stack, LOWER)
        check(root, "http1", "protocols::http::http1", stack, LOWER)
        check(root, "http3-wire", "protocols::http::http3_wire::ControlOpening",
              stack + ["protocols::quic", "protocols::http::http3"], LOWER)
        check(root, "http3", "protocols::http::http3::Http3Client",
              stack + ["protocols::quic", "protocols::tls"], LOWER)
        check(
            root, "https", "protocols::http",
            stack + ["protocols::tls"], LOWER | {"tls-lattice"},
        )
        check(
            root, "dns-lattice-http", "protocols::dns",
            stack + ["protocols::tls", "protocols::http"],
            LOWER | {"tls-lattice", "http-lattice"},
        )
        check(
            root, "https-tls-ring", "protocols::http::https::ring",
            stack + ["protocols::tls"], LOWER | {"tls-lattice"},
        )
        check(
            root, "http2-server",
            "protocols::http::http2::server::{serve_one_until, serve_sequential_until}",
            stack + ["protocols::tls"], LOWER,
        )
        check(
            root, "dns-lattice-http2", "protocols::dns::server::NativeDohListenerSettings",
            stack + ["protocols::tls", "protocols::http"],
            LOWER | {"tls-lattice", "http-lattice"},
        )
        check(
            root, "dns-lattice-doq",
            "protocols::dns::upstream::{LatticeDoqBackend, LatticeDoqConfig, resolve_lattice_doq_on_connection}",
            stack + ["protocols::quic", "protocols::tls", "protocols::http"],
            {"dns-lattice"},
        )
        check(
            root, "dns-lattice-http3",
            "protocols::dns::upstream::{DohMethod, LatticeDoh3Transport}",
            stack + ["protocols::quic", "protocols::tls", "protocols::http"],
            {"dns-lattice"},
        )
        check(root, "quic", "protocols::quic", stack, LOWER)
        for feature in ("quic-tls-ring", "quic-tls-aws-lc"):
            check(
                root, feature, "protocols::quic::platform::packet::RustlsPacketSealer",
                stack + ["protocols::tls", "protocols::http"], LOWER,
            )
        check_complete_facade(root)
    print("Private SDK dependencies remain hidden unless their own features are selected.")


if __name__ == "__main__":
    main()
