# Arnora Publish roadmap after 0.1.0

The first plan (`PLAN.md`, phases 0 to 6) shipped as v0.1.0. This roadmap picks up at
Phase 7 and turns the post-0.1.0 ideas into phases, in the order agreed on 2026-12-10.

Start a phase with "Implement Phase N from docs/roadmap.md." Each phase is one PR (or a
few small ones) to `main`, from its own branch, with tests and sample outputs, like the
phases before it.

## Decisions behind this order (2026-12-10)

1. **Book features come first.** Public-release polish (website, notarisation) comes last.
2. **No Apple Developer account yet.** Mac builds stay ad-hoc signed, so people still see
   the one-time "Open Anyway" step. Notarisation is an optional phase for later.
3. **The cover builder makes a full wraparound print cover PDF**, not just a template.
4. **No update check inside the app.** A Help menu item opens the releases page in the
   browser, so the app itself never goes online.
5. **A small website on GitHub Pages**, served from this repo, no hosting cost.

## Rules every phase keeps

- Offline only. No AI, no cloud, no accounts, no telemetry, no network calls. The Tauri
  capabilities stay free of network access; opening a link in the system browser is the
  only outward step, and only when the user clicks it.
- Layout only. The app never changes the author's words. Every new export reads the Book
  IR, and fixes still happen in the source file, then Update manuscript.
- No real publishing brands, imprints, pen names or book titles in presets, tests or
  fixtures. New presets get invented names, like Stargazer, Moonfish and Bitterling.
- Platform rules stay in TOML with a source link and a "checked" date.
- A schema change bumps `SCHEMA_VERSION` and adds a migration, so 0.1.0 book files open.
- Mac builds stay local (`npm run build:macos`); GitHub's macOS runners don't run jobs on
  this account.

## Overview

| Phase | What you get | Est. (days) | Release |
|---|---|---|---|
| **7. Quick wins** | App menu with New, Open and Open Recent; drag a manuscript or book onto the window; Help menu links; the three deferred EPUB extras | 2–3 | 0.2.0 |
| **8. Cover builder** | A print-ready wraparound cover PDF from your front art, spine text and back blurb | 4–5 | 0.2.0 |
| **9. Page review** | Preflight problems shown on the pages in the spread preview, with jump-to-page | 2 | 0.2.0 |
| **10. More designs** | Large print, a compact preset for small trims, and a poetry preset | 3–4 | 0.3.0 |
| **11. Nonfiction basics** | Images, footnotes or endnotes, and block quotes in print and EPUB | 4–5 | 0.3.0 |
| **12. Series** | Shared matter, an automatic "Also by" list and series numbering across books | 3–4 | 0.3.0 |
| **13. Narrator manuscript** | A clean chapter-per-file export for narrators and audiobook producers | 1–2 | 0.3.0 |
| **14. Website** | A GitHub Pages site with screenshots, a feature list and download buttons | 1–2 | with 0.3.0 |
| **15. Mac notarisation** *(optional)* | No macOS security warning at all | 1, plus Apple's wait | when you have an account |

About 21–28 working days for phases 7 to 14. Phases 10, 12 and 13 don't depend on each
other, so their order can change. Phase 11 changes the Book IR, so it goes before any
phase that adds new IR content after it.

## Phase 7: Quick wins

**Status:** built (2026-12-11). The bodymatter landmark already existed in 0.1.0; this
phase added the EPUB 2 `<guide>` that Google Play Books reads for its sample start.

**Scope**

- **App menu.** A native menu (Tauri `Menu`) with File: New Book from Manuscript…, Open
  Book…, Open Recent (from the app library's recent list), Close Book, Export All; and the
  usual Edit and Window menus. Keyboard shortcuts: Cmd/Ctrl+N, Cmd/Ctrl+O, Cmd/Ctrl+W.
  Menu events call the same frontend actions the Library buttons use.
- **Drag and drop.** Drop a `.docx`, `.md` or `.scriv` onto the window to start a new
  book with the import preview; drop an `.arnorabook` to open it. Dropping a manuscript
  while a book is open offers Update manuscript instead. Uses Tauri's window drag-drop
  event, so no new capability is needed.
- **Help menu.** "Check for Updates" and "Release Notes" open the GitHub releases page in
  the system browser; "User Guide" opens `docs/user-guide.md` on GitHub. This uses the
  opener plugin scoped to those URLs only; the app makes no request itself.
- **EPUB extras deferred from Phase 5:**
  - *Kobo sideload copy:* an optional extra `.kepub.epub` with Kobo's span markup, for
    people who copy books straight onto a Kobo. The store upload stays a normal EPUB.
  - *Print page numbers for Apple Books:* when a print edition exists, add an EPUB 3
    `page-list` and page-break markers taken from that edition's layout, so readers can
    match page numbers with the paperback.
  - *Where the book opens:* a `bodymatter` landmark at chapter one, so stores that start
    samples or "Start reading" there skip the front matter.

**Effort:** 2–3 days. **Depends on:** nothing.

## Phase 8: Cover builder

**Scope**

- A **Cover** section in each print edition. Inputs: front cover image, optional back
  image or background colour, back-cover blurb (plain text, set as you typed it), spine
  title and author (and an optional spine logo image), and an author photo.
- Output: **one wraparound PDF** at the exact full size the cover spec already works out
  (bleed, back, spine, front, plus hinge and wrap for case laminate hardcovers), built in
  Typst from a new `cover_build.typ`, reusing `cover_spec.rs` for every measurement.
- The **barcode area** is kept clear and left blank. KDP prints its own barcode there;
  for IngramSpark and others the user adds their barcode before upload. The cover spec
  sheet already says where it goes.
- **Checks in preflight:** image resolution at print size (warn under 300 ppi), images
  that don't reach the bleed, spine text when the spine is too narrow for it (KDP: no
  spine text under 79 pages), text inside the safe margins, and colour space notes.
- Preview in the workspace with the trim, spine and safe-area lines shown (toggleable),
  and an export next to the interior PDF. Export all includes the cover.
- Spine width follows the page count, so the cover updates when the interior changes.
- Sample covers for every print platform in `/mnt/project-files/arnora-publish/phase8/`.

**Status:** built (2026-12-11). The preview always shows the guides (they never reach
the exported PDF), rather than a toggle. Preflight checks resolution, crop, CMYK, spine
text, an estimated spine and whether the back text fits; a missing front image is an
error. Text inside the safe area is kept by layout rather than checked.

**Effort:** 4–5 days. **Depends on:** nothing (cover spec is already in place).
**Open point:** front art is an image the author supplies; the app doesn't design
covers or place title text on the front, since most authors' front art already has it.
Front title text can be a later option if you want it.

## Phase 9: Page review

The print preview already shows single pages and two-page spreads. This phase puts the
layout problems on them.

**Scope**

- Preflight's page findings (the `<pf>` markers: a heading alone at a page foot, a widow
  or orphan line, a short last page, a scene break at a page top) shown as small markers
  on the page they're on.
- Clicking a preflight item jumps the preview to that spread, and the markers can be
  filtered or hidden.
- A "problems only" step-through (next / previous problem).
- Keep-together fixes already live in print flags; the marker offers them where they fit
  ("Keep this heading with the next page").

**Status:** built (2026-12-11). Issues carry `at` (how far down the page) and an
optional `fix`. The one fix the existing print flags can make is the scene-break
ornament, so that is the one offered; headings are already kept with their next line,
and a short last page is a text problem. Widow and orphan lines aren't checked yet (the
template controls them), so they have no markers.

**Effort:** 2 days. **Depends on:** nothing; nicer after Phase 8 so the cover preview
can share the viewer.

## Phase 10: More designs

**Scope**

- **Large print preset** (16 to 18 pt body, wider leading, a sans or high-legibility
  serif from the bundled OFL fonts), with a preflight check for the minimum size readers
  and libraries expect. Works with any trim; best on 6×9 and larger.
- **Compact preset** tuned for small trims (5×8, 5.25×8, 5.5×8.5): tighter margins
  within platform minimums, smaller chapter openings. The trims already exist on the
  platforms that offer them; this adds a design made for them.
- **Poetry preset:** keeps each line as written (no justification or hyphenation), hanging
  indents for wrapped lines, one poem per page or run-on, and a table of contents by poem
  title. Needs the importers to keep line breaks inside a stanza, which `.docx` and
  Markdown already carry.
- Each new preset gets an invented name and a fixed id, plus sample PDFs and EPUBs.

**Status:** built (2026-12-11). Sunfish (large print, Literata 16/22, ragged right),
Minnow (compact, Spectral 10/13, `compact_margins`) and Lyretail (poetry, `verse`).
Importers now keep Word's blank paragraphs as `<p></p>` and Markdown's soft line ends
as U+2028, which prose ignores; existing books pick them up on Update manuscript.

**Effort:** 3–4 days. **Depends on:** nothing.

## Phase 11: Nonfiction basics

**Status:** built (2026-12-11). Pictures are stored in the book file's `assets` table
(PNG and JPEG; transparent PNGs flattened onto white, since PDF/A forbids
transparency). Not done: Scrivener footnotes (Scrivener keeps them as inline
annotations in its RTF), nested lists (flattened to one level), GIF, TIFF and Word
drawing (EMF) pictures (counted as left out). Scrivener pictures are read from the
RTF and from files beside it, but haven't been tried on a real Mac project.

**Scope**

- **Images:** read inline images from `.docx`, Markdown and Scrivener into the Book IR
  (with captions and alt text), place them in print and EPUB, and check print resolution.
- **Footnotes and endnotes:** read `.docx` footnotes and Markdown footnotes; print as
  footnotes or chapter endnotes (a design setting), EPUB as linked endnotes with back
  links.
- **Block quotes, lists and subheadings** in the IR, print and EPUB.
- A nonfiction preset with an invented name.
- Black-and-white editions keep their colour check, now covering images too.

**Effort:** 4–5 days. **Depends on:** nothing, but changes the Book IR, so finish it
before other IR work.

## Phase 12: Series

**Status:** built (2026-12-11). Chris chose that books in a series list themselves on the
Also by page and standalone books stay typed into the pen name. Book files are schema 2:
`series` and `book_series` tables, with series text moved over from editions on first
open. The edition's own series fields are kept only as a fallback.

**Scope**

- A **series** in the app library: name, books in order, and series-wide matter (a
  newsletter or "Join my readers" page, an "Also in this series" page, a series title
  page line).
- Each book file stores its series id and number; Book setup gets a series picker.
- The **"Also by" list builds itself** from the pen name's books and series, in reading
  order, and every book in the series picks up a change the next time it's opened, using
  the same newest-wins sync the library already does for presets and pen names.
- EPUB series metadata (`belongs-to-collection`, position) and the series line on the
  title page.
- Schema bump with a migration for 0.1.0 book files.

**Effort:** 3–4 days. **Depends on:** the app library (done).

## Phase 13: Narrator manuscript

**Status:** built (2026-12-11). `commands/publish/narration.rs` reads the Book IR of
any edition. The Word script is written by hand with the existing `zip` crate, so there
are no new dependencies. Spoken matter: dedication, epigraph, acknowledgments, about the
author and custom pages. Pictures become `[Picture: caption]`. Prologues and epilogues
aren't counted as chapters.

**Scope**

- Export a **folder of plain text files, one per chapter**, numbered in order, plus an
  opening and closing credits file from the title and pen name. Optionally a single DOCX
  for narrators who prefer one script.
- Drops print-only matter (table of contents, "Also by", copyright fine print) and turns
  scene breaks into a clear pause marker.
- The text is exactly what's in the book, with no rewriting; the app doesn't generate
  audio and doesn't send anything anywhere.

**Effort:** 1–2 days. **Depends on:** nothing.

## Phase 14: Website

**Scope**

- A small static site in `site/`, published with GitHub Pages from a workflow on `main`:
  home page with the promise (free, offline, no AI), screenshots in light and dark,
  feature list, platform list, and download buttons that point at the latest GitHub
  release's assets.
- Install notes for each OS, including the macOS "Open Anyway" step until Phase 15.
- The user guide rendered as a page.
- No analytics, no cookies, no external fonts or scripts.
- One setting you change on GitHub: Settings > Pages > Source: GitHub Actions (the proxy
  here can't change repo settings).

**Effort:** 1–2 days. **Depends on:** the 0.2.0 release for screenshots and downloads.

## Phase 15 (optional): Mac notarisation

Do this once you have an Apple Developer account ($99 a year).

**Scope**

- Replace ad-hoc signing with your Developer ID Application certificate in
  `scripts/build-macos.sh`, with hardened runtime and the entitlements Tauri needs.
- Notarise with `xcrun notarytool` using a keychain profile on your Mac (no secrets in
  the repo), then staple the ticket to the `.app` and the `.dmg`.
- `verify-macos-signature.sh` checks `spctl --assess` passes as well as `codesign`.
- README and website drop the "Open Anyway" step.

**Effort:** about 1 day of work, plus Apple's account setup and the first notarisation
wait. **Depends on:** your account; everything is run on your Mac.

## Releases

- **0.2.0:** phases 7, 8 and 9. The headline is the cover builder.
- **0.3.0:** phases 10 to 13, then the website (Phase 14) goes live with it.
- Each release follows `docs/release-checklist.md`: proofs, EPUBCheck on your Mac, your
  go-ahead before any tag.

## Still on the later list

Fixed-layout EPUB for illustrated books, EPUB import (re-lay out an existing ebook),
PDF/X-1a output if a printer asks for it, front cover title text in the cover builder,
and an IngramSpark-specific ebook profile.
