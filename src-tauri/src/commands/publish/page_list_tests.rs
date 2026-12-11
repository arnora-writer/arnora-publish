use super::*;

fn mark(chapter: usize, block: usize, folio: i64) -> PageMark {
    PageMark {
        anchor: Anchor::Block(chapter, block),
        folio,
    }
}

fn labels(breaks: &PageBreaks, key: (usize, usize)) -> Vec<(String, String)> {
    breaks
        .get(&Anchor::Block(key.0, key.1))
        .map(|v| v.iter().map(|b| (b.id.clone(), b.label.clone())).collect())
        .unwrap_or_default()
}

#[test]
fn each_folio_is_marked_once_before_the_first_block_on_it() {
    let marks = [
        mark(1, 0, 1),
        mark(1, 1, 1),
        mark(1, 2, 2),
        // Page 3 starts inside block 2; block 3 starts on page 4.
        mark(1, 3, 4),
        // Chapter 2 opens on 6 (5 is blank).
        mark(2, 0, 6),
    ];
    let breaks = page_breaks(&marks);
    let s = |id: &str, l: &str| (id.to_string(), l.to_string());
    assert_eq!(labels(&breaks, (1, 0)), vec![s("page-1", "1")]);
    assert!(!breaks.contains_key(&Anchor::Block(1, 1)));
    assert_eq!(labels(&breaks, (1, 2)), vec![s("page-2", "2")]);
    assert_eq!(
        labels(&breaks, (1, 3)),
        vec![s("page-3", "3"), s("page-4", "4")]
    );
    assert_eq!(
        labels(&breaks, (2, 0)),
        vec![s("page-5", "5"), s("page-6", "6")]
    );
}

#[test]
fn restarted_numbering_keeps_ids_unique() {
    let breaks = page_breaks(&[mark(1, 0, 7), mark(2, 0, 1), mark(2, 1, 2)]);
    assert_eq!(labels(&breaks, (1, 0))[0].1, "7");
    assert_eq!(labels(&breaks, (2, 0)), vec![("page-2".into(), "1".into())]);
    assert_eq!(labels(&breaks, (2, 1)), vec![("page-3".into(), "2".into())]);
    assert!(page_breaks(&[]).is_empty());
}

#[test]
fn the_marker_is_an_empty_page_break_span() {
    let html = marker_html(&PageBreak {
        id: "page-3".into(),
        label: "12".into(),
    });
    assert_eq!(
        html,
        "<span epub:type=\"pagebreak\" role=\"doc-pagebreak\" id=\"page-3\" aria-label=\"12\"></span>\n"
    );
}

#[test]
fn part_pages_get_their_own_marker() {
    let marks = [
        PageMark {
            anchor: Anchor::Part(1),
            folio: 1,
        },
        mark(1, 0, 3),
    ];
    let breaks = page_breaks(&marks);
    assert_eq!(breaks[&Anchor::Part(1)][0].label, "1");
    assert_eq!(labels(&breaks, (1, 0)).len(), 2);
}
