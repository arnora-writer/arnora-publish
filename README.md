<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="static/arnora/arnora-icon-reversed.svg" />
    <img src="static/arnora/arnora-icon.svg" alt="" width="140" />
  </picture>
</p>

<h1 align="center">Arnora Publish</h1>

<p align="center">
  <strong>Turn a finished manuscript into files ready to upload.</strong><br />
  Print PDFs and retail EPUBs for self-publishing, made on your own computer.
</p>

<p align="center">
  <a href="https://github.com/arnora-writer/arnora-publish/releases/latest">Download</a> ·
  <a href="#what-it-does">Features</a> ·
  <a href="docs/user-guide.md">User guide</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="docs/release-checklist.md">Release checklist</a>
</p>

<p align="center">
  <a href="https://github.com/arnora-writer/arnora-publish/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/arnora-writer/arnora-publish/actions/workflows/ci.yml/badge.svg?branch=main" /></a>
  <a href="https://github.com/arnora-writer/arnora-publish/actions/workflows/release-build.yml"><img alt="Release Build" src="https://github.com/arnora-writer/arnora-publish/actions/workflows/release-build.yml/badge.svg" /></a>
  <a href="https://github.com/arnora-writer/arnora-publish/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/arnora-writer/arnora-publish?label=version&sort=semver" /></a>
  <a href="LICENSE"><img alt="Licence: MIT" src="https://img.shields.io/badge/license-MIT-green" /></a>
  <img alt="Platforms: macOS, Windows, Linux" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey" />
  <a href="https://v2.tauri.app"><img alt="Built with Tauri 2" src="https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white" /></a>
  <a href="https://svelte.dev"><img alt="Svelte 5" src="https://img.shields.io/badge/Svelte-5-FF3E00?logo=svelte&logoColor=white" /></a>
  <a href="https://typst.app"><img alt="Typst" src="https://img.shields.io/badge/PDF-Typst-239DAD?logo=typst&logoColor=white" /></a>
</p>

---

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/workspace-dark.png" />
    <img src="docs/images/workspace-light.png" alt="An open book in Arnora Publish: the KDP paperback edition's Book setup on the left and a two-page spread of the print preview on the right." width="900" />
  </picture>
</p>

Arnora Publish turns a finished manuscript into files ready to upload: print PDFs for
KDP, IngramSpark, Lulu, Barnes & Noble Press and Draft2Digital, and retail EPUBs tuned
for Kindle, Apple Books, Kobo and Google Play Books.

It does layout only. It never edits your prose: fix the text in Word, Google Docs,
Scrivener or Markdown, then update the book in Arnora Publish.

- **Offline.** No accounts, no cloud, no telemetry. Your books stay on your computer.
- **No AI.** Nothing is generated or rewritten.
- **Free and open source** under the MIT licence.

## What it does

- **Imports** Word (`.docx`, including Google Docs downloads), Markdown, Scrivener 3
  and EPUB (without DRM) manuscripts, with pictures, captions, footnotes and endnotes, and **updates** the book
  when you change the manuscript, keeping every setting.
- **Print PDFs** for KDP paperback and hardcover, IngramSpark, Lulu, Barnes & Noble
  Press and Draft2Digital Print, with each platform's trims, page limits and margins.
- **Seven built-in designs**: three novel styles (Stargazer, Moonfish, Bitterling),
  Grayling for nonfiction, Sunfish for large print, Minnow for small trims and Lyretail
  for poetry, each one adjustable. Poetry layout, large print and compact margins can be
  switched on for any design.
- **Wraparound print covers** built from your front art, with back text, spine and the
  barcode area left clear, plus cover spec sheets with a full-size template.
- **Retail EPUB 3**, for every store or tuned for Kindle, Apple Books, Kobo or Google
  Play Books, with optional print page numbers and a Kobo sideload copy.
- **Series and pen names** shared between books: the title page series line, Also by,
  Also in this series, copyright and newsletter pages fill themselves in.
- **Narrator's manuscript**: the book as text files, one per chapter with credits, and an
  optional Word script, ready for an audiobook narrator.
- **Preflight** before every export, with problems marked on the page in the preview, so
  a file the platform would reject never leaves.
- **Export all** writes every edition, cover and ebook into one folder in one go.

See the [user guide](docs/user-guide.md) to get started, and [CHANGELOG.md](CHANGELOG.md)
for what's in each release.

## Installing

Download the installer for your system from the
[releases page](https://github.com/arnora-writer/arnora-publish/releases):

- **Windows:** the `.msi` or `-setup.exe`. Windows SmartScreen may warn that the app is
  unrecognised, because it isn't code-signed: choose **More info > Run anyway**.
- **Linux:** the `.AppImage` (make it executable and run it), `.deb` or `.rpm`.
- **macOS:** the `.dmg`, then see below.

### macOS

Builds are ad-hoc signed but not notarised by Apple, so the first launch shows a warning
that macOS can't verify the developer:

1. Open the `.dmg` and drag **Arnora Publish** to Applications.
2. Open it once. When macOS refuses, open **System Settings > Privacy & Security**,
   scroll down and choose **Open Anyway** next to Arnora Publish.

If macOS instead says the app **is damaged**, that build's signature is broken; please
report it. As a last resort you can clear the download flag in Terminal:

```bash
xattr -dr com.apple.quarantine "/Applications/Arnora Publish.app"
```

## Building on a Mac

GitHub's hosted Mac machines don't pick up this project's builds, so the macOS installer
is built on your own Mac. One-time setup, in Terminal:

```bash
xcode-select --install                                   # Apple's command line tools
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Rust (press Enter for defaults)
source "$HOME/.cargo/env"                                # use Rust in this Terminal window
brew install node@22 && brew link --overwrite --force node@22   # or the installer from nodejs.org
rustup --version && cargo --version && node --version    # all three should answer; Node v22
```

Then, from a checkout of this repository:

```bash
npm run build:macos              # universal app for Apple Silicon and Intel Macs
npm run build:macos -- --native  # only this Mac's chip, faster
```

The script builds, ad-hoc signs and checks the app. The `.dmg` ends up in
`src-tauri/target/universal-apple-darwin/release/bundle/dmg/` (or
`src-tauri/target/release/bundle/dmg/` with `--native`).

## Developing

Requirements: Node 22, Rust (stable), and on Linux the WebKitGTK 4.1 development
packages (`libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`).

```bash
npm install            # also enables the git hooks in .githooks/
npm run tauri dev      # run the app
npm run tauri build    # build installers for this platform
npm test               # frontend tests
npm run test:rust      # Rust tests
npm run check:all      # types, formatting and lint, as CI runs them
npm run verify:macos-signature   # after a macOS build: fail if the signature is broken
```

Releases follow [docs/release-checklist.md](docs/release-checklist.md).

## How it's built

The badges at the top name the main building blocks:

- **Tauri 2** makes it a small desktop app for macOS, Windows and Linux. It uses the
  computer's own web view for the window, with the heavy work in Rust.
- **Svelte 5** draws the screens: the library, the book workspace and the dialogs.
- **Typst** is the typesetting engine that lays out the pages and writes the print
  PDFs. It runs inside the app, so no other software is needed.

## Licence

MIT. See [LICENSE](LICENSE) and [NOTICE.md](NOTICE.md).
