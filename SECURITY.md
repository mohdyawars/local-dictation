# Security policy

## Reporting vulnerabilities
Use the repository's **Security → Report a vulnerability** page:
https://github.com/mohdyawars/local-dictation/security/advisories/new

Please report privately with the affected version, a reproducible description,
impact and proposed mitigations if available. Do not include sensitive
recordings, transcripts, clipboard data, tokens or other personal information.

The current early-access release receives fixes as the maintainer has capacity.
There is no guarantee of a response time. Avoid using untested builds in
sensitive environments.

## Design and trust boundary

- Speech inference is performed on-device; model download is the only intended
  runtime network feature. No cloud transcription or telemetry.
- The listen-only event tap receives modifier transitions and an "other key"
  cancellation signal; it does not retain ordinary key codes or text.
- Microphone samples are kept in bounded process memory for at most 120 seconds;
  the app does not save recordings/transcripts to disk. At the limit, on a focus
  change or if the microphone fails, capture stops and the audio already recorded
  is transcribed. Pressing another key discards it.
- The most recent transcript is held in memory for manual recovery. A clipboard
  fallback temporarily copies it to the system pasteboard; clipboard managers
  and system features may observe it. Clipboard restoration is best effort.
- Auto-insertion requires the original focused accessibility element and PID.
  The app never activates a different application to paste. If focus changes
  while recording, the transcript is never inserted and is only offered through
  **Copy last dictation**. Focus is checked about every 250 ms, so audio from
  just after a focus change can be included.
- Text for browsers and web content, including Electron apps, is always
  pasted, because such fields can accept direct insertion and ignore it. This
  uses the clipboard as described above. To recognise web content, the app reads
  the app's bundle ID and the roles of the focused element and its parents, not
  their text.
- If no focused field is found, the app asks the frontmost app to turn on its
  accessibility support. That app may keep it on until it quits.
- Model files are downloaded over HTTPS only from an embedded, versioned
  catalog. Includes exact sizes and SHA-256 checks. Invalid, oversized or
  decompression-limit-exceeding files are rejected; completed downloads are
  moved atomically into the private local data directory. There are no
  downloaded scripts, plugins or executables.
- Loaded models stay in memory for up to 5 idle minutes. Size and SHA-256 are
  checked each time they are loaded from disk, not on each dictation.
- Model parsing relies on the pinned vendored TinyASR engine. A model hash
  proves consistency with a reviewed catalog, not absence of vulnerabilities.
- macOS microphone, accessibility and input-monitoring permissions require
  explicit consent; these are broad permissions. Revoke them when not needed.
- Release checksums detect corruption; authenticity requires a trusted,
  Developer ID-signed and notarized release. Ad-hoc builds are for early testing,
  not a substitute for verified distribution.

## Build and release security

PR build CI uses read-only repository permissions and never receives signing
secrets. CodeQL gets only its required security-event upload permission.
Dependencies are locked, RustSec audits and dependency review run, workflow
files are linted, and action versions are pinned to commit SHAs. Dependabot
proposes updates. Release Please uses job-scoped contents, PR and issue write
permissions on protected main only to prepare release PRs; its GitHub release
creation is disabled. GitHub Actions may create PRs, but this grants no
branch/tag ruleset bypass and the workflow does not approve or merge PRs.
The owner alone creates protected release tags after reviewing CI. Release
builds do not restore PR caches. The release job verifies final DMGs, checksums,
architecture and version, and attests build provenance; the separate publish
job can write release assets only after builds and the audit pass. Developer ID
signing and notarization are still needed for trusted macOS distribution.

## Platform-specific lockfile advisories

Cargo.lock includes target-specific dependencies for platforms that the macOS
application does not build. The GTK dependency chain of the cross-platform
menu/event-loop crates currently brings in `glib` and `memoffset` for Linux;
neither is present in the macOS dependency graph. Keep their Dependabot alerts
open while reviewing a dependency update or removal. Do not dismiss a security
alert merely to make the dashboard green. Check actual target dependency graphs
with `cargo tree --locked --target aarch64-apple-darwin` and
`cargo tree --locked --target x86_64-apple-darwin` before changing supported
platforms.
