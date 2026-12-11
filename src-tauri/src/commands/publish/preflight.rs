//! Preflight: the layout checks run before a print PDF goes out (PLAN.md
//! section 4.5). Layout only, never prose. Errors block export; warnings
//! don't.
//!
//! Platform limits come from `resources/platforms/*.toml`. The page checks
//! read the laid-out document: every glyph's font, each page's size and
//! bleed, and the invisible `<pf>` markers the print template drops next to
//! headings, scene breaks and chapter ends.

use super::platform::Platform;
use super::print_pdf::Layout;
use super::typst_world::has_family;
use crate::db::publish::{Edition, Paper, LARGE_PRINT_MIN_PT};
use serde::Serialize;
use std::collections::BTreeSet;
use typst::foundations::{Dict, Label, Selector, Value};
use typst::introspection::{Introspector, MetadataElem};
use typst::layout::{Abs, Frame, FrameItem, Point};
use typst::utils::PicoStr;
use typst::visualize::{ImageKind, Paint};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

/// One preflight finding, in plain language.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub severity: Severity,
    /// A stable id for the rule, for tests and the UI.
    pub code: &'static str,
    pub message: String,
    /// The 1-based page it's on, when it's about one page.
    pub page: Option<usize>,
    /// How far down that page, from 0 (top of the trim) to 1 (bottom), when
    /// the issue is about one spot on it.
    pub at: Option<f32>,
    /// A print flag that fixes it, when there is one.
    pub fix: Option<Fix>,
}

/// A one-click fix the page review can offer for an issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Fix {
    /// Turn on the ornament for the scene break before this scene.
    Ornament {
        #[serde(rename = "sceneId")]
        scene_id: Uuid,
    },
}

impl Issue {
    pub fn new(severity: Severity, code: &'static str, message: String) -> Self {
        Issue {
            severity,
            code,
            message,
            page: None,
            at: None,
            fix: None,
        }
    }

    fn error(code: &'static str, message: String) -> Self {
        Issue::new(Severity::Error, code, message)
    }

    fn warning(code: &'static str, message: String) -> Self {
        Issue::new(Severity::Warning, code, message)
    }

    fn on(mut self, page: usize) -> Self {
        self.page = Some(page);
        self
    }

    fn at(mut self, fraction: f64) -> Self {
        self.at = Some(fraction.clamp(0.0, 1.0) as f32);
        self
    }

    fn with_fix(mut self, fix: Option<Fix>) -> Self {
        self.fix = fix;
        self
    }
}

/// Body text smaller than this reads as small print.
const MIN_BODY_PT: f32 = 10.0;
/// A chapter whose last page holds this many lines or fewer gets a warning.
const SHORT_LAST_PAGE_LINES: f32 = 2.0;
/// Page-size tolerance: well under a printer's trim variance.
const SIZE_TOLERANCE_PT: f64 = 0.5;

/// Errors first, then warnings, each in page order.
pub fn sorted(mut issues: Vec<Issue>) -> Vec<Issue> {
    issues.sort_by_key(|i| (i.severity, i.page.unwrap_or(0)));
    issues
}

pub fn error_count(issues: &[Issue]) -> usize {
    issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .count()
}

/// The message an export fails with when preflight found errors.
pub fn blocking_message(issues: &[Issue]) -> Option<String> {
    let errors: Vec<&str> = issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| i.message.as_str())
        .collect();
    match errors.len() {
        0 => None,
        1 => Some(format!(
            "Preflight found a problem to fix first. {}",
            errors[0]
        )),
        n => Some(format!(
            "Preflight found {n} problems to fix first. {}",
            errors.join(" ")
        )),
    }
}

// ============================================================================
// ISBN
// ============================================================================

/// Why an ISBN won't be accepted, or `None` when it's a valid ISBN-10 or
/// ISBN-13. Spaces and hyphens are ignored.
pub fn isbn_problem(raw: &str) -> Option<String> {
    let digits: Vec<char> = raw.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
    let valid = match digits.len() {
        13 if digits.iter().all(char::is_ascii_digit) => {
            let sum: u32 = digits
                .iter()
                .enumerate()
                .map(|(i, c)| c.to_digit(10).unwrap() * if i % 2 == 0 { 1 } else { 3 })
                .sum();
            sum.is_multiple_of(10)
        }
        10 if digits[..9].iter().all(char::is_ascii_digit)
            && (digits[9].is_ascii_digit() || digits[9] == 'X' || digits[9] == 'x') =>
        {
            let sum: u32 = digits
                .iter()
                .enumerate()
                .map(|(i, c)| c.to_digit(10).unwrap_or(10) * (10 - i as u32))
                .sum();
            sum.is_multiple_of(11)
        }
        _ => {
            return Some(format!(
                "The ISBN \u{201C}{}\u{201D} should have 13 digits (or 10 for an older ISBN).",
                raw.trim()
            ))
        }
    };
    (!valid).then(|| {
        format!(
            "The ISBN \u{201C}{}\u{201D} has a wrong check digit. Copy it again from your ISBN agency.",
            raw.trim()
        )
    })
}

/// ISBN rules for any edition: required where the platform says so, and
/// well-formed wherever one is given.
pub fn check_isbn(edition: &Edition, required_by: Option<&str>) -> Vec<Issue> {
    match edition.isbn.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(isbn) => isbn_problem(isbn)
            .map(|m| vec![Issue::error("isbn-invalid", m)])
            .unwrap_or_default(),
        None => required_by
            .map(|platform| {
                vec![Issue::error(
                    "isbn-missing",
                    format!(
                        "{platform} needs your own ISBN for \u{201C}{}\u{201D}. Add it in Book setup.",
                        edition.name
                    ),
                )]
            })
            .unwrap_or_default(),
    }
}

// ============================================================================
// Print
// ============================================================================

/// Every preflight check for a laid-out print edition, sorted.
pub fn check_print(layout: &Layout, edition: &Edition, platform: &Platform) -> Vec<Issue> {
    let s = &layout.doc.settings;
    let paper = edition.paper.unwrap_or(Paper::White);
    let mut issues = Vec::new();

    // Platform limits.
    if !platform.accepts_trim((s.trim_width_in, s.trim_height_in)) {
        issues.push(Issue::error(
            "trim",
            format!(
                "{} doesn't print {} \u{00D7} {} in. Choose one of: {}.",
                platform.name,
                s.trim_width_in,
                s.trim_height_in,
                platform.trims.join(", ").replace('x', " \u{00D7} ")
            ),
        ));
    }
    for m in platform.margin_warnings(&s.margins_in, layout.page_count, s.bleed) {
        issues.push(Issue::error("margin", m));
    }
    for m in platform.page_count_warnings(layout.page_count, paper) {
        issues.push(Issue::error("page-count", m));
    }
    issues.extend(check_isbn(
        edition,
        platform.isbn_required.then_some(platform.name.as_str()),
    ));

    // The pages themselves.
    if platform.bw_only {
        issues.extend(check_colour(layout, &platform.name));
    }
    issues.extend(check_images(
        layout,
        platform.bw_only.then_some(platform.name.as_str()),
    ));
    issues.extend(check_page_sizes(layout));
    issues.extend(check_fonts(layout));
    issues.extend(check_markers(
        &markers(layout),
        Metrics {
            top_pt: s.margins_in.top as f64 * 72.0,
            height_pt: s.trim_height_in as f64 * 72.0,
            pitch_pt: s.leading_pt as f64,
            body_pt: s.body_size_pt as f64,
        },
    ));
    if let Some(issue) = padding_note(layout) {
        issues.push(issue);
    }

    // Settings.
    if s.large_print && s.body_size_pt + 1e-3 < LARGE_PRINT_MIN_PT {
        issues.push(Issue::warning(
            "large-print-size",
            format!(
                "This is a large print design, but the body text is {}pt. Readers and libraries expect large print to be at least {LARGE_PRINT_MIN_PT}pt.",
                s.body_size_pt
            ),
        ));
    } else if s.body_size_pt + 1e-3 < MIN_BODY_PT {
        issues.push(Issue::warning(
            "small-body",
            format!(
                "Body text is {}pt. Below {MIN_BODY_PT}pt reads as small print in most trims.",
                s.body_size_pt
            ),
        ));
    }

    // Anything else the compiler said.
    for w in &layout.warnings {
        issues.push(Issue::warning("typst", w.clone()));
    }

    // Interior images aren't in the print IR yet, so the bleed and 300 DPI
    // image rules have nothing to check. They belong here once they are.
    sorted(issues)
}

/// Each page is exactly the trim, with bleed on the top, bottom and outside
/// edges when bleed is on and none otherwise.
fn check_page_sizes(layout: &Layout) -> Vec<Issue> {
    let s = &layout.doc.settings;
    let want_w = Abs::inches(s.trim_width_in as f64);
    let want_h = Abs::inches(s.trim_height_in as f64);
    let want_bleed = if s.bleed {
        Abs::inches(0.125)
    } else {
        Abs::zero()
    };
    let close = |a: Abs, b: Abs| (a - b).abs().to_pt() <= SIZE_TOLERANCE_PT;
    let mut issues = Vec::new();
    for (i, page) in layout.document.pages().iter().enumerate() {
        let size = page.frame.size();
        let b = page.bleed;
        let bleed_ok = close(b.top, want_bleed)
            && close(b.bottom, want_bleed)
            && close(b.left.max(b.right), want_bleed)
            && close(b.left.min(b.right), Abs::zero());
        if !close(size.x, want_w) || !close(size.y, want_h) || !bleed_ok {
            issues.push(
                Issue::error(
                    "page-size",
                    format!(
                        "Page {} is {:.3} \u{00D7} {:.3} in, not the {} \u{00D7} {} in trim{}.",
                        i + 1,
                        size.x.to_inches(),
                        size.y.to_inches(),
                        s.trim_width_in,
                        s.trim_height_in,
                        if s.bleed { " plus bleed" } else { "" }
                    ),
                )
                .on(i + 1),
            );
            // One page is enough to point at the problem.
            break;
        }
    }
    issues
}

/// Every glyph comes from a bundled font (so it's embedded) and exists in
/// that font. A missing glyph would print as an empty box.
fn check_fonts(layout: &Layout) -> Vec<Issue> {
    let mut families = BTreeSet::new();
    let mut missing: Vec<(String, String, usize)> = Vec::new();
    for (i, page) in layout.document.pages().iter().enumerate() {
        walk_text(&page.frame, &mut |item| {
            let family = item.font.font().info().family.clone();
            for glyph in item.glyphs.iter().filter(|g| g.id == 0) {
                let text = item.text[glyph.range()].to_string();
                if !text.trim().is_empty()
                    && !missing.iter().any(|(t, f, _)| *t == text && *f == family)
                {
                    missing.push((text, family.clone(), i + 1));
                }
            }
            families.insert(family);
        });
    }
    let mut issues: Vec<Issue> = families
        .into_iter()
        .filter(|f| !has_family(f))
        .map(|f| {
            Issue::error(
                "font-not-embedded",
                format!("The font \u{201C}{f}\u{201D} isn't bundled, so it can't be embedded."),
            )
        })
        .collect();
    for (text, family, page) in missing {
        issues.push(
            Issue::error(
                "missing-glyph",
                format!(
                    "\u{201C}{text}\u{201D} isn't in {family}, so it would print as an empty box. Pick another ornament or font in Design."
                ),
            )
            .on(page),
        );
    }
    issues
}

/// Black-and-white printers turn colour into grey, so say where colour is
/// used (a coloured ornament, heading or rule from the design settings).
fn check_colour(layout: &Layout, platform: &str) -> Vec<Issue> {
    first_coloured(layout.document.pages().iter().map(|p| &p.frame))
        .map(|page| {
            Issue::warning(
                "colour",
                format!(
                    "{platform} prints black and white only, so colour on this page (and any others) will print as grey."
                ),
            )
            .on(page)
        })
        .into_iter()
        .collect()
}

/// Images printed below this resolution look soft or jagged.
pub const MIN_IMAGE_PPI: f64 = 300.0;

/// An image placed on a page: its page (from 1), how far down the trim it
/// starts (0 to 1), its resolution there and whether it has colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlacedImage {
    pub page: usize,
    pub at: f64,
    pub ppi: f64,
    pub colour: bool,
}

/// Whether a raster image has visible colour: any sampled pixel whose
/// channels differ by more than a few levels. Grey and black-and-white
/// images saved as RGB pass.
fn raster_has_colour(kind: &ImageKind) -> bool {
    let ImageKind::Raster(raster) = kind else {
        // Vector images can hold anything; the importers never make them.
        return true;
    };
    let image = raster.dynamic();
    if !image.color().has_color() {
        return false;
    }
    let rgb = image.to_rgb8();
    let (pixels, _) = rgb.as_raw().as_chunks::<3>();
    // Look at up to about 250,000 pixels, evenly spread.
    let step = (pixels.len() / 250_000).max(1);
    pixels.iter().step_by(step).any(|p| {
        let (r, g, b) = (p[0] as i16, p[1] as i16, p[2] as i16);
        (r - g).abs() > 8 || (g - b).abs() > 8 || (r - b).abs() > 8
    })
}

/// Every image on the pages, in page order.
pub(crate) fn placed_images(layout: &Layout) -> Vec<PlacedImage> {
    fn walk(frame: &Frame, origin: Point, page: usize, height: f64, out: &mut Vec<PlacedImage>) {
        for (pos, item) in frame.items() {
            let at = origin + *pos;
            match item {
                FrameItem::Group(group) => walk(&group.frame, at, page, height, out),
                FrameItem::Image(image, size, _) => {
                    let width_in = size.x.to_pt() / 72.0;
                    if width_in <= 0.0 {
                        continue;
                    }
                    out.push(PlacedImage {
                        page,
                        at: (at.y.to_pt() / height).clamp(0.0, 1.0),
                        ppi: image.width() / width_in,
                        colour: raster_has_colour(image.kind()),
                    });
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for (i, page) in layout.document.pages().iter().enumerate() {
        let height = page.frame.height().to_pt().max(1.0);
        walk(&page.frame, Point::zero(), i + 1, height, &mut out);
    }
    out
}

/// Images too low in resolution for print, and colour images in a black and
/// white edition (`bw` names its platform).
pub(crate) fn image_issues(images: &[PlacedImage], bw: Option<&str>) -> Vec<Issue> {
    let mut issues = Vec::new();
    for image in images {
        if image.ppi + 0.5 < MIN_IMAGE_PPI {
            issues.push(
                Issue::warning(
                    "image-resolution",
                    format!(
                        "The image on page {} prints at about {:.0} ppi. Print needs {MIN_IMAGE_PPI:.0} ppi to look sharp, so use a larger image in the manuscript or set it smaller.",
                        image.page, image.ppi
                    ),
                )
                .on(image.page)
                .at(image.at),
            );
        }
        if let (Some(platform), true) = (bw, image.colour) {
            issues.push(
                Issue::warning(
                    "colour-image",
                    format!(
                        "{platform} prints black and white only, so the colour image on page {} will print in grey. Check it still reads well, or use a greyscale version.",
                        image.page
                    ),
                )
                .on(image.page)
                .at(image.at),
            );
        }
    }
    issues
}

fn check_images(layout: &Layout, bw: Option<&str>) -> Vec<Issue> {
    image_issues(&placed_images(layout), bw)
}

/// Whether a paint would print differently in black and white.
pub(crate) fn coloured(paint: &Paint) -> bool {
    match paint {
        Paint::Solid(color) => {
            let rgb = color.to_rgb();
            let (r, g, b) = (rgb.red, rgb.green, rgb.blue);
            (r - g).abs() > 0.02 || (g - b).abs() > 0.02 || (r - b).abs() > 0.02
        }
        // Gradients and tilings aren't greyscale-safe either.
        _ => true,
    }
}

/// The first page (from 1) with coloured text or shapes on it.
pub(crate) fn first_coloured<'a>(pages: impl Iterator<Item = &'a Frame>) -> Option<usize> {
    fn has_colour(frame: &Frame) -> bool {
        frame.items().any(|(_, item)| match item {
            FrameItem::Group(group) => has_colour(&group.frame),
            FrameItem::Text(text) => {
                coloured(&text.fill) || text.stroke.as_ref().is_some_and(|s| coloured(&s.paint))
            }
            FrameItem::Shape(shape, _) => {
                shape.fill.as_ref().is_some_and(coloured)
                    || shape.stroke.as_ref().is_some_and(|s| coloured(&s.paint))
            }
            _ => false,
        })
    }
    pages
        .enumerate()
        .find(|(_, f)| has_colour(f))
        .map(|(i, _)| i + 1)
}

fn walk_text(frame: &Frame, f: &mut impl FnMut(&typst::text::TextItem)) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => walk_text(&group.frame, f),
            FrameItem::Text(text) => f(text),
            _ => {}
        }
    }
}

/// A preflight marker from the template: its info and where it landed.
#[derive(Debug, Clone)]
pub(crate) struct Marker {
    info: Dict,
    page: usize,
    /// Distance from the top of the trim, in points.
    y: f64,
}

impl Marker {
    pub(crate) fn kind(&self) -> &str {
        match self.info.get("k") {
            Ok(Value::Str(s)) => s.as_str(),
            _ => "",
        }
    }

    fn text(&self, key: &str) -> String {
        match self.info.get(key) {
            Ok(Value::Str(s)) => s.to_string(),
            _ => String::new(),
        }
    }

    pub(crate) fn uuid(&self, key: &str) -> Option<Uuid> {
        match self.info.get(key) {
            Ok(Value::Str(s)) => Uuid::parse_str(s.as_str()).ok(),
            _ => None,
        }
    }

    fn flag(&self, key: &str) -> bool {
        matches!(self.info.get(key), Ok(Value::Bool(true)))
    }
}

pub(crate) fn markers(layout: &Layout) -> Vec<Marker> {
    let introspector = layout.document.introspector();
    let Some(label) = Label::new(PicoStr::intern("pf")) else {
        return Vec::new();
    };
    introspector
        .query(&Selector::Label(label))
        .iter()
        .filter_map(|content| {
            let value = &content.to_packed::<MetadataElem>()?.value;
            let Value::Dict(info) = value else {
                return None;
            };
            let pos = introspector.position(content.location()?)?;
            Some(Marker {
                info: info.clone(),
                page: pos.page.get(),
                y: pos.point.y.to_pt(),
            })
        })
        .collect()
}

/// Where text starts on a page and how far apart its lines are, in points.
#[derive(Debug, Clone, Copy)]
struct Metrics {
    top_pt: f64,
    /// The trim height, for where on the page an issue sits.
    height_pt: f64,
    pitch_pt: f64,
    body_pt: f64,
}

/// Headings cut off from their text, blank scene breaks at a page break,
/// and chapters ending with a line or two alone on a page.
fn check_markers(marks: &[Marker], metrics: Metrics) -> Vec<Issue> {
    let Metrics {
        top_pt: top,
        height_pt: height,
        pitch_pt: pitch,
        body_pt,
    } = metrics;
    // Line boxes are 1em tall, so n lines end n pitches minus one gap down.
    let gap = pitch - body_pt;
    let mut issues = Vec::new();
    let mut chapter_start = 0;
    for (i, m) in marks.iter().enumerate() {
        match m.kind() {
            "head" => {
                if m.info.contains("chapter") {
                    chapter_start = m.page;
                }
                if let Some(next) = marks.get(i + 1).filter(|n| n.kind() == "text") {
                    if next.page != m.page {
                        issues.push(
                            Issue::warning(
                                "heading-split",
                                format!(
                                    "A heading on page {} is separated from its first line, which starts page {}.",
                                    m.page, next.page
                                ),
                            )
                            .on(m.page)
                            .at(m.y / height),
                        );
                    }
                }
            }
            "break" if !m.flag("ornament") => {
                // A blank-line break that starts a page reads as no break.
                if m.y - top < pitch * 0.75 {
                    issues.push(
                        Issue::warning(
                            "break-at-page-edge",
                            format!(
                                "A scene break falls between pages {} and {}, where a blank line can't be seen. Turn on the ornament for that break, or for all breaks in Design.",
                                m.page.saturating_sub(1),
                                m.page
                            ),
                        )
                        .on(m.page)
                        .at(m.y / height)
                        .with_fix(m.uuid("scene").map(|scene_id| Fix::Ornament { scene_id })),
                    );
                }
            }
            // An end marker at the very top of a page holds no text of its
            // own: the chapter filled the page before and the marker spilled.
            "end" if m.page > chapter_start && chapter_start > 0 && m.y - top >= pitch * 0.5 => {
                let lines = ((m.y - top + gap) / pitch).round().max(1.0);
                if lines <= SHORT_LAST_PAGE_LINES as f64 {
                    let title = m.text("chapter");
                    let named = if title.is_empty() {
                        "A chapter".to_string()
                    } else {
                        format!("\u{201C}{title}\u{201D}")
                    };
                    issues.push(
                        Issue::warning(
                            "short-last-page",
                            format!(
                                "{named} ends with {} alone on page {}. Tightening or loosening a paragraph earlier in the chapter pulls it back.",
                                if lines <= 1.0 { "one line" } else { "two lines" },
                                m.page
                            ),
                        )
                        .on(m.page)
                        .at(m.y / height),
                    );
                }
            }
            _ => {}
        }
    }
    issues
}

/// Blank pages added at the end so the count is even, or for IngramSpark's
/// blank last page. Fine, but worth knowing when comparing page counts.
fn padding_note(layout: &Layout) -> Option<Issue> {
    let introspector = layout.document.introspector();
    let label = Label::new(PicoStr::intern("book-end"))?;
    let end = introspector.query_label(label).ok()?;
    let last_text = introspector.position(end.location()?)?.page.get();
    let added = layout.page_count.saturating_sub(last_text);
    (added > 0).then(|| {
        Issue::warning(
            "padded",
            format!(
                "The text ends on page {last_text}, so {added} blank {} added at the end ({} pages in all).",
                if added == 1 { "page was" } else { "pages were" },
                layout.page_count
            ),
        )
    })
}

#[cfg(test)]
#[path = "preflight_tests.rs"]
mod tests;
