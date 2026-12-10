// Arnora Publish cover-spec template: the full-wrap cover at actual size,
// with guides to place art over. Every number comes from `book.json`
// (built in `commands/publish/cover_spec.rs`); nothing here is book text
// read as markup.

#let data = json("book.json")
#let c = data.spec
#let inch(x) = x * 1in

#let guide = rgb("#c0392b")
#let safe = rgb("#1f6fb2")
#let ink = rgb("#2b2b2b")

#set document(title: "Cover spec: " + c.title)
#set page(width: inch(c.fullWidthIn), height: inch(c.fullHeightIn), margin: 0pt, fill: white)
#set text(font: "EB Garamond", size: 9pt, fill: ink, fallback: false)

#let at(b, body) = place(top + left, dx: inch(b.x), dy: inch(b.y), body)
#let rect-of(b, ..args) = at(b, rect(width: inch(b.width), height: inch(b.height), ..args))
#let inset(b, d) = (x: b.x + d, y: b.y + d, width: b.width - 2 * d, height: b.height - 2 * d)

// Bleed or wrap: everything outside the trim gets cut off or folded over.
#place(top + left, rect(width: 100%, height: 100%, fill: guide.lighten(88%), stroke: none))
#rect-of((x: c.back.x, y: c.back.y, width: c.front.x + c.front.width - c.back.x, height: c.back.height), fill: white, stroke: none)

// Spine (and hinges on a case laminate).
#rect-of(c.spine, fill: luma(235), stroke: none)
#if c.caseLaminate {
  rect-of((x: c.back.x + c.back.width, y: c.back.y, width: c.hingeIn, height: c.back.height), fill: luma(245), stroke: (paint: luma(160), dash: "dotted", thickness: 0.5pt))
  rect-of((x: c.front.x - c.hingeIn, y: c.front.y, width: c.hingeIn, height: c.front.height), fill: luma(245), stroke: (paint: luma(160), dash: "dotted", thickness: 0.5pt))
}

// Trim lines and safe areas.
#for panel in (c.back, c.front) {
  rect-of(panel, stroke: 0.75pt + guide)
  rect-of(inset(panel, c.safeIn), stroke: (paint: safe, dash: "dashed", thickness: 0.6pt))
}
#rect-of(c.spine, stroke: 0.75pt + guide)
#if c.spineTextAllowed {
  rect-of(
    (x: c.spine.x + c.spineTextClearanceIn, y: c.spine.y + c.safeIn, width: calc.max(c.spine.width - 2 * c.spineTextClearanceIn, 0), height: c.spine.height - 2 * c.safeIn),
    stroke: (paint: safe, dash: "dashed", thickness: 0.6pt),
  )
}

// Barcode box.
#rect-of(c.barcode, fill: white, stroke: 0.75pt + ink)
#at(c.barcode, box(width: inch(c.barcode.width), height: inch(c.barcode.height), align(center + horizon, text(size: 8pt)[Barcode \ #c.barcode.width × #c.barcode.height in])))

// Labels.
#let label(b, title, lines) = at(inset(b, c.safeIn + 0.15), box(width: inch(b.width - 2 * (c.safeIn + 0.15)), {
  text(size: 14pt, weight: "bold", fill: guide, title)
  v(4pt)
  for l in lines { block(spacing: 3pt, l) }
}))

#let fmt(x) = str(calc.round(x, digits: 3)) + " in"
#label(c.front, "FRONT COVER", (
  c.title,
  if c.author != "" { "by " + c.author },
).filter(l => l != none))
#label(c.back, "BACK COVER", (
  c.platform + (if c.caseLaminate { " case laminate" } else { " paperback" }) + ", " + str(c.trimWidthIn) + " × " + str(c.trimHeightIn) + " in trim",
  str(c.pageCount) + " pages, " + c.paper + " paper",
  "Spine " + fmt(c.spineWidthIn) + (if c.spineExact { "" } else { " (estimate: check the platform template)" }),
  "Full cover " + fmt(c.fullWidthIn) + " × " + fmt(c.fullHeightIn) + ", " + str(c.fullWidthPx) + " × " + str(c.fullHeightPx) + " px at 300 DPI",
  (if c.caseLaminate { "Wrap " } else { "Bleed " }) + fmt(c.bleedIn) + (if c.caseLaminate { ", hinge " + fmt(c.hingeIn) } else { "" }) + ", safe area " + fmt(c.safeIn),
  if c.spineTextAllowed { "Spine text OK, keep " + fmt(c.spineTextClearanceIn) + " clear each side" } else { "Too few pages for spine text: leave the spine blank" },
  if c.isbn != none { "ISBN " + c.isbn },
  if data.open_errors > 0 { text(fill: guide, weight: "bold")[Not final: the interior has #data.open_errors preflight error(s) to fix.] },
  v(4pt),
  text(size: 7.5pt)[Red line: trim. Blue dashes: keep text inside. Tinted edge: #(if c.caseLaminate { "wrap" } else { "bleed" }), cut off or folded. Delete these guides before upload.],
  text(size: 7.5pt, c.templateNote),
).filter(l => l != none))
