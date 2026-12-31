#!/usr/bin/env python3
"""Require the desktop release version and each independent Cargo lock to agree."""
import json
import re
import tomllib
from pathlib import Path

root = Path(__file__).resolve().parent.parent
root_manifest = tomllib.loads((root / "Cargo.toml").read_text())
package = root_manifest["package"]
version = package["version"]
lock = tomllib.loads((root / "Cargo.lock").read_text())
local_versions = [
    item["version"]
    for item in lock["package"]
    if item["name"] == package["name"] and "source" not in item
]
manifest_version = json.loads((root / ".release-please-manifest.json").read_text())["."]

if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
    raise SystemExit(f"Unsupported release version: {version}")
if local_versions != [version] or version != manifest_version:
    raise SystemExit(
        f"Version mismatch: Cargo.toml={version}, Cargo.lock={local_versions}, "
        f"release manifest={manifest_version}"
    )
# The Rust release-please strategy bumps workspace members too. Keep the
# experimental crate independent of the desktop release version.
library = root / "crates" / "asr-adaptive"
library_manifest = tomllib.loads((library / "Cargo.toml").read_text())
library_package = library_manifest["package"]
library_lock = tomllib.loads((library / "Cargo.lock").read_text())
library_versions = [
    item["version"]
    for item in library_lock["package"]
    if item["name"] == library_package["name"] and "source" not in item
]
if (
    root_manifest.get("workspace", {}).get("members")
    or "workspace" not in library_manifest
    or any(item["name"] == library_package["name"] for item in lock["package"])
):
    raise SystemExit("Desktop and ASR library must remain independent Cargo workspaces")
if library_versions != [library_package["version"]]:
    raise SystemExit(
        f"ASR library version mismatch: Cargo.toml={library_package['version']}, "
        f"Cargo.lock={library_versions}"
    )
print(version)
