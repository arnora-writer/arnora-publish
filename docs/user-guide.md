# Arnora Publish user guide

Arnora Publish lays out a finished manuscript. It never changes your words: you fix
text in your writing app, then update the book here. Everything happens on your
computer, with no account and no internet connection.

## 1. Make a book

1. Open Arnora Publish and choose **New book from a manuscript…**.
2. Pick your manuscript: a Word file (`.docx`, including a Google Docs download), a
   Markdown file (`.md`), a Scrivener 3 project (`.scriv`) or an EPUB (`.epub`).
3. Check the preview. It shows the chapters and parts it found, and anything it left
   out (for Scrivener, documents not ticked "Include in Compile").

**From an EPUB.** Use an EPUB without DRM, such as one your formatting app exported.
Store-bought ebooks are usually copy protected and can't be opened. Chapters and parts
come from the EPUB's table of contents, and the chapter's own title lines are dropped so
the title isn't printed twice. The title page, copyright, dedication, "Also by",
"About the Author" and similar pages become the book's front and back matter, the same
as for a Word file, and the preview lets you change what each section becomes.
Pictures (PNG and JPEG), footnotes and endnotes come through. When you change the book,
export a new EPUB and update the book from it as with any other manuscript. 4. Choose where to save the book. A book is one `.arnorabook` file that holds the
manuscript, its editions and their settings. Keep it next to your manuscript.

Your recent books appear on the start screen and under **File > Open Recent**. **Open a
book…** (or **File > Open Book…**) opens any other.

You can also drag a file onto the window: a `.arnorabook` opens that book, and a
manuscript starts a new book from it. With a book open, dropping its manuscript runs
**Update manuscript** with that file.

**Tips for the manuscript**

- In Word, use heading styles for chapter (and part) titles; the preview lets you
  choose what each heading level is. A scene break is a line such as `***`, `#` or
  `⁂`, or, if you turn it on in the preview, one or more empty lines.
- In Scrivener, the binder's folders become chapters and the documents inside them
  become scenes. A folder of folders becomes a part.
- Pictures, footnotes and endnotes come through. A picture needs to be a PNG or JPEG
  (other kinds are counted as left out in the preview). In Word, a paragraph styled
  **Caption** right after a picture becomes its caption, and the picture's alt text is
  kept for the ebook. In Markdown, write `![alt text](picture.png "Caption")`, with the
  picture beside the manuscript or in a folder next to it, and footnotes as `[^1]` with
  a `[^1]: Note text` line anywhere in the file. In Scrivener, pictures placed in the
  text come through; Scrivener footnotes aren't read yet.
- Headings below your chapter level (Heading 3 and down in Word, `###` in Markdown)
  become subheadings. Block quotes and bulleted or numbered lists keep their shape;
  a list inside a list is flattened to one level.

## 2. Add editions

An edition is one file you upload. Each edition is a tab under the book's title.
Choose **+ Add edition**, beside the tabs, and pick the platform:

| Edition                                  | What you get                                          |
| ---------------------------------------- | ----------------------------------------------------- |
| KDP paperback, KDP hardcover             | Print PDF for Amazon KDP                              |
| IngramSpark                              | Print PDF (paperback or hardcover)                    |
| Lulu paperback, Lulu hardcover           | Print PDF for Lulu (casewrap hardcover)               |
| B&N Press paperback, B&N Press hardcover | Print PDF for Barnes & Noble Press (printed case)     |
| D2D Print                                | Print PDF for Draft2Digital Print (black and white)   |
| EPUB                                     | Retail EPUB 3, tuned for every store or for one store |

Each edition has its own trim size, paper, ISBN and settings, and they all share the
same manuscript.

## 3. Set up each edition

The sections on the left:

- **Book setup**: title, subtitle, series, ISBN and the pen-name profile. A pen-name
  profile fills the author line, the copyright page, the "Also by" list and the author
  bio. For an EPUB, also the cover image, store description and subjects, **Tuned
  for** (every store, Kindle, Apple Books, Kobo or Google Play Books), **Print page
  numbers from** (a print edition whose page numbers the EPUB carries, so readers can
  match pages with the paperback; Apple Books shows them) and **Also save a Kobo
  sideload copy** (a `.kepub.epub` beside the EPUB, for copying straight onto a Kobo
  reader; upload the ordinary `.epub` to the Kobo store).
- **Series** (in Book setup): pick the book's series and its number, or make a new
  series. A series belongs to every book on this computer and to every edition of this
  book. It holds the pen name it's listed under, the title page line ("Book 2 of The
  Lantern Ledger" unless you write your own with `{series}` and `{number}`, or turn it
  off), the books in it and a newsletter text. Each book in the series adds itself to the
  list when it's opened; type in any others as `Title | Number | Store link`, one per
  line. A change to a series reaches the other books the next time you open them.
- **Matter**: the pages before and after the story (title page, copyright, dedication,
  contents, acknowledgements, about the author and more). Add, remove and reorder them.
  Type their text plainly: a blank line between paragraphs, `*italic*` and `**bold**`.
  Left empty, **Also by** lists the pen name's series in reading order and then the
  books typed into its profile, **Also in this series** lists the series' other books,
  and **Newsletter** uses the series' newsletter text, or else the profile's link.
- **Design**: the preset and any changes to it: fonts, chapter openings, drop caps,
  scene-break ornament. Stargazer, Moonfish and Bitterling are novels in three styles;
  **Grayling** is for nonfiction, **Sunfish** is large print (16pt, ragged right, no hyphenation), **Minnow** is
  compact for 5 × 8 and other small trims, and **Lyretail** is for poetry. Under
  **Kind of book** you can turn the same switches on for any preset:
  - **Poetry** sets every line as you typed it: no justification, no indents, and a
    long line wraps with a hanging indent. A blank line, or a paragraph of several
    lines, starts a new stanza. Lines typed one paragraph each with no blank line
    between them stay in one stanza. Each poem is a chapter, so the contents page lists
    poems by title. **Run poems on** lets each poem follow the one before instead of
    starting a new page. In Markdown, plain line ends inside a paragraph count as line
    ends in poetry (prose still joins them). For a book made from Word or Markdown
    before this update, run Update manuscript once to bring in its blank lines and
    line ends.
  - **Large print** makes preflight warn when the body text is under 16pt.
  - **Compact margins** starts from margins nearer the platform's minimums.
  - **Notes** prints footnotes at the foot of the page, or gathers them under
    "Notes" at the end of each chapter. Numbers start again in each chapter. The
    ebook always links each number to a list at the end of its chapter, with a link
    back.
- **Page**: trim size, paper, margins and text flow. The defaults already meet the
  platform's minimums; preflight tells you if a change goes below them.

The preview on the right shows the pages as they will print, or the ebook as a reader
shows it.

**Expand preview** (top right of the preview) lets it fill the window, without the
settings beside it, so the pages show larger. **Full screen** then fills the whole
screen. **Back to editing**, or the Esc key, returns to the usual view.

## 4. Check, then export

**Preflight** lists anything a platform would reject (errors) or that you should look
at (warnings): page counts out of range, margins below the minimum, a heading alone at
the bottom of a page, a missing font, a cover the store won't take. Errors block the
export; warnings don't. For pictures it warns when one prints below 300 pixels per
inch at its size on the page, and, for a platform that prints only black and white,
when a picture has colour (it will print in grey; convert it yourself to check how it
looks).

Problems on a particular page are also marked on that page in the print preview, with
a line at the spot. Click a page number in the preflight list, or a marker, to see the
problem; **Previous problem** and **Next problem** step through them, and the
**All / Errors / Off** switch filters or hides the markers. A scene break that falls at
the top of a page offers **Use an ornament for this break**, which turns on the
ornament for that one break (with **Undo**). Other page problems, such as a chapter
ending with a line alone, come from the text itself, so they are fixed in the source
file and brought in with Update manuscript.

- **Export print PDF** writes the interior PDF.
- **Export cover spec** writes the full cover size, spine width and barcode position, as
  a Markdown sheet and a full-size PDF template to place your art on. Where a platform
  doesn't publish its spine formula, the sheet says the spine is an estimate: check it
  against the platform's own cover template.
- **Export cover** (in the **Cover** section of a print edition) writes the whole
  wraparound cover as one PDF: back, spine and front with bleed, at the platform's exact
  size for this page count. See below.
- **Export EPUB** writes the ebook and, if [EPUBCheck](https://www.w3.org/publishing/epubcheck/)
  is installed, checks it the same way the stores do. Print page numbers are worked out
  from the print edition's layout when you export, so the export takes a little longer
  with them on. They are accurate to the paragraph: a page that begins mid-paragraph is
  marked at the next one.

**Export all…** at the top (or **File > Export All…**, Cmd/Ctrl+Shift+E) writes every edition into one folder: each print PDF with
its cover spec (and its cover, once the edition has front art), and each EPUB. An edition that preflight blocks is skipped and listed
with the reason; the others still export. Files from an earlier run with the same
names are replaced.

Always order a printed proof before you publish a print edition.

### The print cover

Each print edition has a **Cover** section. The app doesn't design covers: you bring the
finished front (title and all) and it builds the rest around it.

- **Front art** (needed): a JPEG or PNG that fills the front panel and its bleed. At 300
  ppi a 6 × 9 in front with bleed is about 1838 × 2775 px. Preflight says if the art is
  too small, the wrong shape (and so cropped), or CMYK.
- **Back art** (optional): fills the back panel. Without it, the back and spine use the
  **background colour**.
- **Back cover text**: plain text. A blank line starts a new paragraph, and the first
  paragraph is set larger, as a tagline. If it doesn't fit above the barcode area,
  preflight says so and the cover won't export until you shorten it.
- **Spine**: the title and author, read top to bottom, plus an optional small logo at the
  foot. The text is left off when the book is too thin for the platform's spine text.
- **Author photo** (optional): at the foot of the back, beside the barcode area.

The barcode area stays blank. KDP prints its barcode there; for other platforms add
yours before you upload. The preview marks the trim, the safe area and the barcode
area; those guides aren't in the exported PDF. The spine width follows the page count,
so export the cover again after the interior changes length.

### The narrator's manuscript

**File > Narrator's Manuscript…** (Cmd/Ctrl+Shift+N) saves the book's text for recording an
audiobook: a folder of plain text files, one per chapter and numbered in reading order,
with opening and closing credits made from the title and pen name. It uses the open
edition's title, pen name and pages. Type the narrator's name for the credits, or leave
it empty to fill in later. Tick **Also save one Word file** for narrators who prefer one
script: each chapter starts a page and italics are kept.

The text is exactly the book's. Title pages, copyright, contents, Also by and the
newsletter are left out. A scene break becomes `[PAUSE]` and a picture becomes
`[Picture: its caption]`. Notes are numbered in the text and read after the chapter. A
prologue or epilogue isn't counted as a chapter. Saving again replaces the text files
from last time and leaves anything else in the folder alone.

## 5. Fix text and update the book

Arnora Publish doesn't edit prose. When you change the manuscript:

1. Save your changes in Word, Google Docs (download it again as `.docx`), Scrivener or
   your Markdown file.
2. In Arnora Publish choose **File > Update Manuscript…** (Cmd/Ctrl+U), or drop the
   manuscript on the window. It shows what changed: new, removed,
   renamed and edited chapters.
3. Choose **Update the book**. Editions, matter and design stay as they are, and
   renamed or moved chapters keep their settings.

If you moved the manuscript, **Find the manuscript…** points the book at its new place.

## 6. Menus and shortcuts

The header of an open book keeps just **Export all…** and **Close book** beside the
title. Everything else is in the menu bar (Cmd on macOS, Ctrl on Windows and Linux):

| Menu item                        | Shortcut         |
| -------------------------------- | ---------------- |
| File > New Book from Manuscript… | Cmd/Ctrl+N       |
| File > Open Book…                | Cmd/Ctrl+O       |
| File > Open Recent               |                  |
| File > Update Manuscript…        | Cmd/Ctrl+U       |
| File > Export All…               | Cmd/Ctrl+Shift+E |
| File > Narrator's Manuscript…    | Cmd/Ctrl+Shift+N |
| File > Close Book                | Cmd/Ctrl+W       |
| Settings…                        | Cmd/Ctrl+,       |

The book items are greyed out until a book is open. Settings… is in the **Arnora
Publish** menu on macOS and the **File** menu on Windows and Linux. Closing the book or
opening Settings saves any change you just made first.

## 7. Settings

Open **Settings** from the library, or with **Settings…** in the menu (Cmd/Ctrl+,).

- **Theme**: match the computer, or always light or dark.
- **New books**: the folder the save dialog starts in when you make a book file.
- **EPUBCheck**: where it is installed, if the app doesn't find it by itself.
- **Presets and pen names**: presets you make and pen-name profiles you add show up in
  every book, and each book keeps its own copy so it looks the same on another
  computer. Deleting one removes it from other books when they next open, unless an
  edition there still uses it.
- **Import from Arnora Writer**: if you used Arnora Writer, this brings over your own
  presets and pen-name profiles once. Arnora Writer's files are only read, never
  changed. If its data is somewhere unusual, choose its `kindling.db` file (Arnora
  Writer kept the file name of the app it grew from; Arnora Publish's own data is in
  `library.sqlite` and in your book files).

## 8. Help and new versions

The **Help** menu opens this guide, the release notes and the releases page on GitHub in
your browser. **Check for Updates…** shows the latest version there; download it if it's
newer than yours (the start screen shows your version). Arnora Publish itself never goes
online.
