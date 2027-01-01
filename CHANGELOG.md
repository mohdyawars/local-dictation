# Changelog

All notable user-facing changes will be documented here. Release Please
prepares future entries from conventional squash-merge commit titles.

## [0.2.0](https://github.com/mohdyawars/local-dictation/compare/v0.1.1...v0.2.0) (2027-01-01)


### Features

* introduce experimental adaptive ASR Rust library ([#13](https://github.com/mohdyawars/local-dictation/issues/13)) ([4b30bc2](https://github.com/mohdyawars/local-dictation/commit/4b30bc27970b8e9b9699346a4a8b2231984fd9df))


### Bug Fixes

* keep long recordings ([#14](https://github.com/mohdyawars/local-dictation/issues/14)) ([8b2f58a](https://github.com/mohdyawars/local-dictation/commit/8b2f58a332783f193c8f2757dc5608d4d0aad353))


### Performance Improvements

* keep models loaded between dictations ([#15](https://github.com/mohdyawars/local-dictation/issues/15)) ([bedac2a](https://github.com/mohdyawars/local-dictation/commit/bedac2a27e5cf0fe80ae007ffe2589737b6ccd70))

## [0.1.1] - Prepared for release

- Native Apple Silicon CI and Intel cross-builds; package both architectures.
- Group compatible dependency updates and retain independent security updates.
- Harden release preparation and validation; add automated version PRs.

## [0.1.0] - Initial preview

- Native Rust macOS dictation and TinyASR integration.
- Verified, downloadable language packs and push-to-talk input.
