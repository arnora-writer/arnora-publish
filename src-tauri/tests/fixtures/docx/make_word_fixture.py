import sys
from docx import Document
from docx.shared import Pt
from docx.oxml.ns import qn
from docx.oxml import OxmlElement
d = Document()
d.core_properties.title = "The Lantern Keeper"
d.add_paragraph("The Lantern Keeper", style="Title")
d.add_paragraph("Copyright 2026 Example Author. All rights reserved.")
d.add_paragraph("For everyone who kept a light on.")
d.add_heading("Part One: Autumn", level=1)
d.add_paragraph("A part epigraph that has nowhere to go.")
d.add_heading("Chapter 1: The Mill", level=2)
p = d.add_paragraph("\tThe mill wheel turned ")
r = p.add_run("slowly"); r.italic = True
p.add_run(", and the ")
r = p.add_run("Lantern Guild"); r.font.small_caps = True
p.add_run(" kept "); r = p.add_run("watch"); r.bold = True; p.add_run(".")
d.add_paragraph('"Who\'s there?" she said.')
d.add_paragraph("* * *")
d.add_paragraph("Morning came grey and wet.")
quote = d.add_paragraph("Light the lamps, keep the road.", style="Quote")
d.add_paragraph("First, find oil.", style="List Number")
d.add_paragraph("Second, find wicks.", style="List Number")
d.add_heading("Chapter 2: The Road", level=2)
p = d.add_paragraph("Line one"); p.add_run().add_break(); p.add_run("line two")
d.add_paragraph("#")
d.add_paragraph("The road went on.")
d.add_heading("Part Two: Winter", level=1)
d.add_heading("Chapter 3: Snow", level=2)
p = d.add_paragraph("Snow fell ")
r = p.add_run("not"); r.underline = True
p.add_run(" softly but "); r = p.add_run("hard"); r.font.strike = True; p.add_run(".")
d.add_paragraph("")
d.add_paragraph("")
d.add_paragraph("After the blank lines.")
d.save(sys.argv[1])
