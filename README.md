# Local Dictation

Private, native macOS push-to-talk dictation, powered by [TinyASR](https://github.com/dkaraush/tinyasr), using [model packs hosted by TelegramMessenger on Hugging Face](https://huggingface.co/TelegramMessenger/TinyASR).

An independent, open-source, offline alternative to dictation apps such as [Wispr Flow](https://wisprflow.ai/).
Hold a Command key, speak, and release to insert speech in your focused text field.
The engine and desktop application are written in Rust. No Python, Node.js,
browser server, cloud account, API key, or per-minute fee.

> Early access: the recognition engine and core behavior are tested, but
> macOS permissions, clipboard behavior and the global shortcut still need
> broader hands-on testing across applications and hardware. Do not rely on it
> for critical workflows yet.

## Experimental adaptive ASR library

[asr-adaptive](crates/asr-adaptive/README.md) is an opt-in Rust crate for
context vocabulary selection, explicit correction feedback, and reproducible
baseline-versus-biased evaluation. It currently uses TinyASR as its first
backend. It does **not** change the installed app's dictation behavior or
claim measured recognition improvements yet. The crate has its own Cargo
version and lockfile; desktop releases do not bump it.

Contributions are welcome: especially consented, redistributable test
utterances, domain terminology, and carefully measured error cases.

## Install (macOS 14+)

1. Open [GitHub Releases](https://github.com/mohdyawars/local-dictation/releases).
   Choose the **arm64** DMG for Apple Silicon (M1 and newer), or **x86_64** for an Intel Mac.
2. Open the DMG, drag **Local Dictation** to Applications, then open it.
   The microphone icon and "Dictate" appear in the menu bar.
3. Click the icon and choose **Download / verify selected language** (English
   is selected by default). Alternatively, choose a language in **Language**.
   A language pack plus shared models normally takes roughly 30–40 MiB.
4. In the menu's **Permissions**, request Input Monitoring and open
   Accessibility settings, then allow Local Dictation. When the microphone
   is first opened, allow microphone access. macOS can require quitting and
   reopening the app after changing permissions.
5. Click a text field in any application; hold **Right Command ⌘** for a
   moment, speak, then release. The menu bar shows Listening and Working.
   Switch to the left Command key under **Hold to dictate** if preferred.

Normal Command shortcuts are not suppressed; pressing another key cancels the
current recording and discards it.

- **Focus change:** recording stops at once. The text is never inserted, even if
  you return to the field. Use **Copy last dictation** and paste manually.
- **120-second limit:** recording stops and the text is inserted if the original
  field still has focus.
- **Microphone disconnects:** what was captured is transcribed, and inserted if
  the original field still has focus.

If insertion is unavailable, use **Copy last dictation**.
In terminals, in editors with a built-in terminal (such as VS Code and Cursor)
and in apps that cannot be identified, line breaks are replaced with spaces.
Disable a conflicting dictation shortcut in other applications.

### Spoken commands

Turn on **Spoken commands (English)** in the menu; it is off by default and works
when the language is `en`.

| Say | Result |
| --- | --- |
| "make new line" | Line break |
| "make new paragraph" | Blank line |
| "make bullet point" | New line starting with `- ` |
| "scratch that" | Deletes the previous sentence of this dictation |

The "make" phrases count wherever they appear, so saying one as ordinary speech
triggers it. "Scratch that" counts only when the engine puts punctuation around
it; otherwise the words are typed as spoken. Commands never change text already
in the app. Terminals still receive one line.

**Signing status:** without the maintainer's Apple Developer ID certificate and
notarization credentials, the release pipeline produces ad-hoc signed preview
builds. macOS Gatekeeper may block these downloaded builds. Prefer building
from the reviewed source until a signed/notarized build is available. Do not
disable Gatekeeper or bypass organizational security requirements.

## Language packs

The in-app installer downloads and verifies the selected language model
automatically. The bundled catalog contains 37 model packs and 94 recognition
codes (including script/dialect variants), from English, Hindi, Urdu, French,
German and Spanish to Japanese, Chinese, Arabic and many others. Pack language
coverage is from the upstream catalog, not accuracy tested in every language.

The command-line interface works without the menu:

```sh
# From a downloaded application:
BIN="/Applications/Local Dictation.app/Contents/MacOS/local-dictation"
"$BIN" languages
"$BIN" download en
"$BIN" download hi
"$BIN" download ur
"$BIN" transcribe /path/to/recording.wav en
```

To import existing files without re-downloading, use:

```sh
"$BIN" import en /path/to/tinyasr/models
```

The directory must contain the matching compressed ASR pack and shared
`silero_vad.onnx.gz` and `tinypar.tpar.gz`. The app deliberately rejects
different model revisions or mismatched hashes, even if the filenames match.
For manual downloads, find the names, SHA-256, size and revision in
[assets/models.json](assets/models.json); retrieve the exact files from the
[upstream TinyASR model repository](https://huggingface.co/TelegramMessenger/TinyASR/tree/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models).

Packs are cached in
`~/Library/Application Support/Local Dictation Rust/models`.
Once installed, recognition works offline. Delete that directory to remove
packs (with the app quit); settings are stored separately. No audio is cached.

## Build from source

Requirements: macOS 14+, Rust 1.100.1, and Xcode command-line tools.
The command-line WAV transcription is portable Rust; other OS GUIs are not
implemented or tested. On supported macOS builds:

```sh
git clone https://github.com/mohdyawars/local-dictation.git
cd local-dictation
rustup toolchain install 1.100.1 --profile minimal --component rustfmt,clippy
rustup override set 1.100.1
cargo test --locked
cargo build --release --locked
scripts/package-macos.sh
```

Open `dist/Local Dictation.app` to use the locally built app.
Release builds from the same bundle identifier may still need permissions
renewed if their signing identity changes.

### How it works

```mermaid
flowchart LR
  A[Hold selected Command key] --> B[Capture focused field]
  B --> C[CoreAudio: bounded in-memory PCM]
  C --> D[Release, limit, focus change or microphone loss]
  D --> E[Resample to 16 kHz mono]
  E --> F[TinyASR: local native inference]
  F --> G{Same focused field?}
  G -->|Yes| H["Accessibility insert or temporary paste"]
  G -->|No| I[Manual copy from menu]
```

Language installation is separate from recognition. Pinned gzip model files
are checked by size and SHA-256 before use. There is no speech upload and no
analytics. See [SECURITY.md](SECURITY.md) for limitations, including clipboard
fallback and accessibility permissions.

## Project structure

| Path | Responsibility |
| --- | --- |
| `src/desktop.rs` | Native menu, settings, permission flow and recording lifecycle |
| `src/platform.rs` | macOS shortcut and accessibility FFI |
| `src/recording.rs` | What happens to a recording when it stops |
| `src/engine.rs` | Speech recognition and the in-memory model cache |
| `src/settings.rs` | Saved user choices |
| `src/postprocess.rs` | Spoken commands |
| `src/line_breaks.rs` | Removes line breaks from text headed for a terminal |
| `src/audio.rs` | Microphone capture, WAV input, mono conversion, resampling |
| `src/models.rs` | Model verification and installation |
| `assets/models.json` | Fixed upstream model catalog |
| `vendor/tinyasr/` | Pinned upstream Apache-2.0 Rust engine |
| `scripts/package-macos.sh` | App bundle and DMG packaging |
| `.github/workflows/` | CI, security audit and release automation |

## Releases and contribution

CI runs formatting, Clippy, native Apple Silicon unit tests, Intel cross-builds
(including compile-only tests), bundle checks, workflow validation, dependency review, RustSec audits and
CodeQL scanning of Rust and GitHub Actions on contributions. Both architectures are packaged on one Apple Silicon macOS
runner (`macos-26`), with native ARM64 testing prioritized. The Intel tests
are compile-checked there; execution testing on Intel hardware remains separate. A maintainer-created
version tag triggers macOS DMG builds,
SHA-256 checksums, verified disk-image contents, build provenance attestations
and a GitHub prerelease. No signing credentials are exposed to pull-request CI.
The maintainer alone controls merging and releasing. Changes to version numbers
and changelogs are prepared by Release Please; see [Release process](#release-process).
Routine Dependabot updates are grouped monthly (Cargo patches, compatible
GitHub Actions minor/patch updates). Security updates remain enabled and grouped
independently. Breaking upgrades are reviewed manually.

For a smoother public install, the release workflow supports Apple Developer
ID signing and notarization. The owner must first configure the following
repository Actions secrets: `APPLE_CERT_BASE64` (Developer ID Application
PKCS#12), `APPLE_CERT_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`,
`APPLE_APP_PASSWORD` (app-specific password), and `APPLE_TEAM_ID`.
All or none must be configured. Only tagged release packaging reads them.
After a signed and notarized release, a Homebrew cask is a sensible next step.

Contributions are welcome! Read [CONTRIBUTING.md](CONTRIBUTING.md) and
[SECURITY.md](SECURITY.md).

### Release process

We use conventional squash-merge titles (e.g. `feat: add a dictionary`,
`fix: restore focus`, `chore: update CI`). Do not bump versions in ordinary
contribution PRs. Release Please prepares a release PR updating Cargo.toml,
Cargo.lock, the release manifest and [CHANGELOG.md](CHANGELOG.md). The owner
reviews CI and squash-merges the release PR. If its CI is waiting for approval,
approve the Actions run in GitHub first.

The owner then creates an immutable tag on the reviewed commit on main.
This deliberate approval gate avoids storing a personal GitHub token or
allowing bots to create release tags. The release workflow builds and
publishes both DMGs after validation. For the already prepared first version,
0.1.1, run the following **after** merging the automation PR and checking CI:

```sh
git fetch origin main --tags
git switch main
git pull --ff-only origin main
version="$(python3 scripts/check-release-version.py)"
git tag -a "v$version" -m "Release v$version"
git push origin "refs/tags/v$version"
```

Do not move or reuse a release tag. Release Please waits for the current
version's owner-created tag before proposing the next release; it runs on
subsequent main pushes and can be dispatched manually from **Actions →
Prepare release**. The release workflow creates a prerelease automatically;
do not create an empty release manually. Verify downloaded artifacts using
their SHA-256 checksums and, with GitHub CLI,
`gh attestation verify <installer.dmg> --repo mohdyawars/local-dictation`.
Provenance complements, but does not replace, Developer ID signing and notarization.

## License and acknowledgments

Apache-2.0. The pinned [TinyASR engine](https://github.com/dkaraush/tinyasr/tree/c2e03f26442ab2e4b9e14c3919a85eede2f86d84)
is vendored unmodified with its original license. TinyASR model files are
provided by the upstream authors through Hugging Face, not redistributed here.
See upstream terms and notices when using models. Local Dictation is an
independent project and is not affiliated with, sponsored by, or endorsed by
TinyASR, Telegram, or Wispr Flow. Product names are used only to identify the
referenced project or product.
