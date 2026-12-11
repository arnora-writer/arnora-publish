// Arnora Publish cover builder: the full wraparound print cover.
//
// Measurements come from the cover spec (`commands/publish/cover_spec.rs`),
// everything else from `book.json` (`commands/publish/cover_build.rs`). Art
// arrives as files named in `cover.front`, `back`, `logo` and `photo` (none
// when unused), such as front.jpg. The
// blurb and spine text are JSON data, never markup.

#let data = json("book.json")
#let c = data.spec
#let k = data.cover
#let inch(x) = x * 1in

#let paper = rgb(k.background)
#let ink = rgb(k.text_colour)

#set document(title: "Cover: " + c.title)
#set page(width: inch(c.fullWidthIn), height: inch(c.fullHeightIn), margin: 0pt, fill: paper)
#set text(font: k.body_font, size: 10.5pt, fill: ink, fallback: false, hyphenate: false)

#let at(x, y, body) = place(top + left, dx: inch(x), dy: inch(y), body)
// An image filling a box, cropped to it ("cover" fit).
#let fill-image(path, x, y, w, h) = at(x, y, box(width: inch(w), height: inch(h), clip: true, image(path, width: 100%, height: 100%, fit: "cover")))

// Back: from the left edge (bleed or wrap) to the spine.
#let back-w = c.spine.x
#if k.back != none { fill-image(k.back, 0, 0, back-w, c.fullHeightIn) }

// Front: from the spine to the right edge, hinge and bleed included.
#let front-x = c.spine.x + c.spine.width
#if k.front != none { fill-image(k.front, front-x, 0, c.fullWidthIn - front-x, c.fullHeightIn) }

// Spine.
#at(c.spine.x, 0, rect(width: inch(c.spine.width), height: inch(c.fullHeightIn), fill: paper, stroke: none))
#let spine-room = calc.max(c.spine.width - 2 * c.spineTextClearanceIn, 0)
#let logo-h = if k.logo != none { calc.min(0.45, spine-room * 1.2) } else { 0 }
#if k.logo != none and spine-room > 0.05 {
  at(
    c.spine.x + c.spineTextClearanceIn,
    c.spine.y + c.spine.height - c.safeIn - logo-h,
    box(width: inch(spine-room), height: inch(logo-h), image(k.logo, width: 100%, height: 100%, fit: "contain")),
  )
}
#if k.spine_text and c.spineTextAllowed and spine-room > 0.05 {
  let size = calc.min(14, spine-room * 72 * 0.62) * 1pt
  let length = c.spine.height - 2 * c.safeIn - (if k.logo != none { logo-h + 0.15 } else { 0 })
  // Reads top to bottom, as on books printed in North America and the UK.
  at(c.spine.x + c.spineTextClearanceIn, c.spine.y + c.safeIn, box(
    width: inch(spine-room),
    height: inch(length),
    align(center + horizon, rotate(90deg, reflow: true, box(width: inch(length), {
      set text(size: size, fill: ink)
      grid(
        columns: (1fr, auto),
        align: (left + horizon, right + horizon),
        text(font: k.heading_font, weight: "semibold", k.spine_title),
        text(k.spine_author),
      )
    }))),
  ))
}

// Back text: inside the back panel's safe area with a little air, above the
// barcode (and the author photo when there is one). The first paragraph is
// the hook, set larger in the heading font.
#let gap = 0.2
#let pad = 0.25
#let text-x = c.back.x + c.safeIn + pad
#let text-y = c.back.y + c.safeIn + pad
#let text-w = c.back.width - 2 * (c.safeIn + pad)
#let photo-w = 1.1
#let photo-h = 1.4
#let photo-fits = k.photo != none and (text-w - c.barcode.width - gap) >= photo-w
#let foot = if photo-fits { calc.min(c.barcode.y, c.barcode.y + c.barcode.height - photo-h) } else { c.barcode.y }
#let text-h = foot - gap - text-y
#if photo-fits {
  at(text-x, c.barcode.y + c.barcode.height - photo-h, box(width: inch(photo-w), height: inch(photo-h), clip: true, image(k.photo, width: 100%, height: 100%, fit: "cover")))
}
#if k.blurb.len() > 0 {
  let body = {
    set text(size: 11pt)
    set par(justify: false, leading: 0.62em, spacing: 1.1em)
    for (i, p) in k.blurb.enumerate() {
      if i == 0 {
        par(leading: 0.5em, text(font: k.heading_font, size: 15pt, weight: "semibold", p))
      } else { par(p) }
    }
  }
  at(text-x, text-y, box(width: inch(text-w), height: inch(text-h), clip: true, body))
  context {
    let needed = measure(block(width: inch(text-w), body)).height
    if needed > inch(text-h) { [#metadata(needed / 1in) <overflow>] }
  }
}

// Guides, for the preview only.
#if data.guides {
  let guide = rgb("#d6336c")
  let safe = rgb("#1c7ed6")
  let line-of(x, y, w, h, s) = at(x, y, rect(width: inch(w), height: inch(h), fill: none, stroke: s))
  for b in (c.back, c.front, c.spine) { line-of(b.x, b.y, b.width, b.height, 1pt + guide) }
  for b in (c.back, c.front) {
    line-of(b.x + c.safeIn, b.y + c.safeIn, b.width - 2 * c.safeIn, b.height - 2 * c.safeIn, (paint: safe, dash: "dashed", thickness: 0.8pt))
  }
  at(c.barcode.x, c.barcode.y, rect(width: inch(c.barcode.width), height: inch(c.barcode.height), fill: white.transparentize(30%), stroke: 1pt + guide, align(center + horizon, text(size: 8pt, fill: guide, font: "EB Garamond")[Barcode area])))
}
