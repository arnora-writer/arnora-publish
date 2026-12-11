use super::*;
use crate::db::publish::EditionKind;
use typst::foundations::Str;
use uuid::Uuid;

fn marker(kind: &str, page: usize, y: f64, extra: &[(&str, Value)]) -> Marker {
    let mut info = Dict::new();
    info.insert("k".into(), Value::Str(Str::from(kind)));
    for (k, v) in extra {
        info.insert((*k).into(), v.clone());
    }
    Marker { info, page, y }
}

fn chapter(title: &str) -> (&'static str, Value) {
    ("chapter", Value::Str(Str::from(title)))
}

/// 0.75in top margin, 11pt type on 14pt lines, a 9in trim.
const M: Metrics = Metrics {
    top_pt: 54.0,
    height_pt: 648.0,
    pitch_pt: 14.0,
    body_pt: 11.0,
};

#[test]
fn isbns_are_checked_by_their_check_digit() {
    assert_eq!(isbn_problem("978-1-23456-789-7"), None);
    assert_eq!(isbn_problem("9781234567897"), None);
    assert_eq!(isbn_problem("0-306-40615-2"), None);
    assert_eq!(isbn_problem("0 8044 2957 X"), None);
    assert!(isbn_problem("978-1-23456-789-8")
        .unwrap()
        .contains("wrong check digit"));
    assert!(isbn_problem("0-306-40615-3")
        .unwrap()
        .contains("wrong check digit"));
    assert!(isbn_problem("12345").unwrap().contains("13 digits"));
    assert!(isbn_problem("97812345678AB").unwrap().contains("13 digits"));
}

#[test]
fn isbn_rules_follow_the_platform() {
    let mut edition = Edition::new(Uuid::new_v4(), "Ingram".into(), EditionKind::Ingram, 0);
    let missing = check_isbn(&edition, Some("IngramSpark"));
    assert_eq!(missing[0].code, "isbn-missing");
    assert!(missing[0].message.contains("IngramSpark"));
    assert!(check_isbn(&edition, None).is_empty());
    edition.isbn = Some("  ".into());
    assert_eq!(check_isbn(&edition, Some("X"))[0].code, "isbn-missing");
    edition.isbn = Some("978-1-23456-789-8".into());
    assert_eq!(check_isbn(&edition, None)[0].code, "isbn-invalid");
    edition.isbn = Some("978-1-23456-789-7".into());
    assert!(check_isbn(&edition, Some("X")).is_empty());
}

#[test]
fn errors_sort_first_and_block_export() {
    let issues = sorted(vec![
        Issue::warning("b", "Later.".into()).on(9),
        Issue::error("a", "First.".into()).on(4),
        Issue::warning("c", "Book-wide.".into()),
        Issue::error("d", "Second.".into()).on(7),
    ]);
    let codes: Vec<_> = issues.iter().map(|i| i.code).collect();
    assert_eq!(codes, ["a", "d", "c", "b"]);
    assert_eq!(error_count(&issues), 2);
    let msg = blocking_message(&issues).unwrap();
    assert!(msg.starts_with("Preflight found 2 problems"));
    assert!(msg.contains("First.") && msg.contains("Second."));
    assert_eq!(
        blocking_message(&issues[..1]).unwrap(),
        "Preflight found a problem to fix first. First."
    );
    assert_eq!(blocking_message(&issues[2..]), None);
    let json = serde_json::to_value(&issues[0]).unwrap();
    assert_eq!(json["severity"], "error");
    assert_eq!(json["page"], 4);
}

#[test]
fn a_heading_apart_from_its_first_line_is_flagged() {
    let marks = [
        marker("head", 11, 216.0, &[chapter("One")]),
        marker("text", 12, 54.0, &[]),
        marker("head", 13, 216.0, &[chapter("Two")]),
        marker("text", 13, 260.0, &[]),
        // A heading followed by something other than text is left alone.
        marker("head", 14, 500.0, &[]),
        marker("break", 15, 300.0, &[("ornament", Value::Bool(true))]),
    ];
    let issues = check_markers(&marks, M);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "heading-split");
    assert_eq!(issues[0].page, Some(11));
    assert!(issues[0].message.contains("starts page 12"));
}

#[test]
fn only_blank_breaks_at_a_page_top_are_flagged() {
    let scene = Uuid::new_v4();
    let marks = [
        marker(
            "break",
            20,
            55.0,
            &[
                ("ornament", Value::Bool(false)),
                ("scene", Value::Str(Str::from(scene.to_string()))),
            ],
        ),
        // A typed break inside a scene names no scene, so offers no fix.
        marker("break", 23, 54.0, &[("ornament", Value::Bool(false))]),
        marker("break", 21, 55.0, &[("ornament", Value::Bool(true))]),
        marker("break", 22, 300.0, &[("ornament", Value::Bool(false))]),
    ];
    let issues = check_markers(&marks, M);
    assert_eq!(issues.len(), 2, "{issues:?}");
    assert_eq!(issues[0].code, "break-at-page-edge");
    assert!(issues[0].message.contains("between pages 19 and 20"));
    assert_eq!(issues[0].fix, Some(Fix::Ornament { scene_id: scene }));
    let at = issues[0].at.unwrap();
    assert!((at - 55.0 / 648.0).abs() < 1e-4, "{at}");
    let json = serde_json::to_value(&issues[0]).unwrap();
    assert_eq!(json["fix"]["kind"], "ornament");
    assert_eq!(json["fix"]["sceneId"], scene.to_string());
    assert_eq!(issues[1].page, Some(23));
    assert_eq!(issues[1].fix, None);
}

#[test]
fn chapters_ending_with_a_line_or_two_alone_are_flagged() {
    // n lines end at top + n * pitch - gap (gap = 3pt).
    let end = |page, lines: f64, title: &str| {
        marker("end", page, 54.0 + lines * 14.0 - 3.0, &[chapter(title)])
    };
    let marks = [
        marker("head", 1, 216.0, &[chapter("One")]),
        end(2, 1.0, "One"),
        marker("head", 3, 216.0, &[chapter("Two")]),
        end(4, 2.0, "Two"),
        marker("head", 5, 216.0, &[chapter("Three")]),
        end(6, 3.0, "Three"),
        // An end marker that spilled to the very top holds no line.
        marker("head", 7, 216.0, &[chapter("Spill")]),
        marker("end", 8, 54.0, &[chapter("Spill")]),
        // Ending on the opener page itself is fine, however short.
        marker("head", 7, 216.0, &[chapter("Four")]),
        end(7, 1.0, "Four"),
        // An untitled chapter still gets named.
        marker("head", 9, 216.0, &[chapter("")]),
        end(10, 1.0, ""),
    ];
    let issues = check_markers(&marks, M);
    let found: Vec<_> = issues.iter().map(|i| (i.page, i.message.clone())).collect();
    assert_eq!(issues.len(), 3, "{found:?}");
    assert!(found[0]
        .1
        .starts_with("\u{201C}One\u{201D} ends with one line alone on page 2"));
    assert!(found[1].1.contains("two lines alone on page 4"));
    assert!(found[2].1.starts_with("A chapter ends with one line"));
}

#[test]
fn colour_is_found_for_black_and_white_printers() {
    use typst::layout::{Frame, FrameItem, Point, Size};
    use typst::visualize::{Color, Geometry, Paint};
    let shape = |color: Color| {
        FrameItem::Shape(
            Geometry::Rect(Size::new(Abs::pt(10.0), Abs::pt(10.0))).filled(Paint::Solid(color)),
            typst::syntax::Span::detached(),
        )
    };
    let grey = Color::from_u8(90, 90, 90, 255);
    let red = Color::from_u8(200, 20, 20, 255);
    assert!(!coloured(&Paint::Solid(Color::BLACK)));
    assert!(!coloured(&Paint::Solid(grey.clone())));
    assert!(coloured(&Paint::Solid(red.clone())));

    let size = Size::new(Abs::pt(100.0), Abs::pt(100.0));
    let mut plain = Frame::soft(size);
    plain.push(Point::zero(), shape(grey));
    let mut inner = Frame::soft(size);
    inner.push(Point::zero(), shape(red));
    let mut nested = Frame::soft(size);
    nested.push_frame(Point::zero(), inner);
    assert_eq!(first_coloured([&plain, &plain].into_iter()), None);
    assert_eq!(first_coloured([&plain, &nested].into_iter()), Some(2));
}
