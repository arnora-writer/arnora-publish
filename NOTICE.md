# Notices

Arnora Publish is released under the MIT licence (see `LICENSE`).

## Kindling

Parts of Arnora Publish are derived from [Kindling](https://github.com/smith-and-web/kindling)
v1.4.1, copyright (c) 2025 Josh Smith, MIT licence, by way of the Arnora Writer fork
(`arnora-writer/arnora`, now superseded). Josh Smith's copyright line stays in `LICENSE`
for that reason. Arnora Publish is not affiliated with or endorsed by Kindling.

Carried over so far:

- Tooling: the commitlint, ESLint, Prettier and TypeScript configuration, the git hooks
  in `.githooks/`, and the AppImage repack and check scripts in `scripts/`.
- Kindling helpers, in `src-tauri/src/kindling_derived/`: smart quotes and dash cleanup
  (from `commands/export.rs`), the tolerant HTML event reader and word count (from
  `parsers/html.rs` and `db/writing.rs`), and the line-break control characters (from
  `parsers/xml_text.rs`).
- The publishing engine written for Arnora Writer on top of Kindling: the Book IR, print
  layout and Typst PDF, retail EPUB, EPUBCheck runner, preflight, cover spec, platform
  rules, presets and pen-name profiles (`src-tauri/src/commands/publish/`,
  `src-tauri/src/db/publish/`, `src-tauri/resources/`), and the `.docx` / Markdown
  manuscript reader (`src-tauri/src/parsers/docx/`). Its storage now uses Arnora
  Publish's own book file (`src-tauri/src/db/`) instead of Kindling's projects.

- Kindling's Scrivener reader, in `src-tauri/src/parsers/scrivener/`: the `.scrivx`
  binder parser and the RTF to HTML converter (from `parsers/scrivener.rs`), rebuilt to
  read a Scrivener project as a finished manuscript.

- The Publish workspace screens written for Arnora Writer (book setup, matter, design,
  page, preflight and the print and ebook previews), in `src/lib/workspace/`. They now
  use this app's own UI kit (`src/lib/ui/`) instead of Kindling's Press components.

Kindling's artwork, its Press design system and its app icons are **not** used. The
Arnora mark and app icons in `static/arnora/` and `src-tauri/icons/` are original.

## Libraries

The app is built on open-source libraries, among them Tauri, Svelte, Typst, rusqlite and
the `image`, `zip` and `quick-xml` crates. Each keeps its own licence (MIT, Apache 2.0 or
similar); the full list is in `package.json` and `src-tauri/Cargo.toml`.

## Fonts

The book fonts in `src-tauri/resources/fonts/` (EB Garamond, Cormorant Garamond,
Spectral, Libre Baskerville, Literata) are under the SIL Open Font License 1.1; each
family's licence file sits beside its fonts.
