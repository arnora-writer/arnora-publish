# Changelog

## [0.5.0] - 2026-12-12

### Features

- **A picture on the first page becomes the title page.** Many ebooks open with the
  colour cover and then a black and white title page picture. When a Word, Google Docs or
  Markdown manuscript starts with a page holding only a picture, that picture now takes
  the place of the text title page, in the print PDF and in the ebook. The import preview
  lets you make it the book's cover, a page of its own, or leave it out instead.
- **A cover picture from the manuscript.** Chosen as the cover (and always for an EPUB's
  own cover image), it is the ebook's cover and the print cover's front art for every
  edition that hasn't chosen its own, and Export all builds the print cover from it.
- **Book files move to a new format.** A book opened or made with 0.5.0 can't be opened
  by 0.4.0 any more, so update the app on every computer you use.

### Bug Fixes

- A picture on the first page of a Word file was dropped on import, so the book started
  at the dedication. It is kept now. Update manuscript adds it to a book imported before.
- Pictures on front and back matter pages, such as an author photo under About the
  Author, were left out of the book. They are kept and printed now.

## [0.4.0] - 2026-12-12

### Features

- **New book from an EPUB.** Arnora Publish now reads EPUB files without DRM, such as
  the ones formatting and writing apps export. Chapters and parts come from the EPUB's
  table of contents; scene breaks, italics, small caps, pictures, captions, footnotes and
  endnotes come through; and front and back matter (title page, copyright, dedication,
  "Also by" and so on) becomes the book's matter pages, as the preview shows. Copy-protected
  EPUBs are refused with a plain message.
- **Book files move to a new format.** A book opened or made with 0.4.0 can't be opened
  by 0.3.x any more, so update the app on every computer you use.

### Bug Fixes

- Importing a manuscript no longer turns its title page, dedication, copyright and
  similar sections into chapters. Title page, half title, copyright, dedication,
  epigraph, contents, Also by, Also in the series, acknowledgments, about the author,
  newsletter and pages such as an author's note or glossary are found from their
  headings (and, before the first chapter, from their text) and become the book's front
  and back matter. The title page names the book and its author. The import preview
  shows what every section becomes and lets you change it. Update manuscript adds the
  pages to a book that has no front or back matter yet. Matter pages never get drop
  caps.
- The Matter section offers **Add the missing standard pages** when a book already has
  some, and puts every page in the usual order.

## [0.3.3] - 2026-12-11

### Bug Fixes

- A chapter whose first paragraph is shorter than its drop cap no longer leaves a gap
  under the initial. Drop caps now span two lines and always sit in the text, and when
  the opening paragraph is a single line, the next paragraph wraps beside the initial.

## [0.3.2] - 2026-12-11

### Features

- **Expand preview** lets the book preview fill the window, and **Full screen** the
  whole screen. Esc returns to editing.

### Bug Fixes

- Settings now says plainly that the `kindling.db` file it shows is Arnora Writer's own
  data, which is only read during the import.

## [0.3.1] - 2026-12-11

### Bug Fixes

- The book header shows the whole title, and its buttons no longer squeeze until their
  labels wrap or run off the window. Only Export all and Close book stay in the header;
  Update Manuscript, Export All and Narrator's Manuscript (Cmd/Ctrl+Shift+N) are in the
  File menu.
- Close Book and Settings from the menu save the edit you just made before leaving the
  book.

## [0.3.0] - 2026-12-11

### Features

- Three new built-in designs: Sunfish (large print), Minnow (compact, for 5 × 8 and
  other small trims) and Lyretail (poetry).
- Poetry layout for any preset: every line as typed, stanzas from blank lines, hanging
  indents for long lines, one poem per page or run on, in print and in the EPUB.
- Large print and compact margins switches in Design. Preflight warns when a large
  print book's body text is under 16pt.
- Pictures from Word, Markdown and Scrivener, with captions and alt text, placed in
  print and the EPUB. Preflight warns when a picture prints below 300 ppi, and when a
  black-and-white platform gets a colour picture.
- Footnotes and endnotes from Word and Markdown. Print sets them at the foot of the
  page or after each chapter (the new **Notes** setting in Design); the EPUB links
  each note number to a list at the end of the chapter and back.
- Subheadings below chapter level, with spacing around block quotes and lists in print.
- Grayling, a new built-in design for nonfiction.
- The import preview says how many pictures and notes came through.
- Narrator's manuscript: the book as plain text files, one per chapter in reading
  order, with opening and closing credits, and optionally one Word script. Scene breaks
  become `[PAUSE]`, and print-only pages are left out.
- Series: make a series once and pick it in each book's Book setup, with the book's
  number. The title page gets a series line, the Also by page lists the pen name's
  series in reading order, a new Also in this series page lists the other books, and
  the Newsletter page can use the series' own text. Books in a series list themselves
  and pick up changes when opened. Books made with 0.2.0 move their series over when
  first opened.

### Bug Fixes

- A chapter that exactly fills its last page is no longer reported as ending with a
  line alone on the next page.

## [0.2.0] - 2026-12-11

### Features

- An app menu: New Book from Manuscript, Open Book, Open Recent, Update Manuscript,
  Export All and Close Book, with keyboard shortcuts, plus Edit, Window and Help menus.
- Drag a book or a manuscript onto the window to open it, start a new book, or update
  the open book from it.
- Help menu links to the user guide, the release notes and the latest release, opened
  in your browser. The app itself still never goes online.
- EPUBs can carry a print edition's page numbers (a page list, which Apple Books
  shows), and say which print ISBN they come from.
- An optional Kobo sideload copy (`.kepub.epub`) beside the EPUB.
- A cover builder: each print edition can export its whole wraparound cover as one PDF
  (back, spine and front with bleed, at the platform's size for the page count) from
  your front art, back art or colour, back cover text, spine title, logo and author
  photo. The barcode area is left blank. Preflight checks art resolution, cropping,
  colour mode, spine text and whether the back text fits. Export all includes covers.
- Page review: preflight problems are marked on their pages in the print preview.
  Jump to a problem from the preflight list, step through them, or filter them to
  errors only. A scene break lost at the top of a page can be given its ornament in
  one click.
- EPUBs repeat their landmarks in an EPUB 2 guide, so stores and readers that still
  read it (Google Play Books for its sample) start at the first chapter.

## [0.1.0] - 2026-12-10

The first release of Arnora Publish, the standalone successor to the Arnora Writer
publishing tools.

### Features

- Make a book from a Word (`.docx`), Google Docs download, Markdown or Scrivener 3
  manuscript, with a preview of the chapters and parts found.
- Update manuscript: re-read the source after you edit it, see what changed, and keep
  every edition's settings.
- Print PDFs for KDP paperback and hardcover, IngramSpark, Lulu paperback and casewrap
  hardcover, Barnes & Noble Press paperback and printed-case hardcover, and
  Draft2Digital Print, each with its platform's trims, page limits and margins.
- Cover spec sheets with the full cover size, spine width and barcode position, plus a
  full-size PDF template.
- Retail EPUB 3, tuned for every store or for Kindle, Apple Books, Kobo or Google Play
  Books, with each store's cover and image checks.
- Preflight before every export: platform limits, layout problems such as a heading
  alone at a page foot, missing fonts and colour in black-and-white editions.
- Three built-in designs (Stargazer, Moonfish, Bitterling), front and back matter, and
  pen-name profiles for the copyright page, "Also by" list and author bio.
- Export all: every edition into one folder in one go, with a report of what was
  written and what preflight held back.
- Presets and pen-name profiles you make are kept for every book, and a one-time
  import brings them over from Arnora Writer.
- Settings: light, dark or system theme, a default folder for new books, and where
  EPUBCheck is installed.
- Fully offline: no accounts, no AI, no telemetry.
