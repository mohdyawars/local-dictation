#!/usr/bin/env python3
"""Require release-please, Cargo.toml and Cargo.lock to agree."""
import json
import re
import tomllib
from pathlib import Path

root = Path(__file__).resolve().parent.parent
package = tomllib.loads((root / "Cargo.toml").read_text())["package"]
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
print(version)
