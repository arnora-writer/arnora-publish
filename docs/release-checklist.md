# Release checklist

Nothing is tagged or released without the owner's go-ahead.

1. **Version.** Set the same version in `package.json`, `src-tauri/Cargo.toml` and
   `src-tauri/tauri.conf.json`. Move the `CHANGELOG.md` section from "unreleased" to
   the date.
2. **Checks.** `npm run check:all`, `npm test -- --coverage`, `npm run test:rust`.
3. **Proofs.** Export a sample book for each print platform you publish to and order a
   printed proof. Run EPUBCheck on each EPUB (the app does this when EPUBCheck is
   installed).
4. **Tag.** `git tag v0.1.0 && git push origin v0.1.0`. The Release Build workflow
   builds the Windows and Linux installers and attaches them to a **draft** GitHub
   release whose notes come from `CHANGELOG.md`.
5. **Mac build.** On a Mac, from the tagged commit: `npm run build:macos`. It builds a
   universal app, ad-hoc signs it and verifies the signature. Upload the `.dmg` from
   `src-tauri/target/universal-apple-darwin/release/bundle/dmg/` to the draft release.
   Never change the `.app` after the build.
6. **Try the installers.** Install each one on a clean machine if you can. On macOS the
   first launch needs **System Settings > Privacy & Security > Open Anyway**; a
   "damaged" message means the signature is broken and the build must not ship.
7. **Publish** the draft release.
