use super::*;

#[test]
fn test_rtf_to_html_plain_text() {
    let rtf = r"{\rtf1\ansi\deff0{\fonttbl{\f0 Times New Roman;}}Hello world.}";
    let html = rtf_to_html(rtf);
    assert!(html.contains("<p>Hello world.</p>"), "got: {html}");
}

#[test]
fn test_rtf_to_html_bold() {
    let rtf = r"{\rtf1\ansi \b Bold\b0  normal}";
    let html = rtf_to_html(rtf);
    assert!(html.contains("<strong>Bold</strong>"), "got: {html}");
    assert!(html.contains("normal"), "got: {html}");
}

#[test]
fn test_rtf_to_html_italic() {
    let rtf = r"{\rtf1\ansi \i Italic\i0  text}";
    let html = rtf_to_html(rtf);
    assert!(html.contains("<em>Italic</em>"), "got: {html}");
}

#[test]
fn test_rtf_to_html_underline() {
    let rtf = r"{\rtf1\ansi \ul Underlined\ulnone  text}";
    let html = rtf_to_html(rtf);
    assert!(html.contains("<u>Underlined</u>"), "got: {html}");
}

#[test]
fn test_rtf_to_html_combined_formatting() {
    let rtf = r"{\rtf1\ansi \b\i Bold italic\i0\b0  plain}";
    let html = rtf_to_html(rtf);
    assert!(
        html.contains("<strong><em>Bold italic</em></strong>"),
        "got: {html}"
    );
}

#[test]
fn test_rtf_to_html_multiple_paragraphs() {
    let rtf = r"{\rtf1\ansi First paragraph.\par Second paragraph.}";
    let html = rtf_to_html(rtf);
    assert!(html.contains("<p>First paragraph.</p>"), "got: {html}");
    assert!(html.contains("<p>Second paragraph.</p>"), "got: {html}");
}

#[test]
fn test_rtf_to_html_unicode() {
    let rtf = r"{\rtf1\ansi Smart \u8220?quote\u8221?}";
    let html = rtf_to_html(rtf);
    assert!(html.contains("\u{201C}"), "got: {html}");
    assert!(html.contains("\u{201D}"), "got: {html}");
}

#[test]
fn test_rtf_to_html_hex_char() {
    let rtf = r"{\rtf1\ansi caf\'e9}";
    let html = rtf_to_html(rtf);
    assert!(html.contains("caf\u{e9}"), "got: {html}");
}

#[test]
fn test_rtf_to_html_escaped_braces() {
    let rtf = r"{\rtf1\ansi Open \{ and close \}}";
    let html = rtf_to_html(rtf);
    assert!(html.contains("{"), "got: {html}");
    assert!(html.contains("}"), "got: {html}");
}

#[test]
fn test_rtf_to_html_empty() {
    let rtf = r"{\rtf1\ansi}";
    let html = rtf_to_html(rtf);
    assert_eq!(html, "");
}

#[test]
fn test_rtf_to_html_pard_resets_formatting() {
    let rtf = r"{\rtf1\ansi \b Bold\pard  plain}";
    let html = rtf_to_html(rtf);
    assert!(html.contains("<strong>Bold</strong>"), "got: {html}");
    assert!(html.contains("plain"), "got: {html}");
}

#[test]
fn test_rtf_to_html_skips_fonttbl() {
    let rtf = r"{\rtf1\ansi{\fonttbl{\f0\froman Times New Roman;}{\f1\fswiss Arial;}}Hello.}";
    let html = rtf_to_html(rtf);
    assert!(!html.contains("Times"), "got: {html}");
    assert!(html.contains("Hello."), "got: {html}");
}

#[test]
fn test_rtf_to_html_skips_colortbl() {
    let rtf = r"{\rtf1\ansi{\colortbl;\red0\green0\blue0;\red255\green0\blue0;}Some text.}";
    let html = rtf_to_html(rtf);
    assert!(!html.contains("red"), "got: {html}");
    assert!(html.contains("Some text."), "got: {html}");
}

#[test]
fn test_rtf_to_html_li720_blockquote() {
    // Kindling's RTF writer indents block quotes with \pard\li720.
    let rtf = r"{\rtf1\ansi\pard\li720\i Quoted line\i0\par}";
    let html = rtf_to_html(rtf);
    assert!(
        html.contains("<blockquote>") && html.contains("</blockquote>"),
        "expected blockquote wrapper, got: {html}"
    );
    assert!(html.contains("Quoted line"), "got: {html}");
}

#[test]
fn test_rtf_to_html_li360_not_blockquote() {
    let rtf = r"{\rtf1\ansi\pard\li360 Indented\par}";
    let html = rtf_to_html(rtf);
    assert!(
        !html.contains("<blockquote>"),
        "li360 should stay plain paragraph, got: {html}"
    );
    assert!(html.contains("Indented"), "got: {html}");
}

/// Any C1 control character (U+0080–U+009F) in imported prose is invisible
/// garbage; cp1252 text must never decode to one.
fn assert_no_c1_controls(html: &str) {
    assert!(
        !html.chars().any(|c| ('\u{80}'..='\u{9F}').contains(&c)),
        "C1 control characters in: {html:?}"
    );
}

#[test]
fn test_rtf_to_html_cocoa_scrivener_document() {
    // Shape of a Scrivener 3 (macOS) content.rtf written by Cocoa.
    let rtf = "{\\rtf1\\ansi\\ansicpg1252\\cocoartf2761\n\
\\cocoatextscaling0\\cocoaplatform0{\\fonttbl\\f0\\fnil\\fcharset0 Palatino-Roman;}\n\
{\\colortbl;\\red255\\green255\\blue255;}\n\
{\\*\\expandedcolortbl;;}\n\
\\pard\\tx360\\sl264\\slmult1\\pardirnatural\\partightenfactor0\n\
\n\
\\f0\\fs26 \\cf0 It\\'92s the first paragraph \\'97 with a dash.\\\n\
\\tab Second paragraph opens with a tab.\\\n\
\\\n\
Third, after a blank line.}";
    let html = rtf_to_html(rtf);
    assert_eq!(
        html,
        "<p>It\u{2019}s the first paragraph \u{2014} with a dash.</p>\
<p>\tSecond paragraph opens with a tab.</p>\
<p>Third, after a blank line.</p>"
    );
}

#[test]
fn test_rtf_to_html_backslash_newline_is_paragraph_break() {
    let rtf = "{\\rtf1\\ansi First.\\\nSecond.\\\r\nThird.}";
    let html = rtf_to_html(rtf);
    assert_eq!(html, "<p>First.</p><p>Second.</p><p>Third.</p>");
}

#[test]
fn test_rtf_to_html_cp1252_quotes_and_dashes() {
    let rtf = r"{\rtf1\ansi\ansicpg1252 \'93Don\'92t,\'94 she said \'96 twice \'97 then\'85 \'80}";
    let html = rtf_to_html(rtf);
    assert_eq!(
            html,
            "<p>\u{201C}Don\u{2019}t,\u{201D} she said \u{2013} twice \u{2014} then\u{2026} \u{20AC}</p>"
        );
    assert_no_c1_controls(&html);
}

#[test]
fn test_rtf_to_html_cp1252_is_default_codepage() {
    // No \ansicpg: RTF's default ANSI code page is cp1252.
    let html = rtf_to_html(r"{\rtf1\ansi It\'92s caf\'e9.}");
    assert_eq!(html, "<p>It\u{2019}s caf\u{e9}.</p>");
}

#[test]
fn test_rtf_to_html_respects_latin1_codepage() {
    // Latin-1 has no printable characters at 0x80–0x9F; drop, don't mangle.
    let html = rtf_to_html(r"{\rtf1\ansi\ansicpg28591 caf\'e9\'92}");
    assert_eq!(html, "<p>caf\u{e9}</p>");
}

#[test]
fn test_rtf_to_html_undefined_cp1252_byte_dropped() {
    let html = rtf_to_html(r"{\rtf1\ansi a\'81b\'9dc}");
    assert_eq!(html, "<p>abc</p>");
}

#[test]
fn test_rtf_to_html_tab_kept() {
    let html = rtf_to_html(r"{\rtf1\ansi Name:\tab Value}");
    assert_eq!(html, "<p>Name:\tValue</p>");
}

#[test]
fn test_rtf_to_html_line_is_soft_break() {
    // Kindling's RTF writer writes <br> as \line.
    let html = rtf_to_html(r"{\rtf1\ansi Line one\line Line two\par Next}");
    assert_eq!(html, "<p>Line one<br>Line two</p><p>Next</p>");
}

#[test]
fn test_rtf_to_html_cocoa_line_separator_is_soft_break() {
    let html = rtf_to_html(r"{\rtf1\ansi\uc0 Line one\u8232 Line two}");
    assert_eq!(html, "<p>Line one<br>Line two</p>");
}

#[test]
fn test_rtf_to_html_skips_pict_hex() {
    // Windows RTF (Word, Scrivener for Windows) embeds images as hex.
    let rtf = r"{\rtf1\ansi Before.{\pict\wmetafile8\picw529\pich529 010009000003a2 ffd8ffe000104a46}\par
{\*\shppict{\pict\pngblip 89504e470d0a1a0a}}{\nonshppict{\pict\wmetafile8 0100090000}}After.}";
    let html = rtf_to_html(rtf);
    assert_eq!(html, "<p>Before.</p><p>After.</p>");
}

#[test]
fn test_rtf_to_html_skips_cocoa_attachment_and_list_templates() {
    let rtf = r"{\rtf1\ansi {{\NeXTGraphic Pasted Graphic.png \width100 \height100}}Text{\pn\pnlvlblt{\pntxtb \'b7}} more}";
    let html = rtf_to_html(rtf);
    assert_eq!(html, "<p>Text more</p>");
}

#[test]
fn test_rtf_to_html_escaped_brace_in_skipped_group() {
    // An escaped brace inside a skipped group must not unbalance it.
    let html = rtf_to_html(r"{\rtf1\ansi{\info{\title A \{ B}}Body text.}");
    assert_eq!(html, "<p>Body text.</p>");
}

#[test]
fn test_rtf_to_html_unicode_hex_fallback_not_duplicated() {
    // Word writes \uN followed by an \'hh ANSI fallback (default \uc1).
    let html = rtf_to_html(r"{\rtf1\ansi \u8220\'93Hi\u8221\'94}");
    assert_eq!(html, "<p>\u{201C}Hi\u{201D}</p>");
}

#[test]
fn test_rtf_to_html_uc_skip_count() {
    // \uc0 (what Cocoa writes): nothing follows, so "?" is real text.
    let html = rtf_to_html(r"{\rtf1\ansi\uc0 Why\u8253 ?}");
    assert_eq!(html, "<p>Why\u{203D}?</p>");
    // \uc2: two fallback characters to discard.
    let html = rtf_to_html(r"{\rtf1\ansi\uc2 a\u8212 --b}");
    assert_eq!(html, "<p>a\u{2014}b</p>");
}

#[test]
fn test_rtf_to_html_unicode_surrogate_pair() {
    let html = rtf_to_html(r"{\rtf1\ansi Cat \u-10179?\u-8704?}");
    assert_eq!(html, "<p>Cat \u{1F600}</p>");
}

#[test]
fn test_rtf_to_html_group_scopes_formatting() {
    let html = rtf_to_html(r"{\rtf1\ansi {\b bold} plain {\i it} \ul u\ul0  done}");
    assert_eq!(
        html,
        "<p><strong>bold</strong> plain <em>it</em> <u>u</u> done</p>"
    );
}

#[test]
fn test_rtf_to_html_drops_cocoa_image_attachment_placeholder() {
    // Scrivener 3 / TextEdit (Cocoa) output for a pasted image: the
    // NeXTGraphic group is followed by a U+00AC placeholder in the outer group.
    let rtf = "{\\rtf1\\ansi\\ansicpg1252\\cocoartf2761\n\
\\cocoatextscaling0\\cocoaplatform0{\\fonttbl\\f0\\fnil\\fcharset0 Palatino-Roman;}\n\
{\\colortbl;\\red255\\green255\\blue255;}\n\
{\\*\\expandedcolortbl;;}\n\
\\pard\\tx360\\sl264\\slmult1\\pardirnatural\\partightenfactor0\n\
\n\
\\f0\\fs26 \\cf0 Before the picture.\\\n\
{{\\NeXTGraphic Pasted Graphic.png \\width2400 \\height1600 \\appleattachmentpadding0 \\appleembedtype0 \\appleaqc\n\
}\\'ac}\\\n\
Inline {{\\NeXTGraphic icon.tiff \\width240 \\height240 \\appleattachmentpadding0 \\appleembedtype0 \\appleaqc\n\
}\\'ac} image, and 5 \\'ac 3 stays.}";
    let html = rtf_to_html(rtf);
    assert_eq!(
        html,
        "<p>Before the picture.</p><p>Inline  image, and 5 \u{ac} 3 stays.</p>"
    );
}

#[test]
fn test_rtf_to_html_drops_object_replacement_character() {
    let rtf = concat!(r"{\rtf1\ansi\uc0 A\u", "65532 B}");
    assert_eq!(rtf_to_html(rtf), "<p>AB</p>");
}

#[test]
fn test_rtf_to_html_honours_declared_codepages() {
    // Cyrillic (1251), Central European (1250), Greek (1253).
    let html = rtf_to_html(r"{\rtf1\ansi\ansicpg1251 \'cf\'f0\'e8\'e2\'e5\'f2}");
    assert_eq!(html, "<p>\u{41f}\u{440}\u{438}\u{432}\u{435}\u{442}</p>");
    let html = rtf_to_html(r"{\rtf1\ansi\ansicpg1250 \'b9 \'9a}");
    assert_eq!(html, "<p>\u{105} \u{161}</p>");
    let html = rtf_to_html(r"{\rtf1\ansi\ansicpg1253 \'e1\'e2}");
    assert_eq!(html, "<p>\u{3b1}\u{3b2}</p>");
    // Double-byte code page: consecutive escapes form one character.
    let html = rtf_to_html(r"{\rtf1\ansi\ansicpg932 \'82\'a0}");
    assert_eq!(html, "<p>\u{3042}</p>");
    // Mac Roman via the \mac charset.
    let html = rtf_to_html(r"{\rtf1\mac caf\'8e}");
    assert_eq!(html, "<p>caf\u{e9}</p>");
    // Unknown code page falls back to cp1252.
    let html = rtf_to_html(r"{\rtf1\ansi\ansicpg99999 It\'92s}");
    assert_eq!(html, "<p>It\u{2019}s</p>");
}

#[test]
fn test_html_escape() {
    assert_eq!(html_escape("a & b < c > d"), "a &amp; b &lt; c &gt; d");
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn pictures_go_to_the_resolver() {
    let png = crate::test_images::png(4, 4, (1, 2, 3));
    let rtf = format!(
        "{{\\rtf1 Before.\\par {{\\*\\shppict{{\\pict{{\\*\\picprop}}\\picscalex50\\picw100\\pich100\\picwgoal2880\\pichgoal2880\\pngblip{{\\*\\blipuid 0123456789abcdef0123456789abcdef}}\n{}}}}}{{\\nonshppict{{\\pict\\wmetafile8 00ff}}}}After.\\par {{{{\\NeXTGraphic Pasted Graphic.png \\width5760 \\height2880 \\appleattachmentpadding0}}\u{AC}}}{{\\pict\\wmetafile8 0102}}}}",
        hex(&png)
    );
    let mut seen = Vec::new();
    let html = rtf_to_html_with_pictures(&rtf, &mut |picture| {
        seen.push(picture);
        Some(format!("<figure>{}</figure>", seen.len()))
    });
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert_eq!(
        seen[0],
        RtfPicture::Data {
            bytes: png,
            width_in: Some(1.0)
        }
    );
    assert_eq!(
        seen[1],
        RtfPicture::File {
            name: "Pasted Graphic.png".into(),
            width_in: Some(4.0)
        }
    );
    assert_eq!(
        html,
        "<p>Before.</p><figure>1</figure><p>After.</p><figure>2</figure>"
    );
    // Without a resolver the pictures are simply left out.
    assert_eq!(rtf_to_html(&rtf), "<p>Before.</p><p>After.</p>");
}

#[test]
fn a_picture_in_a_quote_closes_the_quote() {
    let rtf = r"{\rtf1\li1440 Quoted.\par {\pict\jpegblip ffd8ff00}\pard Plain.\par}";
    let html = rtf_to_html_with_pictures(rtf, &mut |_| Some("<figure></figure>".into()));
    assert_eq!(
        html,
        "<blockquote><p>Quoted.</p></blockquote><figure></figure><p>Plain.</p>"
    );
}

#[test]
fn picture_groups_without_usable_data_are_none() {
    assert_eq!(
        parse_picture(RtfSkippedGroup::Other, "\\pict\\pngblip 89504e47"),
        None
    );
    assert_eq!(
        parse_picture(RtfSkippedGroup::Picture, "\\pict\\wmetafile8 0011"),
        None
    );
    assert_eq!(
        parse_picture(RtfSkippedGroup::Picture, "\\pict\\pngblip 0011"),
        None
    );
    assert_eq!(parse_picture(RtfSkippedGroup::Picture, "no picture"), None);
    assert_eq!(
        parse_picture(RtfSkippedGroup::Attachment, "\\NeXTGraphic  "),
        None
    );
    assert_eq!(control_param("\\width", "width"), None);
}
