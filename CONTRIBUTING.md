# Contributing

1. Fork the repository and create a feature branch.
2. Install Rust 1.100.1 (with rustfmt and clippy) and Xcode command-line tools.
3. Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked`.
4. For macOS UI changes, test both press/release behavior and pasting into a separate app, including focus changes and keyboard shortcuts.
5. Open a pull request with the motivation, tests, and privacy impact. Keep PRs small, and discuss larger changes in an issue first.
6. Use a conventional PR title such as `feat: add hotkey customization`, `fix: restore input focus`, `docs: clarify model setup` or `chore: update CI`. The maintainer uses that title as the squash commit message. Release Please prepares the version and changelog separately; do not change versions in ordinary PRs.

Contributions are licensed under Apache-2.0. Preserve upstream notices and
never include model weights, microphone recordings, clipboard contents,
personal paths, credentials, or private transcripts.

Only the repository owner (@mohdyawars) merges pull requests or publishes
releases. Passing CI checks are required; a review request does not grant
merge permissions. The owner can review changes and squash-merge them once
ready. Do not add auto-merge bots or write-access collaborators.

Changes to the model catalog require upstream provenance, matching compression
and engine formats, pinned hashes and sizes, and local inference testing.
Changes to CI must keep minimum permissions and pin third-party actions by
full commit SHA. Do not use pull_request_target to execute contribution code.

For CI changes, run `actionlint` and `python3 scripts/check-release-version.py`
(Python 3.11+ is only needed for CI/release tooling, not the application).
The automation prepares release PRs only; it cannot merge or create protected
release tags. The owner approves CI and merges, then tags the reviewed commit.
