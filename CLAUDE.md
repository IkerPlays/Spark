# Spark

Open source game engine in Rust (egui + wgpu) for Windows, macOS, Linux, Android and iOS.

## Workflow

- Work directly on `master`.
- Pushes do not build. To build and release, put `[release]` in the message of the last
  commit of the push (or run the workflow by hand from GitHub).
- Every push meant to be released bumps `version` in `Cargo.toml` (and `Cargo.lock`)
  and sets `package.metadata.spark.channel`: `stable` for a complete, finished
  version; `devbuild` for fixes and small tweaks.
- Version branches `X.Z` are created and updated by CI on stable releases. Do not push them by hand.
- Run `cargo test` before pushing.
- On each release add its entry to the changelog section of `web/index.html` (EN and ES) and update its roadmap section.
  The release notes are taken from that entry, so the release fails without it.

## Layout

- `src/` app; UI strings live only in `src/i18n.rs` (English, Spanish, French, Italian and German).
- `packaging/` per-platform bundles; `.github/workflows/build.yml` builds and releases.
- Release asset names are part of the updater contract (`src/updater.rs`).
- `web/` static site deployed with Netlify (`netlify.toml`), no build step. One `index.html`,
  one `<section class="page" data-route>` per URL; no other HTML files.
