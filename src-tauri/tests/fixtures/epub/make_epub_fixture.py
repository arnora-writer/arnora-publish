"""Writes the fictional EPUB 3 test book (python3 make_epub_fixture.py out.epub).

Laid out the way formatting apps export novels: a cover, title page,
copyright, contents, dedication, parts holding chapters, chapter number and
title lines in the text, scene breaks of several kinds, a footnote, an
endnote in a Notes section, a picture with a caption, a chapter split over
two files, and "Also by" and "About the Author" pages at the back.
"""
import os
import sys
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
PNG = os.path.join(HERE, "..", "publish", "chapter-opener.png")


def page(title, body, kind=""):
    section = f' epub:type="{kind}"' if kind else ""
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" lang="en">
<head><title>{title}</title><link rel="stylesheet" href="../css/book.css"/></head>
<body>
<section{section}>
{body}
</section>
</body>
</html>
"""


FILES = {
    "cover.xhtml": page("Cover", '<img src="../images/cover.png" alt="Cover"/>', "cover"),
    "title.xhtml": page(
        "Title Page",
        '<h1 class="title">The Lantern Ledger</h1><p class="author">Mara Quill</p>',
        "titlepage",
    ),
    "copyright.xhtml": page(
        "Copyright",
        "<p>Copyright &#169; 2026 Mara Quill. All rights reserved.</p>"
        "<p>Published by Northlight Books.</p>",
        "copyright-page",
    ),
    "dedication.xhtml": page("Dedication", "<p>For the keepers of small lights.</p>"),
    "part1.xhtml": page(
        "Part One",
        '<h1 class="part-number">Part One</h1><h2 class="part-title">The Harbour</h2>',
        "part",
    ),
    "ch01.xhtml": page(
        "The Lamp Room",
        """<h1 class="chapter-number">One</h1>
<h2 class="chapter-title">The Lamp Room</h2>
<p class="chapter-ornament"><img class="orn" src="../images/flourish.png" alt=""/></p>
<p class="first">The lamp room smelled of <em>oil and salt</em>, and the
  <span class="smallcaps">Harbour Board</span> had sent another letter.<a epub:type="noteref" href="#fn1">1</a></p>
<p>Wren read it twice&nbsp;before she folded it. &#8220;They want the ledger,&#8221; she said.</p>
<hr class="scene-break"/>
<p class="no-indent">By morning the fog had come in <strong>thick</strong>.</p>
<figure><img src="../images/map.png" alt="A map of the harbour"/><figcaption>The harbour at low tide.</figcaption></figure>
<p class="centered">* * *</p>
<p>She lit the first lamp at six.</p>
<aside epub:type="footnote" id="fn1"><p>The Board met on Tuesdays, when it met at all.</p></aside>""",
        "chapter",
    ),
    "ch02.xhtml": page(
        "Low Tide",
        """<h1 class="chapter-number">Two</h1>
<h2 class="chapter-title">Low Tide</h2>
<p>The tide went out further than anyone remembered.<sup><a href="notes.xhtml#n1" id="r1">1</a></sup></p>
<div class="ornament-break"><img src="../images/flourish.png" alt="ornament"/></div>
<p>Under the mud lay the old <i>harbour</i> wall.</p>""",
        "chapter",
    ),
    "part2.xhtml": page(
        "Part Two",
        '<h1 class="part-number">Part Two</h1><h2 class="part-title">The Storm</h2>',
        "part",
    ),
    "ch03a.xhtml": page(
        "The Storm Comes",
        """<h1 class="chapter-number">Three</h1>
<h2 class="chapter-title">The Storm Comes</h2>
<p>The wind rose before noon.</p>""",
        "chapter",
    ),
    "ch03b.xhtml": page(
        "The Storm Comes",
        "<p>By dusk the lamp was the only light on the coast.</p>",
    ),
    "epilogue.xhtml": page(
        "Epilogue",
        """<h1 class="chapter-title">Epilogue</h1>
<p>The ledger stayed in the lamp room, where it belonged.</p>""",
        "epilogue",
    ),
    "notes.xhtml": page(
        "Notes",
        """<h1>Notes</h1>
<ol><li id="n1"><p><a href="ch02.xhtml#r1">1</a>. Older keepers said it happened once a century.</p></li></ol>""",
        "endnotes",
    ),
    "also-by.xhtml": page(
        "Also by Mara Quill",
        "<h1>Also by Mara Quill</h1><p>The Tidewater Clock</p>",
    ),
    "about.xhtml": page(
        "About the Author",
        "<h1>About the Author</h1><p>Mara Quill lives by the sea.</p>",
    ),
}

SPINE = [
    "cover.xhtml",
    "title.xhtml",
    "copyright.xhtml",
    "nav.xhtml",
    "dedication.xhtml",
    "part1.xhtml",
    "ch01.xhtml",
    "ch02.xhtml",
    "part2.xhtml",
    "ch03a.xhtml",
    "ch03b.xhtml",
    "epilogue.xhtml",
    "notes.xhtml",
    "also-by.xhtml",
    "about.xhtml",
]

NAV = """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<head><title>Contents</title></head>
<body>
<nav epub:type="toc" id="toc"><h1>Contents</h1>
<ol>
  <li><a href="title.xhtml">Title Page</a></li>
  <li><a href="copyright.xhtml">Copyright</a></li>
  <li><a href="part1.xhtml">Part One: The Harbour</a>
    <ol>
      <li><a href="ch01.xhtml">1. The Lamp Room</a></li>
      <li><a href="ch02.xhtml">2. Low Tide</a></li>
    </ol>
  </li>
  <li><a href="part2.xhtml">Part Two: The Storm</a>
    <ol><li><a href="ch03a.xhtml">3. The Storm Comes</a></li></ol>
  </li>
  <li><a href="epilogue.xhtml">Epilogue</a></li>
  <li><a href="notes.xhtml">Notes</a></li>
  <li><a href="also-by.xhtml">Also by Mara Quill</a></li>
  <li><a href="about.xhtml">About the Author</a></li>
</ol>
</nav>
<nav epub:type="landmarks" hidden="">
<ol>
  <li><a epub:type="cover" href="cover.xhtml">Cover</a></li>
  <li><a epub:type="bodymatter" href="part1.xhtml">Start</a></li>
</ol>
</nav>
</body>
</html>
"""


def main(out):
    png = open(PNG, "rb").read()
    manifest = [
        '<item id="nav" href="text/nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>',
        '<item id="css" href="css/book.css" media-type="text/css"/>',
        '<item id="cover-img" href="images/cover.png" media-type="image/png" properties="cover-image"/>',
        '<item id="map" href="images/map.png" media-type="image/png"/>',
        '<item id="flourish" href="images/flourish.png" media-type="image/png"/>',
    ]
    spine = []
    for name in SPINE:
        ident = "x-" + name.replace(".xhtml", "")
        if name != "nav.xhtml":
            manifest.append(
                f'<item id="{ident}" href="text/{name}" media-type="application/xhtml+xml"/>'
            )
        else:
            ident = "nav"
        spine.append(f'<itemref idref="{ident}"/>')
    opf = f"""<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:identifier id="uid">urn:uuid:5b0f4c1e-0000-4000-8000-000000000001</dc:identifier>
  <dc:title>The Lantern Ledger</dc:title>
  <dc:creator>Mara Quill</dc:creator>
  <dc:language>en-GB</dc:language>
  <meta property="dcterms:modified">2026-01-01T00:00:00Z</meta>
</metadata>
<manifest>
{chr(10).join(manifest)}
</manifest>
<spine>
{chr(10).join(spine)}
</spine>
</package>
"""
    container = """<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
<rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>
"""
    with zipfile.ZipFile(out, "w") as z:
        z.writestr(zipfile.ZipInfo("mimetype"), "application/epub+zip")
        z.writestr("META-INF/container.xml", container, zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/content.opf", opf, zipfile.ZIP_DEFLATED)
        z.writestr("OEBPS/css/book.css", "p { text-indent: 1em; }", zipfile.ZIP_DEFLATED)
        for name in ["cover.png", "map.png", "flourish.png"]:
            z.writestr(f"OEBPS/images/{name}", png)
        z.writestr("OEBPS/text/nav.xhtml", NAV, zipfile.ZIP_DEFLATED)
        for name, text in FILES.items():
            z.writestr(f"OEBPS/text/{name}", text, zipfile.ZIP_DEFLATED)


if __name__ == "__main__":
    main(sys.argv[1])
