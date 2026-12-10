/**
 * Matter pages (dedication, acknowledgements, about the author) are typed in a
 * plain text box. Paragraphs are separated by a blank line, a single line break
 * stays a line break, and *italic* and **bold** carry over. These helpers turn
 * that text into the small HTML subset the Book IR reads, and back.
 */

function escapeHtml(text: string): string {
  return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function inline(text: string): string {
  return escapeHtml(text)
    .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
    .replace(/\*(.+?)\*/g, "<em>$1</em>");
}

/** Text from the box to stored HTML. Empty text stores as "". */
export function textToHtml(text: string): string {
  return text
    .replace(/\r\n?/g, "\n")
    .split(/\n\s*\n/)
    .map((block) => block.trim())
    .filter(Boolean)
    .map((block) => `<p>${block.split("\n").map(inline).join("<br>")}</p>`)
    .join("");
}

function nodeText(node: Node): string {
  if (node.nodeType === 3) return node.textContent ?? "";
  if (node.nodeType !== 1) return "";
  const el = node as Element;
  const inner = Array.from(el.childNodes).map(nodeText).join("");
  switch (el.tagName.toLowerCase()) {
    case "br":
      return "\n";
    case "em":
    case "i":
      return inner ? `*${inner}*` : "";
    case "strong":
    case "b":
      return inner ? `**${inner}**` : "";
    default:
      return inner;
  }
}

/** Stored HTML to text for the box. */
export function htmlToText(html: string): string {
  if (!html.trim()) return "";
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, "text/html");
  const blocks: string[] = [];
  let loose = "";
  for (const node of Array.from(doc.body.childNodes)) {
    const tag = node.nodeType === 1 ? (node as Element).tagName.toLowerCase() : "";
    if (["p", "h1", "h2", "h3", "h4", "blockquote", "li", "div"].includes(tag)) {
      if (loose.trim()) blocks.push(loose.trim());
      loose = "";
      const text = nodeText(node).trim();
      if (text) blocks.push(text);
    } else {
      loose += nodeText(node);
    }
  }
  if (loose.trim()) blocks.push(loose.trim());
  return blocks.join("\n\n");
}
