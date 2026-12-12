# Arnora Publish: project context

Arnora Publish is a **free, open-source, offline desktop app** that turns a finished
manuscript (`.docx`, Markdown or Scrivener) into upload-ready files: print PDFs for KDP
(paperback and hardcover), IngramSpark, Lulu, Barnes & Noble Press and Draft2Digital
Print, and retail EPUB 3 tuned for Kindle, Apple Books, Kobo and Google Play Books.

The full plan and its phases are in `PLAN.md`. Start a phase with "Implement Phase N
from PLAN.md." It succeeds the Arnora Writer fork of Kindling (`arnora-writer/arnora`),
which is the source to port code from; see `NOTICE.md`.

## Product rules (do not break)

- **No AI, no cloud, no accounts, no telemetry.** No network calls for any feature. The
  Tauri capabilities grant no network access; keep it that way.
- **Layout only.** The app never edits prose. Text fixes happen in the source file, then
  the book is updated by re-importing it.
- **No real brand names** for presets, and no real imprint names, pen names or book
  titles anywhere in code, tests or fixtures. Built-in presets are Stargazer, Moonfish,
  Bitterling, Sunfish (large print), Minnow (compact), Lyretail (poetry) and Grayling (nonfiction), ids fixed. Fixtures use fictional names (e.g. Mara Quill, The Lantern
  Ledger, Northlight Books).
- **MIT licence.** Keep Josh Smith's copyright line in `LICENSE`. List anything ported
  from Kindling or Arnora Writer in `NOTICE.md`.
- **Identity.** `productName` is `Arnora Publish`, `identifier` is
  `com.arnorapublish.desktop`, the crate is `arnora_publish`. Versions start at 0.1.0.
- **No updater** unless it points at this repo's releases with this project's own key.
- **Never use Kindling's artwork or Press design system.** The UI uses this app's own
  tokens (`src/app.css`) and, from Phase 3, its own small UI kit.

## Tech stack

Svelte 5 (runes) + TypeScript + Tailwind CSS v4 on Vite; Rust + Tauri 2; SQLite via
`rusqlite` (from Phase 1); Typst for print PDFs, pinned with `=`; Vitest and `cargo test`.

## Where code goes

- `src-tauri/src/db/`: the `.arnorabook` book file, one SQLite database per book.
  `db/mod.rs` opens and creates files (`application_id` stamp, `user_version` schema
  version; bump `SCHEMA_VERSION` and add a migration when a table changes), `db/book.rs`
  holds the manuscript (book, source, chapters, scenes, assets), and `db/publish/` the
  editions, matter, presets, pen names and print flags. Each book keeps its own copy of the
  presets and pen names it uses; the app library shares them between books. Rollback journal, never WAL, so a book stays one file.
- `src-tauri/src/commands/`: Tauri commands. `book.rs` makes, opens and closes book
  files (the open book lives in `state.rs`); `publish/` is the engine (Book IR,
  `print_layout.rs` + Typst PDF, `epub.rs`, `preflight.rs`, `cover_spec.rs`,
  `platform.rs`). `cover_build.rs` + `resources/typst/cover_build.typ` draw the
  wraparound cover from `settings.cover` (art files reach Typst through
  `typst_world::compile_with_files`); every measurement comes from `cover_spec.rs`.
  Sample covers: `ARNORA_SAMPLE_DIR=dir cargo test --lib write_cover_samples -- --ignored`. Every command must also be listed in `generate_handler!` in
  `src-tauri/src/lib.rs`, or it fails only at runtime.
- Page review: preflight `Issue`s carry `page`, `at` (0 to 1 down the trim) and an
  optional `fix` (today only `ornament`, from the scene id that `book.typ` puts on each
  `break` marker). `PrintPreviewPane` draws the markers; the fix writes print flags.
- Pictures and notes: importers store PNG/JPEG pictures in the `assets` table
  (`db::ImportedImage`: id from the bytes' SHA-256, transparent PNGs flattened onto
  white with the `image` crate because PDF/A forbids transparency; `db::sync_assets`
  on import and update). Scene HTML carries `<figure><img src="asset:ID">` and
  `<arnora-note>` (paragraphs split by `<arnora-np/>`); the IR has `Block::Image` and
  `Inline::Note`. `print_layout` numbers notes per chapter, and `PrintDoc.files` hands
  the pictures to Typst. `PresetSettings.notes` picks footnotes or chapter endnotes in
  print; the ebook always uses endnotes. Preflight reads placed images from the Typst
  frames for ppi and colour. A picture alone before any text is the title page by default
  (`DocxOptions.cover_picture`: title_page, cover, page, skip): a `Title` matter item
  whose `content_html` is the figure, which `book.typ` and the EPUB show instead of the
  generated title page. As the cover (and an EPUB's cover-image, always),
  `book.cover_asset_id` (schema 4) names the asset, `PrintInputs.cover` carries it, and
  `epub::read_cover` / `cover_build::read_for` fall back to it when an edition chose no
  art. Pictures in matter `content_html` are kept and placed too; Update manuscript adds
  a picture page whose picture is new to the book (filling an empty title page).
- Series (`db/publish/series.rs`, schema 2): `series` rows live in the app library and
  in each book (synced like pen names, tombstone kind `series`), and `book_series` holds
  the book's series and number. `place_book_in_series` keeps the book's own entry in the
  series' `books` list on every sync. `gather_edition` fills `PrintInputs.series` and
  overwrites the edition's series text with the book's series. `also_by_entries` lists
  the pen name's series then the profile's typed books; `MatterKind::AlsoInSeries`,
  the title page `series_line` and the series newsletter come from the same context.
- Narrator's manuscript (`commands/publish/narration.rs`, `export_narration`): builds
  a script (`Part`s of `Para`s) from any edition's `PrintInputs`, writes
  `NN - Name.txt` files into `<folder>/<title> - narration/` (replacing only files
  named that way) and, if asked, a Word script zipped by hand from fixed OOXML.
- Poetry (`PresetSettings.verse`): the IR keeps blank lines as `Paragraph.gap_before`
  and soft-wrapped Markdown lines as `Inline::SourceLine` (stored as U+2028); prose
  ignores both, and `print_layout` turns verse paragraphs into `PrintBlock::Verse`.
  `run_on_chapters` lets chapters follow on. `large_print` and `compact_margins` feed
  preflight and `Platform::compact_margins`.
- `src-tauri/src/parsers/`: manuscript readers. `docx/` reads `.docx`, Markdown and
  EPUB (`docx/epub.rs`: DRM-free EPUB 2/3 into the same paragraphs; chapters from the
  nav/NCX contents placed as headings 1–3, text headings 4+; matter sections get a
  heading and an `epub:type` hint in `section_roles`, then `parsers::matter` decides;
  schema 3 lets `source.kind` be `epub`),
  `scrivener/` reads Scrivener 3 projects (Draft folder only, honouring "Include in
  Compile"; `rtf.rs` turns `content.rtf` into HTML). All return a `ParsedDocx` (book,
  chapters, scenes, mapping preview); `parsers::parse_manuscript` picks the reader and
  `commands/book.rs` writes the result. Fixtures: `src-tauri/tests/fixtures/` (the
  `.scriv` bundle there is fictional, like every fixture).
  `parsers/matter.rs` guesses which headed sections are front or back matter (title
  page, copyright, dedication, Also by, contents, about the author, newsletter…) from
  heading text, then text, outside the story; it knows no file format, so every reader
  (docx, Markdown, a future EPUB import) shares it. `DocxOptions.section_roles` holds
  the writer's corrections by heading; matter becomes `ParsedDocx.matter` items, and
  Update manuscript adds them only to a book with no matter yet.
- `src-tauri/src/commands/manuscript_update.rs`: Update manuscript. Re-reads the source,
  matches chapters by title, then by place between matched chapters, and scenes the
  same way. Matched rows keep their ids, so print flags stay. Preview before apply.
- Sample outputs for a visual check: `ARNORA_SAMPLE_DIR=dir cargo test --lib
write_samples -- --ignored` (preset PDFs) and `... write_book_file_samples -- --ignored`
  (a book file, PDF and EPUB from the Word fixture).
- `src-tauri/resources/platforms/*.toml`: print platform rules as data, each with a
  source URL and a "checked" date: KDP paperback and hardcover, IngramSpark, Lulu
  paperback and hardcover, B&N Press paperback and hardcover, D2D Print. One
  `EditionKind` per file (`platform::platform_for`); a new kind also needs its entry in
  `EditionKind::ALL` and in `EDITION_KINDS` / `TRIM_SIZES` (`src/lib/workspace/model.ts`).
  Optional keys: `trims`, `bw_only` (colour check), `default_comfort_in` (0 when the
  gutter table is already a recommended total), and in `[cover]` `case_laminate`,
  `hinge_in` and `spine_table` (a page-count table instead of a per-page spine).
  Set `spine_exact = false` unless the spine figure is the platform's own.
  `src-tauri/resources/stores/*.toml`: ebook store profiles (generic, Kindle, Apple
  Books, Kobo, Google Play Books), read by `epub::store_profile` for the edition's
  `settings.ebook.store`. Every limit is optional; a profile checks only what its store
  publishes, and its tweaks (`cover_in_reading_order`, `specified_fonts`) change the
  package. Store problems are preflight warnings, never errors.
  `publish/page_list.rs`: an ebook's print page list. `settings.ebook.page_numbers_from`
  names a print edition; on export (`build_epub_export`, never the preview) it is laid
  out with `page_marks` on, and `book.typ`'s `<pg>` markers (part pages, chapter blocks)
  give each folio's place. `publish/kepub.rs`: the Kobo sideload copy
  (`settings.ebook.kobo_copy`), koboSpans added to the bodies when zipping.
- `src-tauri/src/menu.rs`: the app menu, built once (`install`); `refresh_menu` refills
  Open Recent and enables the book items in place. Clicks reach the frontend as a `menu`
  event (`src/lib/desktop.ts`, which also handles drag and drop); Help items open GitHub
  pages in the browser from Rust. The workspace picks up Update manuscript / Export all
  through `app.workspaceRequest`.
- `src-tauri/src/kindling_derived/`: helpers ported from Kindling, so their origin is
  obvious.
- `src-tauri/src/library/`: the app library (`library.sqlite` in the app-data folder,
  `application_id` "ARNL"): recent books, settings (`settings.rs`, one JSON value), the
  shared preset and pen-name library (`shared.rs`) and the one-time Arnora Writer import
  (`arnora_writer.rs`, reads `com.arnorawriter.app/kindling.db` read-only). Opening or
  making a book syncs it with the library (newest `modified_at` wins; deletions are
  tombstones in `deleted_items` and stay in a book while an edition uses them), and the
  preset and pen-name commands mirror each change (`commands/library.rs`). Built-in
  presets never go into the library. Settings' EPUBCheck path feeds
  `SearchPaths.override_path`; `ARNORA_EPUBCHECK` still wins. Export all is
  `commands/publish/export_all.rs`. Theme: `applyTheme` sets `data-theme` on `<html>`;
  `app.css` keeps the dark tokens in two matching blocks (media query and forced).
  The app runs without it if the folder can't be used.
- `src/lib/`: frontend modules with co-located `*.test.ts`. `ui/` is the app's own UI kit
  (Button, Field, Select, Checkbox, SegmentedControl, Dialog, Notice, Badge, StatGroup),
  built only from the tokens in `src/app.css`; use it before writing a control by hand.
  `api/` wraps the Tauri commands with typed calls, `app.svelte.ts` holds the open book
  and the recent list, and `screens/` holds the Library and import preview. `workspace/`
  is the open book (editions, setup, matter, design, page, previews, preflight, Update
  manuscript), ported from Arnora Writer; its own `.ws-*` classes and variables are in
  `workspace/workspace.css`. `ui/` Field calls `onChange` on every keystroke, and a
  Dialog calls `onClose` once however it closes. Test fixtures (fictional) are in
  `src/test/fixtures.ts` and `src/test/publishFixtures.ts`.
- Book text reaches Typst only as JSON data, never as markup.

## The IPC boundary

Nothing checks Rust and TypeScript against each other at build time.

1. The function has `#[tauri::command]` and is registered in `generate_handler!`.
2. The frontend `invoke("name", { args })` matches the command and argument names.
   Rust `snake_case` arguments arrive as `camelCase` in JS; a mismatch shows up as a
   missing argument, not an error.
3. A Rust `Err` is a rejected promise. **Every `invoke` needs error handling.**
4. Plugin calls need a permission in `src-tauri/capabilities/default.json`.

`npm run dev` runs Vite without the Rust backend; check IPC work with `npm run tauri dev`.

## Commands

```bash
npm run tauri dev | npm run tauri build
npm test                 # vitest
npm test -- --coverage   # with the coverage gate
npm run check            # svelte-check
npm run lint | npm run format | npm run format:check
cd src-tauri && cargo test --all-features
cd src-tauri && cargo clippy --all-targets --all-features -- -D warnings
cd src-tauri && cargo fmt --all
npm run check:all        # what CI checks
npm run verify:macos-signature   # after a macOS build
```

## Conventions

- **Commits:** Conventional Commits, checked by commitlint (hook and CI). Types: `feat`,
  `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`.
  Scope names a product area (`print`, `epub`, `import`, `preflight`, `ui`, `db`), never
  a phase or ticket id. Only `feat` and `fix` reach release notes, so tooling work is
  `chore`, `ci` or `build`.
- **Format with the tools** (`npm run format`, `cargo fmt`), never by hand.
- **Tests are required** for new behaviour. Coverage gate on `src/lib/**/*.ts`:
  statements and lines ≥95%, functions ≥95%, branches ≥80%.
- **Dependencies:** don't add or bump them without saying why in the PR.
- **Pull requests** go to `arnora-writer/arnora-publish` `main`, one branch per PR. Never
  open PRs against Kindling or the old Arnora Writer fork.

## Releases and macOS signing

- `bundle.macOS.signingIdentity` is `"-"` (ad-hoc), so every macOS build signs the whole
  `.app` the same way. Without it, Apple Silicon reports downloaded builds as "damaged".
- Never modify the `.app` after `tauri build`. Build universal binaries with
  `--target universal-apple-darwin`, never with a later `lipo` step.
- `scripts/verify-macos-signature.sh` runs in the Release Build workflow and must pass
  before a macOS build is shared.
- GitHub's hosted macOS runners never pick up this account's jobs, so the macOS job in
  Release Build runs only on a manual dispatch. Mac builds are made locally with
  `npm run build:macos`.
- No tag or GitHub release without the owner's go-ahead.
