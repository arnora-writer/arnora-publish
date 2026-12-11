use super::*;

#[test]
fn sentences_split_after_end_marks_and_keep_their_spaces() {
    assert_eq!(
        sentences("She ran. \u{201C}Wait!\u{201D} he said? Yes\u{2026} fine"),
        vec![
            "She ran. ",
            "\u{201C}Wait!\u{201D} ",
            "he said? ",
            "Yes\u{2026} ",
            "fine"
        ]
    );
    assert_eq!(sentences("No end mark"), vec!["No end mark"]);
    assert_eq!(sentences("Trailing. "), vec!["Trailing. "]);
    assert_eq!(sentences("A.B is one"), vec!["A.B is one"]);
    assert!(sentences("").is_empty());
}

#[test]
fn every_sentence_gets_a_numbered_kobo_span() {
    let body = "<section class=\"chapter\">\n<h1>One</h1>\n<p>First. Second <em>with stress.</em> Third</p>\n<p class=\"noindent\">Next &amp; last.</p>\n</section>\n";
    let out = add_kobo_spans(body);
    assert_eq!(
        out,
        "<section class=\"chapter\">\n<h1><span class=\"koboSpan\" id=\"kobo.1.1\">One</span></h1>\n<p><span class=\"koboSpan\" id=\"kobo.2.1\">First. </span><span class=\"koboSpan\" id=\"kobo.2.2\">Second </span><em><span class=\"koboSpan\" id=\"kobo.2.3\">with stress.</span></em><span class=\"koboSpan\" id=\"kobo.2.4\"> Third</span></p>\n<p class=\"noindent\"><span class=\"koboSpan\" id=\"kobo.3.1\">Next &amp; last.</span></p>\n</section>\n"
    );
}

#[test]
fn text_outside_paragraphs_and_skipped_elements() {
    let out = add_kobo_spans(
        "<div>Loose text.</div><style>p { x: y. }</style><img src=\"a.png\" alt=\"A.\"/>",
    );
    assert_eq!(
        out,
        "<div><span class=\"koboSpan\" id=\"kobo.1.1\">Loose text.</span></div><style>p { x: y. }</style><img src=\"a.png\" alt=\"A.\"/>"
    );
    // An unclosed tag at the end is copied as it is.
    assert_eq!(
        add_kobo_spans("<p>Hi</p><br"),
        "<p><span class=\"koboSpan\" id=\"kobo.1.1\">Hi</span></p><br"
    );
}

#[test]
fn the_body_is_wrapped_for_kobo() {
    assert_eq!(
        kobo_body("<p>Hi.</p>"),
        "<div id=\"book-columns\"><div id=\"book-inner\">\n<p><span class=\"koboSpan\" id=\"kobo.1.1\">Hi.</span></p></div></div>\n"
    );
}

#[test]
fn kepub_paths() {
    assert_eq!(kepub_path("/b/Book.epub"), "/b/Book.kepub.epub");
    assert_eq!(kepub_path("/b/Book.EPUB"), "/b/Book.kepub.epub");
    assert_eq!(kepub_path("/b/Book.kepub.epub"), "/b/Book.kepub.epub");
    assert_eq!(kepub_path("/b/Book"), "/b/Book.kepub.epub");
}
