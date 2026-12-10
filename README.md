# Arnora Publish

Arnora Publish turns a finished manuscript into files ready to upload: print PDFs for
KDP, IngramSpark, Lulu, Barnes & Noble Press and Draft2Digital, and retail EPUBs tuned
for Kindle, Apple Books, Kobo and Google Play Books.

It does layout only. It never edits your prose: fix the text in Word, Google Docs,
Scrivener or Markdown, then update the book in Arnora Publish.

- **Offline.** No accounts, no cloud, no telemetry. Your books stay on your computer.
- **No AI.** Nothing is generated or rewritten.
- **Free and open source** under the MIT licence.

## What it does

- **Imports** Word (`.docx`, including Google Docs downloads), Markdown and Scrivener 3
  manuscripts, and **updates** the book when you change the manuscript, keeping every
  setting.
- **Print PDFs** for KDP paperback and hardcover, IngramSpark, Lulu, Barnes & Noble
  Press and Draft2Digital Print, with each platform's trims, page limits and margins.
- **Cover spec sheets**: full cover size, spine width and barcode position, with a
  full-size PDF template for your cover designer.
- **Retail EPUB 3**, for every store or tuned for Kindle, Apple Books, Kobo or Google
  Play Books.
- **Preflight** before every export, so a file the platform would reject never leaves.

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

## Licence

MIT. See [LICENSE](LICENSE) and [NOTICE.md](NOTICE.md).
