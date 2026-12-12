use super::*;
use crate::commands::publish::cover_spec::compute;
use crate::commands::publish::ir::Book;
use crate::commands::publish::platform::platform_for;
use crate::db::publish::{Edition, EditionKind, Paper, PresetSettings};
use std::path::Path;
use uuid::Uuid;

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut pixmap = tiny_skia::Pixmap::new(w, h).unwrap();
    pixmap.fill(tiny_skia::Color::from_rgba8(40, 90, 140, 255));
    pixmap.encode_png().unwrap()
}

fn spec(kind: EditionKind, pages: usize) -> CoverSpec {
    compute(
        platform_for(kind).unwrap(),
        (6.0, 9.0),
        pages,
        Paper::Cream,
        "The Lantern Ledger",
        "Mara Quill",
        None,
    )
}

fn inputs(cover: CoverSettings) -> PrintInputs {
    let book_id = Uuid::new_v4();
    let mut edition = Edition::new(book_id, "Paperback".into(), EditionKind::Paperback, 0);
    edition.settings.cover = cover;
    PrintInputs {
        book: Book {
            book_id,
            title: "The Lantern Ledger".into(),
            author: Some("Mara Quill".into()),
            sections: Vec::new(),
        },
        edition,
        preset: PresetSettings::default(),
        profile: None,
        matter: Vec::new(),
        trim_in: (6.0, 9.0),
        year: 2026,
        page_source: None,
        images: Default::default(),
        cover: None,
        series: Default::default(),
    }
}

fn write_png(dir: &Path, name: &str, w: u32, h: u32) -> String {
    let path = dir.join(name);
    std::fs::write(&path, png(w, h)).unwrap();
    path.display().to_string()
}

fn codes(issues: &[Issue]) -> Vec<(Severity, String)> {
    issues
        .iter()
        .map(|i| (i.severity, i.message.clone()))
        .collect()
}

#[test]
fn colours_and_paragraphs() {
    assert!(valid_colour("#22262e"));
    assert!(valid_colour(" #FFF "));
    assert!(!valid_colour("22262e"));
    assert!(!valid_colour("#12345g"));
    assert!(!valid_colour("#1234"));
    assert_eq!(
        paragraphs("One line\nwraps here.\r\n\r\n\n\nSecond   para.\n\n  "),
        vec!["One line wraps here.", "Second para."]
    );
    assert!(paragraphs("").is_empty());
}

#[test]
fn the_art_regions_include_bleed_and_hinges() {
    let s = spec(EditionKind::Paperback, 300);
    let (fw, fh) = front_region(&s);
    assert!((fw - (6.0 + 0.125)).abs() < 0.001, "{fw}");
    assert_eq!(fh, s.full_height_in);
    let (bw, _) = back_region(&s);
    assert!((bw - 6.125).abs() < 0.001);
}

#[test]
fn front_art_is_required_and_checked() {
    let s = spec(EditionKind::Paperback, 300);
    let none = CoverSettings::default();
    let issues = check(&s, &none, &read(&none));
    assert_eq!(super::super::preflight::error_count(&issues), 1);
    assert!(issues[0].message.starts_with("Choose the front cover art"));

    let dir = tempfile::tempdir().unwrap();
    // 6.125 x 9.25 in at 300 ppi is 1838 x 2775 px; half that is 150 ppi.
    let small = CoverSettings {
        front_image_path: Some(write_png(dir.path(), "small.png", 919, 1388)),
        ..Default::default()
    };
    let issues = check(&s, &small, &read(&small));
    let found = codes(&issues);
    assert_eq!(super::super::preflight::error_count(&issues), 0);
    assert!(found
        .iter()
        .any(|(_, m)| m.contains("150 ppi") && m.contains("1838 × 2775 px")));

    // Square art on a tall panel loses its sides.
    let square = CoverSettings {
        front_image_path: Some(write_png(dir.path(), "square.png", 2800, 2800)),
        ..Default::default()
    };
    let issues = check(&s, &square, &read(&square));
    assert!(issues
        .iter()
        .any(|i| i.message.contains("left and right edges will be cropped")));
    // Very tall art loses top and bottom.
    let tall = CoverSettings {
        front_image_path: Some(write_png(dir.path(), "tall.png", 1900, 4000)),
        ..Default::default()
    };
    assert!(check(&s, &tall, &read(&tall))
        .iter()
        .any(|i| i.message.contains("top and bottom")));

    // Exactly the right size: nothing to say.
    let exact = CoverSettings {
        front_image_path: Some(write_png(dir.path(), "exact.png", 1838, 2775)),
        ..Default::default()
    };
    assert!(check(&s, &exact, &read(&exact)).is_empty());
}

#[test]
fn unreadable_art_bad_colours_and_a_thin_spine() {
    let dir = tempfile::tempdir().unwrap();
    let text = dir.path().join("notes.txt");
    std::fs::write(&text, "not an image").unwrap();
    let settings = CoverSettings {
        front_image_path: Some(dir.path().join("gone.jpg").display().to_string()),
        back_image_path: Some(text.display().to_string()),
        author_photo_path: Some(write_png(dir.path(), "me.png", 200, 260)),
        background: "navy".into(),
        ..Default::default()
    };
    let thin = spec(EditionKind::Paperback, 60);
    let issues = check(&thin, &settings, &read(&settings));
    let msgs: Vec<&str> = issues.iter().map(|i| i.message.as_str()).collect();
    assert!(msgs
        .iter()
        .any(|m| m.contains("gone.jpg") && m.contains("can't be read")));
    assert!(msgs
        .iter()
        .any(|m| m.contains("notes.txt") && m.contains("isn't a JPEG or PNG")));
    assert!(msgs.iter().any(|m| m.contains("author photo is 200 px")));
    assert!(msgs.iter().any(|m| m.contains("\"navy\" should look like")));
    assert!(msgs
        .iter()
        .any(|m| m.contains("60 pages is too few for spine text")));
    // The missing front file is reported once, as unreadable.
    assert!(!msgs.iter().any(|m| m.starts_with("Choose the front")));
}

#[test]
fn estimated_spines_are_flagged() {
    let hc = spec(EditionKind::Hardcover, 300);
    let settings = CoverSettings {
        spine_text: false,
        ..Default::default()
    };
    assert!(check(&hc, &settings, &CoverArt::default())
        .iter()
        .any(|i| i.message.contains("spine width is an estimate")));
}

#[test]
fn a_full_cover_draws_and_previews() {
    let dir = tempfile::tempdir().unwrap();
    let s = spec(EditionKind::Paperback, 300);
    let settings = CoverSettings {
        front_image_path: Some(write_png(dir.path(), "front.png", 1838, 2775)),
        back_image_path: Some(write_png(dir.path(), "back.png", 1838, 2775)),
        spine_logo_path: Some(write_png(dir.path(), "logo.png", 120, 120)),
        author_photo_path: Some(write_png(dir.path(), "me.png", 330, 420)),
        blurb: "A baker, a river and a debt.\n\nOne winter to pay it back.".into(),
        spine_title: Some(" ".into()),
        ..Default::default()
    };
    let inputs = inputs(settings);
    let p = preview(&s, &inputs, 800).unwrap();
    assert!(p.data_url.starts_with("data:image/png;base64,"));
    assert!((790..=810).contains(&p.width_px), "{}", p.width_px);
    assert!(p.preflight.is_empty(), "{:?}", p.preflight);

    let out = dir.path().join("Ledger - Cover");
    let report = write(
        &s,
        &inputs,
        0,
        &out.display().to_string(),
        Datetime::from_ymd_hms(2026, 12, 11, 12, 0, 0).unwrap(),
    )
    .unwrap();
    assert!(report.path.ends_with("Ledger - Cover.pdf"));
    let pdf = std::fs::read(&report.path).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    // One page at the full cover size: 12.976 x 9.25 in.
    let built = built_for(&s, &inputs);
    let page = &built.compiled.document.pages()[0];
    let size = page.frame.size();
    assert!((size.x.to_inches() - s.full_width_in as f64).abs() < 0.001);
    assert!((size.y.to_inches() - s.full_height_in as f64).abs() < 0.001);
}

fn built_for(s: &CoverSpec, inputs: &PrintInputs) -> Built {
    build(s, inputs, &read(&inputs.edition.settings.cover), false).unwrap()
}

#[test]
fn long_back_text_is_an_error_and_blocks_export() {
    let dir = tempfile::tempdir().unwrap();
    let s = spec(EditionKind::Paperback, 300);
    let blurb = vec!["The river kept its own accounts, and every winter it came to collect."; 60]
        .join("\n\n");
    let inputs = inputs(CoverSettings {
        front_image_path: Some(write_png(dir.path(), "front.png", 1838, 2775)),
        blurb,
        ..Default::default()
    });
    let built = built_for(&s, &inputs);
    assert_eq!(built.issues.len(), 1);
    assert!(built.issues[0]
        .message
        .starts_with("The back cover text doesn't fit above the barcode"));
    let err = write(
        &s,
        &inputs,
        0,
        &dir.path().join("c.pdf").display().to_string(),
        Datetime::from_ymd_hms(2026, 12, 11, 12, 0, 0).unwrap(),
    )
    .unwrap_err();
    assert!(err.contains("doesn't fit"), "{err}");
}

#[test]
fn export_needs_front_art_and_warns_about_open_interior_errors() {
    let dir = tempfile::tempdir().unwrap();
    let s = spec(EditionKind::Paperback, 300);
    let path = dir.path().join("c.pdf").display().to_string();
    let when = Datetime::from_ymd_hms(2026, 12, 11, 12, 0, 0).unwrap();
    let err = write(&s, &inputs(CoverSettings::default()), 0, &path, when).unwrap_err();
    assert!(err.contains("Choose the front cover art"), "{err}");

    let with_art = inputs(CoverSettings {
        front_image_path: Some(write_png(dir.path(), "front.png", 1838, 2775)),
        background: "bad".into(),
        ..Default::default()
    });
    assert!(write(&s, &with_art, 0, &path, when).is_err());

    let ok = inputs(CoverSettings {
        front_image_path: Some(write_png(dir.path(), "front.png", 1838, 2775)),
        ..Default::default()
    });
    let report = write(&s, &ok, 2, &path, when).unwrap();
    assert!(report.preflight[0]
        .message
        .contains("still has 2 preflight errors"));
    assert!(wanted(&ok.edition.settings.cover));
    assert!(!wanted(&CoverSettings::default()));
}

#[test]
fn issues_sort_errors_first() {
    let w = issue(Severity::Warning, "w".into());
    let e = issue(Severity::Error, "e".into());
    let sorted = sort_issues(vec![w.clone(), e.clone(), w]);
    assert_eq!(sorted[0].message, "e");
}

/// Front art for the samples, drawn by Typst at 300 ppi: fictional title,
/// no real artwork.
fn sample_front(width_in: f32, height_in: f32) -> Vec<u8> {
    let source = format!(
        r##"#set page(width: {width_in}in, height: {height_in}in, margin: 0pt, fill: gradient.linear(rgb("#0f2f4a"), rgb("#c9732b"), angle: 90deg))
#set text(font: "Cormorant Garamond", fill: rgb("#fbf4e6"), fallback: false)
#place(center + horizon, dy: -1.2in, circle(radius: 1.1in, fill: rgb("#f6d78b").transparentize(20%)))
#place(center + top, dy: 1.2in, text(size: 40pt, weight: "semibold")[The Lantern Ledger])
#place(center + bottom, dy: -1.1in, text(size: 22pt, tracking: 0.12em)[MARA QUILL])"##
    );
    let compiled = super::super::typst_world::compile_source(&source, b"{}".to_vec()).unwrap();
    let page = &compiled.document.pages()[0];
    let options = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(300.0 / 72.0),
        ..Default::default()
    };
    typst_render::render(page, &options).encode_png().unwrap()
}

/// Writes a cover PDF and a preview PNG for every print platform:
/// `ARNORA_SAMPLE_DIR=dir cargo test --lib write_cover_samples -- --ignored`.
#[test]
#[ignore]
fn write_cover_samples() {
    use base64::Engine;
    let dir = std::path::PathBuf::from(
        std::env::var("ARNORA_SAMPLE_DIR").expect("set ARNORA_SAMPLE_DIR"),
    );
    let when = Datetime::from_ymd_hms(2026, 12, 11, 12, 0, 0).unwrap();
    for kind in EditionKind::ALL.into_iter().filter(|k| k.is_print()) {
        let s = spec(kind, 300);
        let (fw, fh) = front_region(&s);
        let art = dir.join(format!("{}-front.png", kind.as_str()));
        std::fs::write(&art, sample_front(fw, fh)).unwrap();
        let logo = write_png(&dir, "logo.png", 150, 150);
        let inputs = inputs(CoverSettings {
            front_image_path: Some(art.display().to_string()),
            spine_logo_path: Some(logo),
            blurb: "Wren owes the river a debt, and the river always collects.\n\nOne winter, one bakery and one ledger that won't balance: a cozy fantasy about the things we carry and the people who help us set them down.\n\n\u{201C}Warm as bread from the oven.\u{201D} \u{2014} The Northlight Review".into(),
            ..Default::default()
        });
        let stem = format!("cover-{}", kind.as_str());
        write(&s, &inputs, 0, &dir.join(&stem).display().to_string(), when).unwrap();
        let p = preview(&s, &inputs, 1600).unwrap();
        let png = base64::engine::general_purpose::STANDARD
            .decode(p.data_url.trim_start_matches("data:image/png;base64,"))
            .unwrap();
        std::fs::write(dir.join(format!("{stem}-preview.png")), png).unwrap();
        std::fs::remove_file(&art).unwrap();
    }
}
