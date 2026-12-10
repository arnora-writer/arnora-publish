import { describe, it, expect } from "vitest";
import { htmlToText, textToHtml } from "./matterText";

describe("textToHtml", () => {
  it("makes paragraphs, line breaks and emphasis", () => {
    expect(textToHtml("For *Mara*,\r\nwho kept the **ledger**.\n\n  \n\nAnd the tide.")).toBe(
      "<p>For <em>Mara</em>,<br>who kept the <strong>ledger</strong>.</p><p>And the tide.</p>"
    );
  });

  it("escapes markup and stores empty text as nothing", () => {
    expect(textToHtml("a < b & c > d")).toBe("<p>a &lt; b &amp; c &gt; d</p>");
    expect(textToHtml("  \n\n ")).toBe("");
  });
});

describe("htmlToText", () => {
  it("reads paragraphs, breaks and emphasis back", () => {
    expect(
      htmlToText(
        "<p>For <i>Mara</i>,<br>who kept the <b>ledger</b>.</p><!-- note --><h2>Thanks</h2><p><em></em><strong></strong></p>"
      )
    ).toBe("For *Mara*,\nwho kept the **ledger**.\n\nThanks");
  });

  it("keeps loose text between blocks", () => {
    expect(htmlToText("Loose <em>words</em><p>Block</p>tail")).toBe(
      "Loose *words*\n\nBlock\n\ntail"
    );
    expect(htmlToText("   ")).toBe("");
  });

  it("round-trips what the box writes", () => {
    const text = "Line one\nline *two*\n\n**Bold** end";
    expect(htmlToText(textToHtml(text))).toBe(text);
  });
});
