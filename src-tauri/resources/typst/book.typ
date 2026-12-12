// Arnora Publish print template.
//
// Reads every bit of book text and every setting from `book.json`, which the
// Rust side builds from the Book IR (`commands/publish/print_layout.rs`).
// Book text never appears in Typst markup, so nothing in it is ever read as
// Typst syntax: no escaping is needed and none can be forgotten.
//
// Sections carry start/end markers (`<sec>`), which the header and footer
// read to hide running heads on openers and display pages, and to leave
// blank pages blank.

#let data = json("book.json")
#let s = data.settings

// Preflight markers. Rust reads their pages and positions after layout to
// spot a heading cut off from its text, a blank scene break at a page break
// and a chapter whose last page holds only a line or two. They draw nothing.
#let mk(info) = [#metadata(info) <pf>]

// Page markers for an EPUB's print page list. Only when Rust asks for them
// (`page_marks`): on every part page, and at the start of every top-level
// block of every chapter, with the chapter's number, the block's index and
// the folio it lands on.
#let chapter-count = counter("arnora-chapter")
#let part-count = counter("arnora-part")
#let page-mark(i) = context [#metadata((c: chapter-count.get().first(), b: i, n: counter(page).get().first())) <pg>]
#let part-mark = context [#metadata((part: part-count.get().first(), n: counter(page).get().first())) <pg>]
#let pt(x) = x * 1pt
#let inch(x) = x * 1in

#let body-size = pt(s.body_size_pt)
#let line-pitch = pt(s.leading_pt)
// Each line box is exactly 1em tall (see `top-edge` below), so the gap
// between line boxes is the pitch minus the font size.
#let gap = line-pitch - body-size
#let indent = 1.25em

#set document(title: data.title, author: data.author)
#set text(
  font: s.body_font,
  size: body-size,
  lang: s.lang,
  hyphenate: s.hyphenate,
  fallback: false,
  number-type: "old-style",
  top-edge: 0.8em,
  bottom-edge: -0.2em,
  costs: (runt: if s.strict_widows { 300% } else { 100% }),
)
#set par(justify: s.justify, leading: gap, spacing: gap, first-line-indent: 0pt)
#set footnote.entry(separator: line(length: 25%, stroke: 0.4pt), gap: 0.35em, clearance: 1em, indent: 0em)
#show footnote.entry: set text(size: 0.8em)
#show footnote.entry: set par(leading: 0.45em, spacing: 0.45em)

// ---------------------------------------------------------------------------
// Inline text
// ---------------------------------------------------------------------------

// A note reference: a footnote, or the endnote's number in superscript.
// Numbers come from Rust (they restart in each chapter), so print and the
// ebook agree.
#let note-ref(note, runs) = {
  if s.notes == "endnotes" { return super(str(note.n)) }
  footnote(numbering: (..args) => str(note.n), note.paragraphs.map(p => runs(p)).join(parbreak()))
}

#let run(r) = {
  if r.at("br", default: false) { return linebreak() }
  if r.at("note", default: none) != none { return note-ref(r.note, rs => rs.map(run).join()) }
  let c = [#r.text]
  if r.at("sc", default: false) { c = smallcaps(c) }
  if r.at("i", default: false) { c = emph(c) }
  if r.at("b", default: false) { c = strong(c) }
  if r.at("u", default: false) { c = underline(c) }
  if r.at("s", default: false) { c = strike(c) }
  c
}
#let runs(rs) = rs.map(run).join()

// ---------------------------------------------------------------------------
// Drop cap: the initial spans `lines` lines; the words beside it are set in
// a narrower measure, found by measuring, and the rest of the paragraph
// continues at full width. When the opening paragraph is shorter than the
// initial, the next paragraph (`follow`, its runs) carries on beside it, so
// no gap is left under the opening line.
// ---------------------------------------------------------------------------

// A paragraph's runs split into words at spaces, each word keeping its
// runs' styles (a word can span several runs).
#let run-words(rs) = {
  let words = ((),)
  for r in rs {
    if r.at("br", default: false) or r.at("note", default: none) != none {
      words.at(-1).push(r)
      continue
    }
    for (j, part) in r.text.split(" ").enumerate() {
      if j > 0 and words.at(-1).len() > 0 { words.push(()) }
      if part != "" {
        let piece = r
        piece.insert("text", part)
        words.at(-1).push(piece)
      }
    }
  }
  words.filter(w => w.len() > 0)
}

#let dropcap(letter, words, lines: 2, lead: false, pre: none, follow: none, follow-pre: none) = layout(size => {
  let pieces = words.map(w => runs(w))
  let probe = measure(text(font: s.heading_font, size: 10pt, top-edge: "cap-height", bottom-edge: "baseline", letter))
  let body-cap = measure(text(top-edge: "cap-height", bottom-edge: "baseline", "H")).height
  let target = (lines - 1) * line-pitch + body-cap
  let cap-size = 10pt * (target / probe.height)
  let initial = text(font: s.heading_font, size: cap-size, top-edge: "cap-height", bottom-edge: "baseline", letter)
  let width = measure(initial).width + 0.12em
  let side = size.width - width
  let room = lines * line-pitch - gap + 0.1pt
  // Largest k in 0..=n with `fits(k)`, for a test that holds up to some k.
  let largest(n, fits) = {
    let lo = 0
    let hi = n
    while lo < hi {
      let mid = calc.div-euclid(lo + hi + 1, 2)
      if fits(mid) { lo = mid } else { hi = mid - 1 }
    }
    lo
  }
  let k = largest(pieces.len(), k => measure(block(width: side, par(pieces.slice(0, k).join([ ])))).height <= room)
  let first = pieces.slice(0, k).join([ ])
  let rest = pieces.slice(k)
  let all-fit = rest.len() == 0
  // The next paragraph's words that fit beside the initial too.
  let more = if follow == none { () } else { run-words(follow.runs).map(w => runs(w)) }
  let follow-indent = if follow != none and follow.at("indent", default: false) { indent } else { 0pt }
  let next-par(ws, last) = par(
    first-line-indent: (amount: follow-indent, all: true),
    { follow-pre; ws.join([ ]); if not last { linebreak(justify: s.justify) } },
  )
  let j = if all-fit and more.len() > 0 {
    largest(more.len(), j => j == 0 or measure(block(width: side, { par(first); next-par(more.slice(0, j), true) })).height <= room)
  } else { 0 }
  let carried = more.slice(0, j)
  let remaining = more.slice(j)
  block(
    width: 100%,
    height: if all-fit { lines * line-pitch - gap } else { auto },
    spacing: gap,
    {
      place(top + left, dy: 0.8em - body-cap, { pre; if lead { mk((k: "text")) }; initial })
      pad(left: width, {
        par(if all-fit { first } else { first + linebreak(justify: s.justify) })
        if j > 0 { next-par(carried, remaining.len() == 0) }
      })
    },
  )
  if not all-fit { par(rest.join([ ])) }
  if follow != none {
    if j == 0 { next-par(more, true) } else if remaining.len() > 0 { par(remaining.join([ ])) }
  }
})

// ---------------------------------------------------------------------------
// Blocks
// ---------------------------------------------------------------------------

#let glyph-line(glyph, marker: none) = block(
  width: 100%,
  sticky: true,
  above: gap + line-pitch / 2,
  below: gap + line-pitch / 2,
  { marker; align(center, text(font: s.heading_font, size: 1.3em, glyph)) },
)

// `pre` is invisible content (a page marker) placed inside the block's first
// line, so it reports the page the block starts on.
#let block-of(b, lead: false, pre: none, follow: none, follow-pre: none) = {
  if b.t == "p" {
    let amount = if b.at("indent", default: false) { indent } else { 0pt }
    let align-to = b.at("align", default: "start")
    let body = if b.at("drop", default: none) != none {
      dropcap(b.drop, b.words, lead: lead, pre: pre, follow: follow, follow-pre: follow-pre)
    } else {
      par(first-line-indent: (amount: amount, all: true), { pre; if lead { mk((k: "text")) }; runs(b.runs) })
    }
    if align-to == "center" { align(center, body) } else { body }
  } else if b.t == "h" {
    // Subheadings follow the design's heading alignment; the level under
    // them is set smaller, in italic.
    let minor = b.at("level", default: 3) > 3
    block(sticky: true, above: line-pitch, below: line-pitch - gap, width: 100%, align(
      if s.heading_align == "left" { left } else { center },
      text(
        font: s.heading_font,
        weight: if minor { "regular" } else { "semibold" },
        style: if minor { "italic" } else { "normal" },
        { pre; mk((k: "head")); runs(b.runs) },
      ),
    ))
  } else if b.t == "image" {
    // The manuscript's width (or the full measure), no taller than most of
    // the text block, with the caption under it.
    let max-h = inch(s.trim_height_in - s.margins_in.top - s.margins_in.bottom) * 0.7
    block(width: 100%, breakable: false, above: line-pitch, below: line-pitch, layout(size => {
      let w = if b.at("width_in", default: none) != none { calc.min(inch(b.width_in), size.width) } else { size.width }
      if w / b.aspect > max-h { w = max-h * b.aspect }
      align(center, {
        pre
        mk((k: "image", file: b.file))
        image(b.file, width: w, alt: if b.alt == "" { none } else { b.alt })
        let caption = b.at("caption", default: ())
        if caption.len() > 0 {
          set par(justify: false)
          block(above: 0.6em, width: calc.max(w, size.width * 0.6), text(size: 0.85em, style: "italic", runs(caption)))
        }
      })
    }))
  } else if b.t == "notes" {
    // A chapter's endnotes, numbered, with the text hanging.
    block(sticky: true, above: 2 * line-pitch, below: line-pitch - gap, width: 100%, align(
      if s.heading_align == "left" { left } else { center },
      text(font: s.heading_font, weight: "semibold", { pre; mk((k: "head")); "Notes" }),
    ))
    set text(size: 0.88em)
    for note in b.notes {
      grid(
        columns: (1.8em, 1fr),
        row-gutter: 0pt,
        text(number-type: "lining", str(note.n) + "."),
        note.paragraphs.map(p => par(runs(p))).join(),
      )
      v(gap, weak: true)
    }
  } else if b.t == "verse" {
    // Poetry: each line its own paragraph, wrapped lines hanging; a stanza
    // opens with one blank line, so the text stays on the line grid.
    set par(justify: false, first-line-indent: 0pt, hanging-indent: 2em)
    block(above: if b.stanza { gap + line-pitch } else { gap }, below: gap, width: 100%, {
      for (j, l) in b.lines.enumerate() {
        if j == 0 { par({ pre; if lead { mk((k: "text")) }; runs(l) }) } else { par(runs(l)) }
      }
    })
  } else if b.t == "break" {
    let marker = { pre; mk((k: "break", ornament: b.ornament, scene: b.at("scene", default: none))) }
    if b.ornament { glyph-line(s.scene_break_glyph, marker: marker) } else {
      block(sticky: true, height: body-size, above: gap, below: gap, width: 100%, marker)
    }
  } else if b.t == "quote" {
    block(above: gap + line-pitch / 2, below: gap + line-pitch / 2, pad(x: indent, b.blocks.enumerate().map(((j, x)) => block-of(x, pre: if j == 0 { pre })).join()))
  } else if b.t == "list" {
    let items = b.items.enumerate().map(((i, item)) => item
      .enumerate()
      .map(((j, x)) => block-of(x, pre: if i == 0 and j == 0 { pre }))
      .join())
    block(above: gap + line-pitch / 2, below: gap + line-pitch / 2, if b.ordered { enum(..items) } else { list(..items) })
  }
}

// The first paragraph after a heading carries a marker, so preflight can
// tell when the two land on different pages. `lead` marks the first block.
// A drop-cap paragraph takes the plain paragraph after it along, so that
// paragraph can carry on beside the initial when the first one is short.
#let plain-par(b) = (
  b != none and b.t == "p" and b.at("drop", default: none) == none and b.at("align", default: "start") == "start"
)
#let blocks(bs, lead: false, marks: false) = {
  let prev = if lead { "h" } else { none }
  let skip = false
  for (i, b) in bs.enumerate() {
    if skip {
      skip = false
      prev = b.t
      continue
    }
    let next = bs.at(i + 1, default: none)
    let takes = b.t == "p" and b.at("drop", default: none) != none and plain-par(next)
    block-of(
      b,
      lead: prev == "h",
      pre: if marks { page-mark(i) },
      follow: if takes { next },
      follow-pre: if takes and marks { page-mark(i + 1) },
    )
    skip = takes
    prev = b.t
  }
}

// ---------------------------------------------------------------------------
// Running heads and folios
// ---------------------------------------------------------------------------

// The section covering `page`, and whether `page` is its first page.
#let section-at(page) = {
  let marks = query(<sec>)
  let found = none
  let i = 0
  while i + 1 < marks.len() {
    let a = marks.at(i)
    let b = marks.at(i + 1)
    if a.location().page() <= page and b.location().page() >= page {
      found = (info: a.value, opener: a.location().page() == page)
    }
    i += 2
  }
  found
}

#let head-style(body) = {
  set text(size: 0.85em)
  if s.small_caps_running_heads { smallcaps(all: true, text(tracking: 0.06em, body)) } else { emph(body) }
}

#let header = context {
  let p = here().page()
  let sec = section-at(p)
  if sec == none or sec.opener or not sec.info.heads or s.running_heads == "none" { return }
  let verso = calc.even(p)
  let body = if s.running_heads == "author_title" {
    if verso { data.author } else { data.title }
  } else {
    if verso { data.title } else { sec.info.title }
  }
  align(center, head-style(body))
}

#let footer = context {
  let p = here().page()
  let sec = section-at(p)
  if sec == none or not sec.info.folio { return }
  set text(size: 0.85em)
  align(center, counter(page).display(sec.info.folios))
}

#let mark-start(info) = [#metadata(info) <sec>]
#let mark-end = [#metadata(none) <sec>]

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

#let m = s.margins_in
// Bleed sits outside the trim, on the top, bottom and outside edges; Typst
// writes the matching TrimBox into the PDF.
#let bleed = if s.bleed { 0.125in } else { 0in }
#set page(
  width: inch(s.trim_width_in),
  height: inch(s.trim_height_in),
  margin: (inside: inch(m.inside), outside: inch(m.outside), top: inch(m.top), bottom: inch(m.bottom)),
  bleed: (inside: 0in, outside: bleed, y: bleed),
  binding: left,
  header: header,
  footer: footer,
  header-ascent: 40%,
  footer-descent: 40%,
)

// ---------------------------------------------------------------------------
// Sections
// ---------------------------------------------------------------------------

#let start-page(rule) = {
  if rule == "recto" { pagebreak(weak: true, to: "odd") } else if rule == "verso" {
    pagebreak(weak: true, to: "even")
  } else { pagebreak(weak: true) }
}

#let chapter-heading(c) = {
  let number = if s.chapter_number_style == "word" {
    smallcaps(all: true, text(tracking: 0.08em, c.number_text))
  } else if s.chapter_number_style == "numeral" {
    text(font: s.heading_font, size: 2.6em, c.number_text)
  } else if s.chapter_number_style == "ornament" {
    text(font: s.heading_font, size: 1.4em, s.scene_break_glyph)
  }
  let title-size = if s.at("verse", default: false) { 1.4em } else { 1.9em }
  let title = if c.show_title { text(font: s.heading_font, size: title-size, weight: "semibold", runs(c.title_runs)) }
  let al = if s.heading_align == "left" { left } else { center }
  set par(justify: false, leading: 0.4em)
  mk((k: "head", chapter: c.title))
  // A run-on poem's title moves with its first lines; an opener's never needs to.
  block(width: 100%, below: 2 * line-pitch, sticky: c.at("run_on", default: false), align(al, {
    if number != none { block(below: 0.9em, number) }
    if title != none { block(title) }
  }))
}

#let chapter(c) = {
  // Run-on chapters (poems) follow the one before after two blank lines.
  let run-on = c.at("run_on", default: false)
  if run-on { v(2 * line-pitch, weak: true) } else { start-page(if c.recto { "recto" } else { "next" }) }
  mark-start((kind: "chapter", title: c.title, heads: true, folio: true, folios: "1"))
  if c.at("reset_folio", default: false) { counter(page).update(1) }
  chapter-count.step()
  [#metadata(c.title) <toc>]
  if not run-on { v(inch(s.chapter_sink_in)) }
  chapter-heading(c)
  blocks(c.blocks, lead: true, marks: s.at("page_marks", default: false))
  mk((k: "end", chapter: c.title))
  mark-end
}

#let part(p) = {
  start-page("recto")
  mark-start((kind: "part", title: p.title, heads: false, folio: false, folios: "1"))
  if p.at("reset_folio", default: false) { counter(page).update(1) }
  part-count.step()
  v(1fr)
  align(center, text(font: s.heading_font, size: 2.2em, weight: "semibold", { if s.at("page_marks", default: false) { part-mark }; p.title }))
  v(2fr)
  mark-end
}

#let contents(m) = context {
  let entries = query(<toc>)
  set par(justify: false)
  for e in entries {
    let n = counter(page).at(e.location()).first()
    block(spacing: gap + line-pitch / 3, grid(
      columns: (1fr, auto),
      column-gutter: 1em,
      e.value, numbering("1", n),
    ))
  }
}

#let matter(m) = {
  start-page(m.start)
  mark-start((kind: "matter", title: m.at("title", default: ""), heads: m.heads, folio: m.folio, folios: m.folios))
  if m.at("reset_folio", default: false) { counter(page).update(1) }
  let display = m.layout
  if display == "title" and m.blocks.len() > 0 {
    // A title page picture from the manuscript.
    v(1fr)
    align(center, blocks(m.blocks))
    v(1fr)
  } else if display == "title" {
    set par(justify: false)
    v(1fr)
    align(center, {
      text(font: s.heading_font, size: 2.6em, weight: "semibold", data.title)
      if m.at("subtitle", default: none) != none {
        v(0.6em)
        text(font: s.heading_font, size: 1.3em, style: "italic", m.subtitle)
      }
      if m.at("series_line", default: none) != none {
        v(1.2em)
        text(size: 0.95em, tracking: 0.04em, m.series_line)
      }
      v(2.5em)
      text(size: 1.3em, smallcaps(all: true, text(tracking: 0.08em, data.author)))
    })
    v(2fr)
    if m.at("imprint", default: none) != none { align(center, text(size: 0.9em, m.imprint)) }
  } else if display == "half_title" {
    v(1fr)
    align(center, text(font: s.heading_font, size: 1.8em, data.title))
    v(2fr)
  } else if display == "centered" {
    set par(justify: false)
    v(1fr)
    align(center, blocks(m.blocks))
    v(2fr)
  } else if display == "copyright" {
    set par(justify: false)
    set text(size: 0.82em)
    v(1fr)
    blocks(m.blocks)
  } else {
    v(inch(s.chapter_sink_in) / 2)
    if m.at("heading", default: none) != none {
      block(width: 100%, below: 2 * line-pitch, align(
        if s.heading_align == "left" { left } else { center },
        text(font: s.heading_font, size: 1.6em, weight: "semibold", m.heading),
      ))
    }
    if display == "contents" { contents(m) } else if display == "list" {
      set par(justify: false)
      align(center, {
        set par(spacing: line-pitch / 2)
        blocks(m.blocks)
      })
    } else { blocks(m.blocks) }
  }
  mark-end
}

#for sec in data.sections {
  if sec.kind == "chapter" { chapter(sec) } else if sec.kind == "part" { part(sec) } else { matter(sec) }
}

// Pad to an even page count, and to a blank last page when the platform asks.
// The marker stays on the last page of text; asking for the context's own
// page instead would move it onto the padding and never settle.
#metadata(none) <book-end>
#context {
  let p = locate(<book-end>).page()
  let extra = if s.blank_last_page { if calc.even(p) { 2 } else { 1 } } else if calc.odd(p) { 1 } else { 0 }
  for _ in range(extra) {
    pagebreak()
  }
  if extra > 0 { box() }
}
