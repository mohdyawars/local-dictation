# CLAUDE.md

Local Dictation is a private push-to-talk dictation app for the macOS menu bar, written in Rust. The user holds
Right or Left ⌘, speaks and releases. TinyASR transcribes the audio on the device, and the text goes into the focused
field.

If `docs/v0.2.md` exists, read it before starting feature work. Do one phase at a time.

## Commands

Rust 1.100.1 with rustfmt and clippy, matching CI. The app needs macOS 14 or later.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked converts_audio                 # one test by name
cargo run -- languages                             # list language codes
cargo run --release -- download en                 # download a language pack
cargo run --release -- transcribe FILE.wav en      # transcribe without the UI
./scripts/package-macos.sh                         # build the app and DMG in dist/
```

For workflow changes, also run `actionlint` and `python3 scripts/check-release-version.py`.

Run the first three commands before saying a change is done.

On Linux, only the command-line tool builds. The macOS modules are not compiled, and clippy fails because
`Catalog::ready` is unused there. A pass on Linux does not prove that macOS code compiles, so say so.

## Code map

| Path                 | Responsibility                                                               |
| -------------------- | ---------------------------------------------------------------------------- |
| `src/main.rs`        | Command-line arguments. Starts the app when there are none                   |
| `src/desktop.rs`     | Menu, settings, recording states, clipboard fallback (macOS only)            |
| `src/platform.rs`    | Shortcut detection, focus and text insertion through Apple APIs (macOS only) |
| `src/audio.rs`       | Microphone, WAV reading, resampling to 16 kHz mono                           |
| `src/models.rs`      | Model download and verification                                              |
| `src/engine.rs`      | Speech recognition and the in-memory model cache                             |
| `src/line_breaks.rs` | Removes line breaks from text headed for a terminal                          |
| `src/recording.rs`   | What happens to a recording when it stops                                    |
| `src/postprocess.rs` | Spoken commands                                                              |
| `src/settings.rs`    | Saved user choices                                                           |
| `assets/models.json` | Pinned model list with sizes and hashes                                      |
| `vendor/tinyasr/`    | Speech engine, an unmodified pinned copy                                     |

**Flow:** hold ⌘ → remember the focused field → record → release → transcribe on a worker thread → check focus again →
insert the text, or paste it and restore the clipboard.

Update this table when you add a module.

## Rules that must not break

**Privacy**

- Never write audio or transcripts to disk or logs, including debug output.
- Downloading models is the only network use. Add no telemetry or cloud calls.
- The keyboard event tap stays listen-only. Never store or log which ordinary keys were pressed.
- Do not read text from other apps unless the user clicks something that clearly asks for it.

**Text insertion**

- Insert only if the original field, in the same process, still has focus. Never activate another app.
- Restore the clipboard only if nothing else changed it.
- If insertion fails, keep the text available through **Copy last dictation**.

**Models**

- Check size and SHA-256 before using a model file. Keep the download and decompression limits.
- Do not change `assets/models.json` without a verified upstream source and a local transcription test.

**Repository**

- Do not edit `vendor/tinyasr/`.
- Do not change version numbers or `CHANGELOG.md`. Release Please manages them.
- Pin GitHub Actions to a full commit SHA and keep permissions minimal. Never use `pull_request_target` to run
  contributed code.
- Never commit model files, recordings, transcripts, credentials or personal paths.

## Code guidelines

- Keep the UI thread free. Loading models, transcribing and downloading belong on worker threads.
- Accessibility objects such as `Focus` stay on the main thread. Pass an ID to workers, as `FocusMarker` does.
- Put logic that does not need macOS in its own portable module with unit tests.
- Return errors with `anyhow` and useful context. Avoid `unwrap()` outside tests.
- Keep `unsafe` code in `platform.rs` where possible, with a `SAFETY:` comment for anything not obvious.
- New settings need a default, so existing `settings.json` files still load.
- Avoid new dependencies. Explain why one is needed before adding it.
- Make the smallest change that solves the problem. Do not reformat or refactor unrelated code.

## Tests

- Add a test for each bug fix and each new rule.
- Tests must not need a microphone, a network connection or downloaded models.
- Use invented text only, never real transcripts.
- Changes to the shortcut, recording or insertion also need a manual check on a Mac: press and release, another key
  while holding, a focus change, and the paste fallback. List these checks for the user. Never claim to have done them.

## Git

- Work on a branch from the latest `upstream/main`, never directly on `main`.
- Use one feature or fix per pull request, with a conventional title such as `fix: keep long recordings`.
- In the description, include the reason, the tests and the privacy impact.
- Update `README.md` when behaviour changes, and `SECURITY.md` when data handling or permissions change.
- Do not push, tag, open a pull request or publish a release unless asked.