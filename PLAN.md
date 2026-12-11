# Arnora Publish: plan for a standalone publishing app

_Drafted 2026-12-10. Replaces the "Kindling fork" approach in `arnora-publish-plan.md` for everything after Arnora Writer 0.1.0._

## 1. What changes, in one paragraph

Arnora Writer is today a Kindling fork with a Publish workspace bolted on. Arnora Publish keeps only that workspace and its engines (Book IR, Typst print PDF, retail EPUB, preflight, cover spec, presets, pen names, `.docx` / Markdown import), adds Scrivener import, more print platforms (Lulu, Barnes & Noble Press, Draft2Digital Print) and store-tuned ebooks (Kindle, Apple Books, Kobo, Google Play Books), and drops everything about writing: outlines, beats, the TipTap editor, characters, snapshots, sync, review, Plottr / yWriter / Longform / novelWriter import and Kindling's own export. It lives in a new, clean repository with no Kindling git history.

The promise stays the same: **no AI, no cloud, no accounts, no telemetry, works offline, MIT licensed, layout only (never prose editing).**

## 2. Your decisions (2026-12-10)

| Question | Decision |
|---|---|
| Inputs | `.docx` (Word, Google Docs download), Markdown, **and Scrivener**. Kindling project import is dropped (a Kindling user can export `.docx` or Markdown). |
| Name | Full rename to **Arnora Publish**. |
| Repository | **Clean new repo**, no Kindling history. |
| Extra platforms | Lulu, B&N Press, Draft2Digital Print, Kindle-tuned EPUB, and EPUB checks for Apple Books, Kobo and Google Play Books. |

### Do you need a new GitHub repo for a full rename? Yes, here's why

You *could* rename `arnora-writer/arnora` in place, but GitHub would still show it as "forked from smith-and-web/kindling", it would carry all of Kindling's history, and pull requests would keep offering Kindling as a base (the thing you've been careful to avoid). Since you chose a clean start, the cleanest route is:

1. **You create** a new, empty, non-fork repo, e.g. `arnora-writer/arnora-publish` (public or private, your choice; no README so the first push is clean). I can only create private repos from here, so it's quicker if you do it on github.com.
2. I push a fresh first commit built from the current fork's Publish code (Phase 0 below).
3. Once Arnora Publish reaches its first release, **archive** `arnora-writer/arnora` (Settings > Archive). It stays readable as the record of where the code came from, and nothing new goes there. Arnora Writer 0.1.0 has never been tagged, so I'd suggest not tagging it at all.

## 3. What carries over, what goes

### Carries over (moved, then cleaned up)

| Area | From the fork | Notes |
|---|---|---|
| Book IR | `commands/publish/ir.rs` | Reads a new, lean manuscript store instead of Kindling's project/chapter/scene/beat tables. |
| Print PDF | `typst_world.rs`, `print_pdf.rs`, `print_layout.rs`, `resources/typst/book.typ`, `cover.typ` | Typst stays pinned with `=` (0.15.1). Book text still reaches Typst only as JSON. |
| EPUB | `epub.rs`, `epubcheck.rs` | Becomes one core writer plus per-store profiles (section 6). |
| Preflight, cover spec, platforms | `preflight.rs`, `cover_spec.rs`, `platform.rs`, `resources/platforms/*.toml` | Edition "kind" becomes a platform id string, so new platforms are data, not code. |
| Presets, pen names, matter | `db/publish/*` (presets, pen_name_profiles, editions, matter_items, scene_print_flags) | Stargazer, Moonfish, Bitterling keep their names and fixed ids. |
| Importers | `parsers/docx/*`, `docx_import.rs` | Plus Scrivener (below). |
| Helpers from Kindling | `export::transform_text_in_context` (smart quotes, dashes), `parsers/html.rs`, `parsers/xml_text.rs`, Scrivener's `parse_scrivener_bundle` and `rtf_to_html` | Copied into the new crate under a `kindling_derived/` folder so the MIT origin stays obvious. No more "don't change their behaviour" rule: they become ours. |
| Fonts | Bundled OFL book fonts (with licences) | Unchanged. |
| UI | `src/lib/components/publish/*` | Becomes the main app, not a workspace inside another app. |

Roughly 10,000 lines of Rust Publish code come across; around 55,000 lines of Kindling Rust and most of the 93 Svelte components are left behind.

### Left behind

Outline/beat views, the TipTap editor and editorial workspace, characters, locations, tags, custom fields, snapshots, revisions, archive, search, sessions/writing stats, sync and reference copy, Plottr / yWriter / Longform / novelWriter / Markdown-outline import, Kindling's DOCX/Scrivener/Markdown export, the Send Feedback code, the i18n catalogs and `brand()` rename hooks, the blacksmith config, the Kindling CHANGELOG, and every "kindling" name (crate, `KINDLING_DATA_DIR`, `.kindling-*` formats).

### Licence

Keep MIT. `LICENSE` keeps Josh Smith's copyright line next to Arnora Publish's, because the derived helpers and the Publish code's structure come from Kindling. Add a short `NOTICE.md` listing what came from Kindling v1.4.1 and the font licences.

**One open risk: the Press design system.** The Press Svelte components and tokens arrived inside Kindling's MIT repo, but Press's own repository and its artwork grant no clear licence, and they carry Kindling's visual identity. My recommendation is to replace Press with a small Arnora Publish UI kit (about 12 components: Button, Field, Select, Checkbox, SegmentedControl, Tabs, Dialog, Menu, Notice, Panel, Progress, Icon), on Tailwind v4 with our own tokens. That removes the licensing question and gives the app its own look. It's a few days of work in Phase 3.

## 4. Architecture

### 4.1 One book, one file

Kindling keeps every project in one app database. For a publishing tool, a **book file** fits better: `My Book.arnorabook`, a single SQLite file you can keep next to the manuscript, back up, or move between computers. The app keeps a small list of recent books in its app-data folder.

Inside a book file:

| Table | Holds |
|---|---|
| `book` | Title, subtitle, series, language, pen-name profile, schema version |
| `source` | Where the manuscript came from (path, type, file hash, import mapping) so it can be **re-imported** |
| `chapters` | Order, title, kind (part, chapter, front/back matter), print flags |
| `sections` | The scenes inside a chapter, with cleaned HTML in the subset `ir.rs` already understands |
| `presets`, `editions`, `matter_items`, `pen_name_profiles`, `scene_print_flags` | As today, minus the Kindling foreign keys |
| `assets` | Cover images, ornaments, author photo, stored as blobs so the book file is self-contained |

Presets and pen-name profiles are also kept in a small app-level library so a new book can pick them up; the book file gets its own copy so it renders the same on any computer.

### 4.2 Re-import is a first-class feature

With no editor, every typo fix happens in Word, Google Docs, Scrivener or your Markdown, then you choose **Update manuscript**. The app re-reads the source, matches chapters by heading and position, keeps all layout settings and per-chapter flags, and shows a short diff ("3 chapters changed, 1 added") before applying. This was deferred in Phase 5; here it becomes core.

### 4.3 Scrivener import

Reuse the fork's `parse_scrivener_bundle` and `rtf_to_html`, but read it as a manuscript, not an outline:

- Binder folders become parts or chapters, text documents become sections, following the Draft / Manuscript folder only.
- Respect Scrivener's "Include in Compile" checkbox.
- Show the same mapping preview as the `.docx` dialog (what became a chapter, what was skipped) before importing.
- Fixtures: a small fictional `.scriv` bundle, never one of your real books.

### 4.4 Screens

1. **Start / Library**: recent books, New book from file (`.docx`, `.md`, `.scriv`), Open book.
2. **Book workspace**: today's Publish sections (Book setup, Matter, Design, Page, Preflight) with the live print and ebook previews.
3. **Editions panel**: one row per target (e.g. "KDP paperback 6x9", "Lulu hardcover", "Kindle EPUB"), each with its own preflight status and an Export button. **Export all** writes every edition plus cover-spec sheets into one folder.
4. **Pen names** and **Settings** (theme, default folder, EPUBCheck path).

## 5. Print platforms

Each platform is one TOML in `resources/platforms/`, with sources and a "checked on" date, as today. Numbers below are what I found on 2026-12-10; each one gets re-checked against the platform's own help page when its TOML is written.

| Platform | Formats | What I found | To confirm when building |
|---|---|---|---|
| KDP paperback / hardcover | Existing | Existing TOMLs | Nothing new |
| IngramSpark | Existing | Existing TOML | Nothing new |
| **Lulu** | Paperback (perfect bound), hardcover (casewrap) | 0.125" bleed; 0.5" safety from trim; gutter by page count: none under 60, 0.125" for 61–150, 0.5" for 151–400, 0.625" for 401–600, 0.75" over 600. Upload PDF at exact trim or full-bleed size; cover separate. | Trim list, page limits per binding, spine formula (Lulu's own cover calculator) |
| **Barnes & Noble Press** | Paperback, hardcover | Fiction trims 4x6 through 6.14x9.21 (incl. 5x8, 5.5x8.5, 6x9); 18–800 pages; cream 50 lb, white 50/70 lb, groundwood 38 lb. | Margins and bleed (not in the article I read), which trims allow hardcover, spine formula |
| **Draft2Digital Print** | Paperback only | Trims 5x8, 5.25x8.5, 5.5x8.5, 6x9, 7.5x9.25, 8.5x11; 64–740 pages; black-and-white interior only; prints through Ingram's network. | Whether D2D accepts your own interior PDF or only builds its own from the ebook. If it doesn't accept a PDF, Arnora Publish offers a D2D-tuned EPUB and cover spec instead. |

Cover spec sheets: KDP paperback stays exact. Lulu, B&N and D2D spines are shown as **labelled estimates** with a link to the platform's own template generator, as Ingram is today, unless the platform publishes its formula.

New preflight checks: colour images in a black-and-white edition (D2D, B&N groundwood), page count against each platform's limits, trim allowed for the chosen binding, and gutter against Lulu's table.

## 6. Store-tuned EPUBs

One EPUB core, several store profiles. Each profile is a TOML (`resources/stores/*.toml`) with small package tweaks plus store-specific preflight checks. Most books will produce one file that passes everywhere; the profile mostly changes the checks and the cover handling.

| Store | Tweaks | Checks |
|---|---|---|
| **Kindle (KDP ebook)** | EPUB 3 with nav TOC and landmarks; body text left at reader defaults (no fixed body font size, colour or line height); drop-caps and small caps as styling that degrades safely; cover image kept out of the reading order. | Cover image size and ratio per KDP cover guidelines, every chapter in the TOC, no unsupported CSS, file size. Preview hint: open in Kindle Previewer (a local app, not a network call). |
| **Apple Books** | `com.apple.ibooks.display-options.xml` with `specified-fonts` true when fonts are embedded; package version 3.0; optional print `page-list` from the print edition's page numbers. | Cover at least 1400 px on the short side, RGB; interior images under 5.6 megapixels; every file in the manifest; UTF-8; no leading/trailing spaces in metadata; meaningful `alt` text. |
| **Kobo** | Cover in its own XHTML page with `<img>` (not a CSS background); `<meta name="cover">`; footnotes as `epub:type="footnote"` / `"endnote"`; optional `.kepub.epub` copy for sideload testing. | Cover ratio near 3:4, each XHTML file under 10 MB, every referenced font embedded. |
| **Google Play Books** | EPUB 3 (3.3 preferred); sample-start marker after front matter where the format allows. | Only GIF/JPEG/PNG/SVG images, SVG under 3200 px, no JavaScript or multi-column layout, EPUBCheck clean. |
| **Generic retail / Draft2Digital ebook** | Today's retail EPUB | Today's checks |

EPUBCheck stays optional and local (a Java tool you point the app at), never a web service.

## 7. Phases

Each phase is one PR to the new repo, from its own branch, with tests. Estimates are working days with Claude Code.

| Phase | Scope | Est. |
|---|---|---|
| **0. New repo** | You create the empty repo. I scaffold a fresh Tauri 2 + Svelte 5 app: `productName` "Arnora Publish", identifier `com.arnorapublish.desktop`, crate `arnora_publish`, version 0.1.0, MIT `LICENSE` + `NOTICE.md`, `CLAUDE.md` with the standing rules, CI (format, lint, clippy, tests), commitlint. No updater, no feedback, no network permissions in capabilities. | 1 |
| **1. Engine port** | Move IR, Typst, EPUB, preflight, cover spec, platforms, presets, pen names, fonts and templates. New book-file schema (4.1). Copy the Kindling-derived helpers. Port the existing Rust tests and make them pass against the new store. | 3–4 |
| **2. Importers** | `.docx` and Markdown (moved), Scrivener (new, 4.3), and **Update manuscript** re-import (4.2). | 3–4 |
| **3. App shell and UI kit** | Library, Book workspace, Editions panel, Pen names, Settings. Own UI kit replacing Press (section 3). Vitest tests with coverage gates. | 4–5 |
| **4. Print platforms** | Lulu, B&N Press, D2D Print TOMLs, cover specs and preflight (section 5). Sample PDFs for each. | 2–3 |
| **5. Store EPUBs** | Kindle, Apple, Kobo, Google profiles and checks (section 6). Sample EPUBs, EPUBCheck run on your Mac. | 2–3 |
| **6. Release** | Branding and icons, consistent macOS signing (section 8), Windows and Linux installers, README and a short user guide, tag v0.1.0 after your go-ahead. Archive the old fork. | 2 |

About 17–22 working days in total. Phases 4 and 5 are independent of each other once Phase 3 lands.

**Your data from Arnora Writer.** Arnora Publish uses a new identifier, so it gets its own data folder and won't see Arnora Writer's test projects. Since everything comes from a source file, the easy path is to re-import the manuscripts. If you've built presets or pen-name profiles you want to keep, I can add a one-time "Import from Arnora Writer" for those in Phase 3; say if you want it.

## 8. Release: consistent macOS ad-hoc signing

**The problem.** PR 7's macOS build opened, but the latest one showed "Arnora Writer is damaged and can't be opened". On Apple Silicon every app must carry a valid code signature. Right now `tauri.conf.json` has `"signingIdentity": null`, so the only signature is the one the Rust linker happens to put on the main binary. Whether the finished `.app` ends up with a complete, valid signature then depends on how it was built (local vs CI, arm64 vs universal, files touched after bundling). When it doesn't, a downloaded copy shows "damaged" instead of the normal "unidentified developer" warning.

**The fix, built in from Phase 0:**

1. Set `bundle.macOS.signingIdentity` to `"-"` in `tauri.conf.json`. Tauri's docs describe this as ad-hoc signing for Apple Silicon, where all downloaded apps need a signature. The bundler then signs the whole `.app` the same way on every build.
2. Never change the `.app` after the bundler signs it (no post-build copying of resources or `Info.plist` edits). If a step has to, re-sign with `codesign --force --deep --sign - "Arnora Publish.app"`.
3. Add a CI step on the macOS job, and a line in the release checklist for local builds: `codesign --verify --deep --strict --verbose=2` on the `.app`, failing the build if the signature is invalid. `spctl --assess` will still say "rejected" (expected without an Apple Developer ID), but the signature itself must verify.
4. Build universal (arm64 + x86_64) through Tauri's own `--target universal-apple-darwin`, never by gluing binaries together with `lipo` afterwards, which breaks the signature.
5. README install note: on first launch macOS will say it can't verify the developer. Open **System Settings > Privacy & Security** and choose **Open Anyway** (macOS 15 removed the old right-click > Open shortcut). As a last resort, `xattr -dr com.apple.quarantine "/Applications/Arnora Publish.app"`.
6. Optional later: an Apple Developer ID ($99/year) plus notarization removes the warning entirely. The release workflow already has the place for those secrets.

**CI runners.** GitHub's macOS runners never picked up jobs on the fork. A normal (non-fork) repo should behave like any other repo, so Phase 0 re-tests this; until it works, the Mac build stays a local `npm run tauri build` on your Mac.

Also from the fork's release notes: drop the updater signing and `latest.json` steps from the release workflow entirely.

## 9. Standing rules carried into the new repo's `CLAUDE.md`

- No AI, no cloud, no accounts, no telemetry, no network calls for core features.
- Layout only: never edit prose. Fixes happen in the source, then Update manuscript.
- No real publishing brand names, imprint names, pen names or book titles in presets, tests or fixtures. Presets are Stargazer, Moonfish, Bitterling.
- Platform rules live in TOML with a source link and checked date.
- Typst crates pinned with `=`; book text reaches Typst only as JSON.
- PRs only to the Arnora Publish repo, one branch per PR. Never to Kindling.
- No tag or release without your go-ahead.

## 10. Later ideas (not in v1)

The post-0.1.0 phases (7 onwards) are in [`docs/roadmap.md`](docs/roadmap.md).

Large-print editions, IngramSpark-specific ebook, audiobook script export, fixed-layout EPUB for illustrated books, EPUB import (re-layout an existing ebook), and a PDF/X-1a output if a printer asks for it.

## Sources

- Lulu, interior margins and gutter: https://help.lulu.com/en/support/solutions/articles/64000255590
- Barnes & Noble Press, trim sizes and paper: https://help-press.barnesandnoble.com/hc/en-us/articles/5358034341275-Trim-Sizes-and-Paper-Stock
- Draft2Digital Print basics: https://draft2digital.com/blog/d2d-print-masterclass-1-d2d-print-basics/
- KDP EPUB help: https://kdp.amazon.com/en_US/help/topic/GULSQMHU5MNH4EZM
- Apple Books Asset Guide: https://help.apple.com/itc/booksassetguide/en.lproj/static.html
- Kobo EPUB spec: https://github.com/kobolabs/epub-spec
- Google Play Books EPUB files: https://support.google.com/books/partner/answer/3316879
- Tauri macOS code signing (ad-hoc): https://v2.tauri.app/distribute/sign/macos/
