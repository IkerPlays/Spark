# Spark

Open source game engine in Rust (egui + wgpu) for Windows, macOS, Linux, Android and iOS.

## Workflow

- Work directly on `master`.
- Every push meant to be released bumps `version` in `Cargo.toml` (and `Cargo.lock`)
  and sets `package.metadata.spark.channel`: `stable` for a complete, finished
  version; `devbuild` for fixes and small tweaks.
- Version branches `X.Z` are created and updated by CI on stable releases. Do not push them by hand.
- Run `cargo test` before pushing.
- On each release add its entry to `web/changelog.html` (EN and ES) and update `web/roadmap.html`.

## Layout

- `src/` app; UI strings live only in `src/i18n.rs` (English and Spanish).
- `packaging/` per-platform bundles; `.github/workflows/build.yml` builds and releases.
- Release asset names are part of the updater contract (`src/updater.rs`).
- `web/` static site deployed with Netlify (`netlify.toml`), no build step.
