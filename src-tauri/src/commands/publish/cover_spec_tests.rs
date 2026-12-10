use super::*;
use crate::db::publish::EditionKind;

fn kdp() -> &'static Platform {
    platform_for(EditionKind::Paperback).unwrap()
}

#[test]
fn kdp_paperback_follows_the_published_formula() {
    // 6x9in, 300 pages on white: spine 300 x 0.002252 = 0.676in, and the
    // full cover 0.125 + 6 + 0.676 + 6 + 0.125 = 12.926in by 9.25in.
    let spec = compute(kdp(), (6.0, 9.0), 300, Paper::White, "T", "A", None);
    assert_eq!(spec.spine_width_in, 0.676);
    assert_eq!(spec.full_width_in, 12.926);
    assert_eq!(spec.full_height_in, 9.25);
    assert_eq!((spec.full_width_px, spec.full_height_px), (3878, 2775));
    assert!(spec.spine_exact && !spec.case_laminate);
    assert!(spec.spine_text_allowed);
    assert_eq!(spec.paper, "white");
    // Back, spine and front sit edge to edge inside the bleed.
    assert_eq!(spec.back.x, 0.125);
    assert_eq!(spec.spine.x, 6.125);
    assert_eq!(spec.front.x, 6.801);
    // The barcode box: bottom right of the back, 0.25in from spine and foot.
    assert_eq!(spec.barcode.x, 3.875);
    assert_eq!(spec.barcode.y, 7.675);
    // Cream paper is thicker.
    let cream = compute(kdp(), (6.0, 9.0), 300, Paper::Cream, "T", "A", None);
    assert_eq!(cream.spine_width_in, 0.75);
}

#[test]
fn thin_books_get_no_spine_text() {
    let spec = compute(kdp(), (5.0, 8.0), 78, Paper::Cream, "T", "", Some(" "));
    assert!(!spec.spine_text_allowed);
    assert_eq!(spec.isbn, None);
    let md = to_markdown(&spec, 0);
    assert!(md.contains("Leave the spine blank"));
    assert!(md.contains("T, KDP paperback edition"));
}

#[test]
fn hardcovers_add_wrap_and_hinges_and_say_the_spine_is_an_estimate() {
    let hc = platform_for(EditionKind::Hardcover).unwrap();
    let spec = compute(
        hc,
        (6.0, 9.0),
        300,
        Paper::White,
        "T",
        "A",
        Some("978-1-23456-789-7"),
    );
    assert!(spec.case_laminate && !spec.spine_exact);
    assert_eq!(spec.spine_width_in, 0.865);
    // 0.51 + 6 + 0.4 + spine + 0.4 + 6 + 0.51
    assert_eq!(spec.full_width_in, 14.685);
    assert_eq!(spec.full_height_in, 10.02);
    assert_eq!(spec.front.x, 8.175);
    // 0.76in above the foot of the board.
    assert_eq!(spec.barcode.y, r3(0.51 + 9.0 - 0.76 - 1.2));
    let md = to_markdown(&spec, 2);
    assert!(md.contains("**Not final.** The interior still has 2 preflight errors"));
    assert!(md.contains("spine width is an estimate"));
    assert!(md.contains("| Hinge |"));
    assert!(md.contains("| ISBN | 978-1-23456-789-7 |"));
    assert!(md.contains("hardcover (printed case)"));
}

#[test]
fn lulu_casewrap_wraps_without_a_hinge_and_uses_the_spine_table() {
    let lulu = platform_for(EditionKind::LuluHardcover).unwrap();
    let spec = compute(lulu, (6.0, 9.0), 300, Paper::Cream, "T", "A", None);
    assert!(spec.case_laminate && spec.spine_exact);
    assert_eq!(spec.spine_width_in, 0.938);
    // 0.75 + 6 + spine + 6 + 0.75, and 9 + 1.5 tall.
    assert_eq!(spec.full_width_in, 14.438);
    assert_eq!(spec.full_height_in, 10.5);
    let md = to_markdown(&spec, 0);
    assert!(md.contains("| Wrap |") && !md.contains("| Hinge |"), "{md}");
    assert!(!md.contains("estimate"));

    let paperback = platform_for(EditionKind::LuluPaperback).unwrap();
    let spec = compute(paperback, (6.0, 9.0), 80, Paper::White, "T", "A", None);
    assert!(!spec.spine_text_allowed);
    assert_eq!(spec.spine_width_in, r3(80.0 / 444.0 + 0.06));
}

#[test]
fn bn_printed_case_matches_the_formatting_guide() {
    let bn = platform_for(EditionKind::BnHardcover).unwrap();
    let spec = compute(bn, (6.0, 9.0), 200, Paper::White, "T", "A", None);
    // The guide's 6 x 9 printed-case front: 6.943 x 10.5in.
    assert_eq!(r3(spec.full_width_in - spec.front.x + spec.hinge_in), 6.943);
    assert_eq!(spec.full_height_in, 10.5);
    assert!(!spec.spine_exact);
}

#[test]
fn ingram_uses_its_own_barcode_box() {
    let ingram = platform_for(EditionKind::Ingram).unwrap();
    let spec = compute(ingram, (5.5, 8.5), 200, Paper::Cream, "T", "A", None);
    assert_eq!((spec.barcode.width, spec.barcode.height), (1.75, 1.0));
    assert_eq!(spec.safe_in, 0.25);
    let md = to_markdown(&spec, 1);
    assert!(md.contains("1 preflight error to fix"));
    assert!(md.contains("IngramSpark"));
}

#[test]
fn the_markdown_sheet_has_every_number_a_designer_needs() {
    let spec = compute(
        kdp(),
        (6.0, 9.0),
        300,
        Paper::White,
        "The Ledger",
        "Mara Quill",
        None,
    );
    let md = to_markdown(&spec, 0);
    for needle in [
        "# Cover spec: The Ledger",
        "The Ledger by Mara Quill, KDP paperback edition",
        "| Trim | 6 × 9 in |",
        "| Pages | 300 |",
        "12.926 × 9.250 in (3878 × 2775 px at 300 DPI)",
        "| Spine | 0.676 in (17.2 mm) |",
        "| Bleed | 0.125 in (3.2 mm)",
        "| Front cover | 6.801 in | 6.000 in |",
        "Spine text is fine at 300 pages",
        "2 × 1.2 in on the back cover",
        "kdp.amazon.com/cover-calculator",
    ] {
        assert!(md.contains(needle), "missing {needle:?} in\n{md}");
    }
    assert!(!md.contains("Not final"));
    assert!(!md.contains("estimate"));
}

#[test]
fn the_template_pdf_is_the_full_cover_size_and_files_are_written() {
    let spec = compute(
        kdp(),
        (6.0, 9.0),
        120,
        Paper::White,
        "The Ledger",
        "Mara Quill",
        Some("978-1-23456-789-7"),
    );
    let time = Datetime::from_ymd_hms(2026, 1, 2, 3, 4, 5).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let report = write(&spec, 1, dir.path().join("cover").to_str().unwrap(), time).unwrap();
    assert!(report.pdf_path.ends_with("cover.pdf"));
    assert!(report.markdown_path.ends_with("cover.md"));
    let pdf = std::fs::read(&report.pdf_path).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    // MediaBox is the full cover in points.
    let text = String::from_utf8_lossy(&pdf);
    let w = spec.full_width_in * 72.0;
    assert!(
        text.contains(&format!("{w:.0}")) || text.contains(&format!("{:.1}", w)),
        "no {w}pt MediaBox"
    );
    let md = std::fs::read_to_string(&report.markdown_path).unwrap();
    assert!(md.contains("Not final"));
    // A hardcover draws its hinges too.
    let hc = compute(
        platform_for(EditionKind::Hardcover).unwrap(),
        (6.0, 9.0),
        120,
        Paper::Cream,
        "T",
        "",
        None,
    );
    assert!(to_pdf(&hc, 0, time).unwrap().starts_with(b"%PDF"));
    let bad = write(&spec, 0, "/nonexistent-dir/x/cover.pdf", time).unwrap_err();
    assert!(bad.contains("Couldn't write"));
}
