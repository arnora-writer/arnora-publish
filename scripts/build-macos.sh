#!/usr/bin/env bash
# Build the macOS installer on your own Mac, the same way the Release Build workflow
# would: a universal (Apple Silicon + Intel) app, ad-hoc signed, then checked so a
# "damaged" build can't slip out.
#
# Usage: npm run build:macos            universal .app and .dmg
#        npm run build:macos -- --native   this Mac's architecture only (faster)
#
# Output: src-tauri/target/<target>/release/bundle/{macos,dmg}/

set -euo pipefail
cd "$(dirname "$0")/.."

if [[ "$(uname)" != "Darwin" ]]; then
  echo "build-macos: run this on a Mac." >&2
  exit 1
fi

for tool in node npm cargo rustup xcrun; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "build-macos: '$tool' is missing. See README.md > Building on a Mac. (Just installed Rust? Run: source \"\$HOME/.cargo/env\")" >&2
    exit 1
  fi
done

# A Homebrew `rust` install puts its own, often older, cargo ahead of rustup's.
cargo_path=$(command -v cargo)
if [[ "$cargo_path" != "$HOME/.cargo/bin/cargo" ]]; then
  echo "build-macos: cargo comes from $cargo_path, not rustup." >&2
  echo "  If that's Homebrew's Rust, remove it: brew uninstall rust" >&2
  echo "  then open a new Terminal window (or run: source \"\$HOME/.cargo/env\")." >&2
  exit 1
fi
rustup toolchain install stable --profile minimal >/dev/null

# Say what is being built, so an old checkout can't pass for the latest app.
if git rev-parse --git-dir >/dev/null 2>&1; then
  branch=$(git rev-parse --abbrev-ref HEAD)
  echo "build-macos: building $branch at $(git log -1 --format='%h %s')"
  if git fetch --quiet origin main 2>/dev/null; then
    behind=$(git rev-list --count HEAD..origin/main)
    if [[ "$behind" != "0" ]]; then
      echo "build-macos: warning: this checkout is $behind commit(s) behind origin/main." >&2
      echo "  For the latest app run: git checkout main && git pull" >&2
    fi
  fi
  if [[ -n "$(git status --porcelain --untracked-files=no)" ]]; then
    echo "build-macos: note: there are uncommitted changes in this checkout." >&2
  fi
fi

args=(--target universal-apple-darwin)
if [[ "${1:-}" == "--native" ]]; then
  args=()
else
  rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
fi

npm ci
npx tauri build "${args[@]}"
bash scripts/verify-macos-signature.sh

echo
echo "Done. Installers:"
find src-tauri/target -path '*/release/bundle/dmg/*.dmg' -o -path '*/release/bundle/macos/*.app' -prune | sed 's/^/  /'
