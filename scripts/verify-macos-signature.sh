#!/usr/bin/env bash
# Fail if a built Arnora Publish .app (or the .app inside a .dmg) lacks a complete,
# valid code signature. On Apple Silicon an app with a missing or broken signature is
# reported as "damaged" after download, instead of the usual "can't verify the
# developer" prompt that Privacy & Security > Open Anyway clears.
#
# Usage: scripts/verify-macos-signature.sh [path ...]
#   With no arguments it checks every .app and .dmg under src-tauri/target.
#
# Builds are ad-hoc signed (tauri.conf.json: bundle.macOS.signingIdentity = "-").
# `spctl --assess` rejects ad-hoc apps by design, so it is reported but never fails.

set -euo pipefail

if [[ "$(uname)" != "Darwin" ]]; then
  echo "verify-macos-signature: macOS only, skipping." >&2
  exit 0
fi

check_app() {
  local app="$1"
  echo "==> $app"
  codesign --verify --deep --strict --verbose=2 "$app"
  local details
  details=$(codesign --display --verbose=4 "$app" 2>&1)
  echo "$details" | grep -E '^(Identifier|Format|Signature)=|^Sealed Resources' || true
  # codesign prints e.g. "Sealed Resources version=2 rules=13 files=4".
  if ! echo "$details" | grep -q '^Sealed Resources version='; then
    echo "error: $app has no sealed resources; the bundle itself is not signed." >&2
    return 1
  fi
  if echo "$details" | grep -q 'Signature=adhoc'; then
    echo "    ad-hoc signature: valid"
  fi
  spctl --assess --type execute --verbose "$app" 2>&1 | sed 's/^/    spctl (informational): /' || true
}

check_dmg() {
  local dmg="$1" mount
  echo "==> $dmg"
  mount=$(mktemp -d)
  hdiutil attach -nobrowse -readonly -mountpoint "$mount" "$dmg" >/dev/null
  local status=0
  for app in "$mount"/*.app; do
    check_app "$app" || status=1
  done
  hdiutil detach "$mount" >/dev/null
  return $status
}

targets=("$@")
if [[ ${#targets[@]} -eq 0 ]]; then
  while IFS= read -r -d '' path; do targets+=("$path"); done < <(
    find src-tauri/target -path '*/bundle/macos/*.app' -prune -print0 2>/dev/null
    find src-tauri/target -path '*/bundle/dmg/*.dmg' -print0 2>/dev/null
  )
fi

if [[ ${#targets[@]} -eq 0 ]]; then
  echo "error: no .app or .dmg found. Build first: npm run tauri build" >&2
  exit 1
fi

status=0
for target in "${targets[@]}"; do
  case "$target" in
    *.app) check_app "$target" || status=1 ;;
    *.dmg) check_dmg "$target" || status=1 ;;
    *) echo "skipping $target (not .app or .dmg)" ;;
  esac
done

if [[ $status -ne 0 ]]; then
  echo "Signature check FAILED. Rebuild with npm run tauri build; never edit the .app afterwards." >&2
fi
exit $status
