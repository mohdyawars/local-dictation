# Vendored TinyASR

Unmodified Rust engine, headers, license, README, and Cargo manifest from:
https://github.com/dkaraush/tinyasr/tree/c2e03f26442ab2e4b9e14c3919a85eede2f86d84

The cited revision declares Apache-2.0 in both Cargo.toml and LICENSE.
The registry's historical tinyasr 0.1.0 release declares a different license;
we use the specifically identified GitHub revision instead.

The source is vendored to avoid fetching the upstream Git repository's large
model blobs during each build. No model binaries are included. To update, review
the upstream commit, licensing, source diff, model format compatibility, and
inference tests. Preserve the original license, notices and attributions.
