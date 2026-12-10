//! Platform rules (page limits, minimum margins) loaded from
//! `resources/platforms/*.toml`. They are data so they can be checked against
//! the platforms' help pages and updated without touching layout code.

use crate::db::publish::{EditionKind, MarginsIn, Paper};
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct GutterBand {
    /// Inclusive upper page count for this band.
    pub max_pages: u32,
    pub inside_min_in: f32,
}

/// What a cover designer needs from the platform: how the full wrap is
/// built around the trim, how wide the spine is, and where the barcode goes.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CoverRules {
    /// Where the numbers come from, shown on the cover-spec sheet.
    pub source: String,
    /// Paperback bleed, or a case-laminate hardcover's wrap, on the top,
    /// bottom and outside edges of the full cover.
    pub bleed_in: f32,
    /// Case laminate only: the hinge between the spine and each board.
    #[serde(default)]
    pub hinge_in: f32,
    pub spine_per_page_white_in: f32,
    pub spine_per_page_cream_in: f32,
    /// Added to the per-page spine width (board thickness on a hardcover).
    #[serde(default)]
    pub spine_extra_in: f32,
    /// True when the spine formula is the platform's own; false when it's an
    /// estimate the designer must check against the platform's template.
    pub spine_exact: bool,
    /// Fewest pages for text on the spine.
    pub spine_text_min_pages: u32,
    /// Space to keep on each side of spine text.
    pub spine_text_clearance_in: f32,
    /// Keep text and logos this far inside the trim (and hinge).
    pub safe_in: f32,
    pub barcode_width_in: f32,
    pub barcode_height_in: f32,
    /// The barcode box's distance from the bottom trim edge.
    pub barcode_from_bottom_in: f32,
    /// The barcode box's distance from the spine (or hinge) on the back cover.
    pub barcode_from_spine_in: f32,
    /// Where to get the platform's own template to check against.
    pub template_note: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Platform {
    pub name: String,
    pub min_pages: u32,
    pub max_pages: u32,
    /// A lower maximum for cream paper, when the platform has one.
    #[serde(default)]
    pub max_pages_cream: Option<u32>,
    /// The edition can't be uploaded without its own ISBN.
    #[serde(default)]
    pub isbn_required: bool,
    /// Trim sizes the platform accepts (`6x9` form); empty accepts any.
    #[serde(default)]
    pub trims: Vec<String>,
    pub cover: CoverRules,
    pub top_min_in: f32,
    pub bottom_min_in: f32,
    pub outside_min_in: f32,
    pub outside_min_bleed_in: f32,
    /// The printer wants the last page blank (IngramSpark).
    pub blank_last_page: bool,
    pub gutter: Vec<GutterBand>,
}

/// Room added above each platform minimum for the default margins, so a
/// trimming variance never brings text close to the edge.
const COMFORT_IN: f32 = 0.25;
const DEFAULT_TOP_IN: f32 = 0.75;
const DEFAULT_BOTTOM_IN: f32 = 0.75;
const DEFAULT_OUTSIDE_IN: f32 = 0.625;

impl Platform {
    pub fn parse(toml_text: &str) -> Result<Self, String> {
        let platform: Platform = toml::from_str(toml_text).map_err(|e| e.to_string())?;
        if platform.gutter.is_empty() {
            return Err(format!("{}: no gutter bands", platform.name));
        }
        if platform
            .gutter
            .windows(2)
            .any(|w| w[0].max_pages >= w[1].max_pages)
        {
            return Err(format!(
                "{}: gutter bands must be in page order",
                platform.name
            ));
        }
        Ok(platform)
    }

    /// The band index for a page count. Counts past the last band use it.
    pub fn band(&self, pages: usize) -> usize {
        self.gutter
            .iter()
            .position(|b| pages <= b.max_pages as usize)
            .unwrap_or(self.gutter.len() - 1)
    }

    pub fn min_gutter_in(&self, pages: usize) -> f32 {
        self.gutter[self.band(pages)].inside_min_in
    }

    pub fn min_outside_in(&self, bleed: bool) -> f32 {
        if bleed {
            self.outside_min_bleed_in
        } else {
            self.outside_min_in
        }
    }

    /// Arnora Publish's default margins for a book of `pages` pages: roomy,
    /// and never below the platform minimum.
    pub fn default_margins(&self, pages: usize, bleed: bool) -> MarginsIn {
        MarginsIn {
            top: DEFAULT_TOP_IN.max(self.top_min_in),
            bottom: DEFAULT_BOTTOM_IN.max(self.bottom_min_in),
            inside: self.min_gutter_in(pages) + COMFORT_IN,
            outside: DEFAULT_OUTSIDE_IN.max(self.min_outside_in(bleed)),
        }
    }

    /// Plain-language problems with a set of margins for this page count.
    pub fn margin_warnings(&self, m: &MarginsIn, pages: usize, bleed: bool) -> Vec<String> {
        let mut out = Vec::new();
        let mut check = |what: &str, value: f32, min: f32| {
            if value + 1e-4 < min {
                out.push(format!(
                    "The {what} margin ({value}in) is below {}'s minimum of {min}in.",
                    self.name
                ));
            }
        };
        check("top", m.top, self.top_min_in);
        check("bottom", m.bottom, self.bottom_min_in);
        check("outside", m.outside, self.min_outside_in(bleed));
        check(
            &format!("inside (gutter) for {pages} pages"),
            m.inside,
            self.min_gutter_in(pages),
        );
        out
    }

    /// The most pages this platform prints on `paper`.
    pub fn max_pages_for(&self, paper: Paper) -> u32 {
        match (paper, self.max_pages_cream) {
            (Paper::Cream, Some(cream)) => cream,
            _ => self.max_pages,
        }
    }

    pub fn page_count_warnings(&self, pages: usize, paper: Paper) -> Vec<String> {
        let mut out = Vec::new();
        if pages < self.min_pages as usize {
            out.push(format!(
                "{} needs at least {} pages; this book has {pages}.",
                self.name, self.min_pages
            ));
        }
        let max = self.max_pages_for(paper);
        if pages > max as usize {
            let on = if max == self.max_pages {
                String::new()
            } else {
                format!(" on {} paper", paper_name(paper))
            };
            out.push(format!(
                "{} allows at most {max} pages{on}; this book has {pages}.",
                self.name
            ));
        }
        out
    }

    /// Whether the platform accepts this trim (`6x9` form, as stored).
    pub fn accepts_trim(&self, trim_in: (f32, f32)) -> bool {
        self.trims.is_empty()
            || self.trims.iter().any(|t| {
                super::parse_trim_size(t).is_some_and(|(w, h)| {
                    (w - trim_in.0).abs() < 0.005 && (h - trim_in.1).abs() < 0.005
                })
            })
    }

    pub fn spine_per_page_in(&self, paper: Paper) -> f32 {
        match paper {
            Paper::White => self.cover.spine_per_page_white_in,
            Paper::Cream => self.cover.spine_per_page_cream_in,
        }
    }
}

pub fn paper_name(paper: Paper) -> &'static str {
    match paper {
        Paper::White => "white",
        Paper::Cream => "cream",
    }
}

const KDP_PAPERBACK: &str = include_str!("../../../resources/platforms/kdp-paperback.toml");
const KDP_HARDCOVER: &str = include_str!("../../../resources/platforms/kdp-hardcover.toml");
const INGRAM: &str = include_str!("../../../resources/platforms/ingram.toml");

fn parsed(cell: &'static OnceLock<Platform>, text: &str) -> &'static Platform {
    // The files ship inside the binary and are parsed in tests, so a parse
    // failure here is a build defect, not a user error.
    cell.get_or_init(|| Platform::parse(text).expect("bundled platform file parses"))
}

/// The rules for a print edition kind. `None` for EPUB.
pub fn platform_for(kind: EditionKind) -> Option<&'static Platform> {
    static PAPERBACK: OnceLock<Platform> = OnceLock::new();
    static HARDCOVER: OnceLock<Platform> = OnceLock::new();
    static INGRAM_CELL: OnceLock<Platform> = OnceLock::new();
    match kind {
        EditionKind::Paperback => Some(parsed(&PAPERBACK, KDP_PAPERBACK)),
        EditionKind::Hardcover => Some(parsed(&HARDCOVER, KDP_HARDCOVER)),
        EditionKind::Ingram => Some(parsed(&INGRAM_CELL, INGRAM)),
        EditionKind::Epub => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_platform_files_parse() {
        for kind in [
            EditionKind::Paperback,
            EditionKind::Hardcover,
            EditionKind::Ingram,
        ] {
            let p = platform_for(kind).unwrap();
            assert!(!p.gutter.is_empty());
            assert!(p.min_pages < p.max_pages);
        }
        assert!(platform_for(EditionKind::Epub).is_none());
        let ingram = platform_for(EditionKind::Ingram).unwrap();
        assert!(ingram.blank_last_page && ingram.isbn_required);
        assert!(!ingram.cover.spine_exact);
        let kdp = platform_for(EditionKind::Paperback).unwrap();
        assert!(kdp.cover.spine_exact && !kdp.isbn_required);
        assert_eq!(kdp.max_pages_for(Paper::Cream), 776);
        assert_eq!(kdp.max_pages_for(Paper::White), 828);
        assert!(kdp.accepts_trim((5.06, 7.81)));
        let hardcover = platform_for(EditionKind::Hardcover).unwrap();
        assert!(hardcover.accepts_trim((6.14, 9.21)));
        assert!(!hardcover.accepts_trim((5.0, 8.0)));
        assert_eq!(hardcover.cover.hinge_in, 0.4);
        assert_eq!(hardcover.max_pages_for(Paper::Cream), 550);
    }

    #[test]
    fn kdp_gutter_follows_the_page_count_table() {
        let p = platform_for(EditionKind::Paperback).unwrap();
        for (pages, gutter) in [
            (24, 0.375),
            (150, 0.375),
            (151, 0.5),
            (300, 0.5),
            (301, 0.625),
            (501, 0.75),
            (828, 0.875),
            (2000, 0.875),
        ] {
            assert_eq!(p.min_gutter_in(pages), gutter, "{pages} pages");
        }
        assert_eq!(p.min_outside_in(false), 0.25);
        assert_eq!(p.min_outside_in(true), 0.375);
    }

    #[test]
    fn default_margins_sit_above_the_minimums() {
        let p = platform_for(EditionKind::Paperback).unwrap();
        let m = p.default_margins(320, false);
        assert_eq!(m.inside, 0.875);
        assert_eq!((m.top, m.bottom, m.outside), (0.75, 0.75, 0.625));
        assert!(p.margin_warnings(&m, 320, false).is_empty());
        let ingram = platform_for(EditionKind::Ingram).unwrap();
        let m = ingram.default_margins(100, true);
        assert!(m.outside >= 0.5 && m.inside >= 0.75);
    }

    #[test]
    fn warnings_name_the_margin_and_page_limits() {
        let p = platform_for(EditionKind::Hardcover).unwrap();
        let tight = MarginsIn {
            top: 0.1,
            bottom: 0.1,
            inside: 0.3,
            outside: 0.3,
        };
        let w = p.margin_warnings(&tight, 200, true);
        assert_eq!(w.len(), 4, "{w:?}");
        assert!(w[0].contains("top margin (0.1in)") && w[0].contains("KDP hardcover"));
        assert!(w[2].contains("outside") && w[2].contains("0.375in"));
        assert!(w[3].contains("for 200 pages"));
        assert!(p.page_count_warnings(74, Paper::White)[0].contains("at least 75"));
        assert!(p.page_count_warnings(551, Paper::Cream)[0].contains("at most 550"));
        assert!(p.page_count_warnings(200, Paper::White).is_empty());
    }

    #[test]
    fn bad_platform_files_are_rejected() {
        let head = "name = \"X\"\nmin_pages = 1\nmax_pages = 9\ntop_min_in = 0.1\nbottom_min_in = 0.1\noutside_min_in = 0.1\noutside_min_bleed_in = 0.1\nblank_last_page = false\n";
        let cover = "[cover]\nsource = \"s\"\nbleed_in = 0.125\nspine_per_page_white_in = 0.002\nspine_per_page_cream_in = 0.0025\nspine_exact = true\nspine_text_min_pages = 80\nspine_text_clearance_in = 0.0625\nsafe_in = 0.125\nbarcode_width_in = 2.0\nbarcode_height_in = 1.2\nbarcode_from_bottom_in = 0.25\nbarcode_from_spine_in = 0.25\ntemplate_note = \"t\"\n";
        assert!(Platform::parse("name = 3").is_err());
        assert!(Platform::parse(&format!("{head}gutter = []\n{cover}"))
            .unwrap_err()
            .contains("no gutter bands"));
        let unordered = format!(
            "{head}[[gutter]]\nmax_pages = 9\ninside_min_in = 0.5\n[[gutter]]\nmax_pages = 5\ninside_min_in = 0.6\n{cover}"
        );
        assert!(Platform::parse(&unordered)
            .unwrap_err()
            .contains("page order"));
    }
}
