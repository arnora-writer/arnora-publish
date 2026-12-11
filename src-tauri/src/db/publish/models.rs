//! Domain types for the Publish tables.
//!
//! Enums are stored as lowercase text; JSON columns (`settings`, `also_by`)
//! hold typed structs with `#[serde(default)]` so older rows keep loading when
//! fields are added.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// Generates `as_str` / `parse` for a text-backed enum. `parse` returns `None`
/// for unknown text so callers can reject bad IPC input instead of guessing.
macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $name {
            pub fn as_str(&self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            pub fn parse(raw: &str) -> Option<Self> {
                match raw {
                    $($text => Some($name::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

// ============================================================================
// Editions
// ============================================================================

/// One output of a book. Each kind maps to a platform profile.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EditionKind {
    /// KDP paperback PDF
    Paperback,
    /// KDP hardcover PDF
    Hardcover,
    /// IngramSpark PDF
    Ingram,
    /// Retail EPUB 3
    Epub,
    /// Lulu perfect-bound paperback PDF
    #[serde(rename = "lulu_paperback")]
    LuluPaperback,
    /// Lulu casewrap hardcover PDF
    #[serde(rename = "lulu_hardcover")]
    LuluHardcover,
    /// Barnes & Noble Press paperback PDF
    #[serde(rename = "bn_paperback")]
    BnPaperback,
    /// Barnes & Noble Press printed-case hardcover PDF
    #[serde(rename = "bn_hardcover")]
    BnHardcover,
    /// Draft2Digital Print paperback PDF
    #[serde(rename = "d2d_paperback")]
    D2dPaperback,
}

text_enum!(EditionKind {
    Paperback => "paperback",
    Hardcover => "hardcover",
    Ingram => "ingram",
    Epub => "epub",
    LuluPaperback => "lulu_paperback",
    LuluHardcover => "lulu_hardcover",
    BnPaperback => "bn_paperback",
    BnHardcover => "bn_hardcover",
    D2dPaperback => "d2d_paperback",
});

impl EditionKind {
    /// Every kind, in the order the app offers them.
    pub const ALL: [EditionKind; 9] = [
        EditionKind::Paperback,
        EditionKind::Hardcover,
        EditionKind::Ingram,
        EditionKind::LuluPaperback,
        EditionKind::LuluHardcover,
        EditionKind::BnPaperback,
        EditionKind::BnHardcover,
        EditionKind::D2dPaperback,
        EditionKind::Epub,
    ];
}

impl EditionKind {
    pub fn is_print(&self) -> bool {
        !matches!(self, EditionKind::Epub)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Paper {
    White,
    Cream,
}

text_enum!(Paper {
    White => "white",
    Cream => "cream",
});

/// Folio (page number) style for front matter.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum FrontMatterFolios {
    #[default]
    Roman,
    Unnumbered,
}

/// Page margins in inches. Used only when an edition opts out of the
/// platform's automatic margins.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct MarginsIn {
    pub top: f32,
    pub bottom: f32,
    pub inside: f32,
    pub outside: f32,
}

/// Per-edition settings stored as JSON in `editions.settings`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct EditionSettings {
    /// `None` means margins come from the platform profile and page count.
    pub custom_margins_in: Option<MarginsIn>,
    /// Print editions only: add 0.125in bleed to every page.
    pub bleed: bool,
    pub front_matter_folios: FrontMatterFolios,
    /// Stricter widow/orphan control (may loosen spacing more often).
    pub strict_widows: bool,
    /// `None` inherits the preset.
    pub hyphenation: Option<bool>,
    /// Keys from [`PresetSettings`] that override the edition's preset, e.g.
    /// `{"body_size_pt": 11.5}`. Applied by [`PresetSettings::with_overrides`].
    pub preset_overrides: serde_json::Map<String, serde_json::Value>,
    /// BCP 47 language tag, e.g. `"en"` or `"en-GB"`. `None` is English.
    /// Sets hyphenation in print and `dc:language` in the EPUB.
    pub language: Option<String>,
    /// Ebook-only settings. Ignored by print editions.
    pub ebook: EbookSettings,
    /// Print-only: the wraparound cover the cover builder makes.
    pub cover: CoverSettings,
}

/// The wraparound print cover (`commands/publish/cover_build.rs`). Art comes
/// from image files the author supplies; the app sets the back text and the
/// spine, and never designs the front.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CoverSettings {
    /// Front cover art (JPEG or PNG), placed over the front panel and its
    /// bleed. Usually the ebook cover at print resolution.
    pub front_image_path: Option<String>,
    /// Optional back cover art, under the back text. `None` uses `background`.
    pub back_image_path: Option<String>,
    /// Back and spine colour, `#rrggbb`.
    pub background: String,
    /// Back and spine text colour, `#rrggbb`.
    pub text_colour: String,
    /// Back cover copy, plain text; a blank line starts a new paragraph.
    pub blurb: String,
    /// Put the title and author on the spine (when the page count allows).
    pub spine_text: bool,
    /// Spine title; `None` uses the edition's title.
    pub spine_title: Option<String>,
    /// Spine author; `None` uses the pen name.
    pub spine_author: Option<String>,
    /// A small imprint logo at the foot of the spine.
    pub spine_logo_path: Option<String>,
    /// An author photo at the foot of the back cover, beside the barcode.
    pub author_photo_path: Option<String>,
}

impl Default for CoverSettings {
    fn default() -> Self {
        CoverSettings {
            front_image_path: None,
            back_image_path: None,
            background: "#22262e".into(),
            text_colour: "#f5f1ea".into(),
            blurb: String::new(),
            spine_text: true,
            spine_title: None,
            spine_author: None,
            spine_logo_path: None,
            author_photo_path: None,
        }
    }
}

/// Retail EPUB metadata and options, stored inside an edition's settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct EbookSettings {
    /// Store description (`dc:description`), plain text.
    pub description: Option<String>,
    /// Subjects or BISAC headings (`dc:subject`), one per entry.
    pub subjects: Vec<String>,
    /// Rights statement (`dc:rights`). `None` writes "All rights reserved."
    pub rights: Option<String>,
    /// Cover image (JPEG or PNG) on disk. Embedded in the EPUB as its cover.
    pub cover_image_path: Option<String>,
    /// Embed the preset's bundled OFL fonts. Off by default, so readers keep
    /// their own font choice.
    pub embed_fonts: bool,
    /// Replaces the generated `schema:accessibilitySummary`.
    pub accessibility_summary: Option<String>,
    /// The store this EPUB is tuned for: its checks and small package tweaks.
    pub store: Store,
    /// A print edition of the same book whose page numbers go into the
    /// EPUB's page list (Apple Books shows them). `None` leaves them out.
    pub page_numbers_from: Option<Uuid>,
    /// Also write a Kobo sideload copy (`.kepub.epub`) beside the EPUB.
    pub kobo_copy: bool,
}

/// Ebook stores with their own profile in `resources/stores/`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Store {
    /// One file for every store (Draft2Digital and the rest).
    #[default]
    Generic,
    Kindle,
    Apple,
    Kobo,
    Google,
}

impl Store {
    pub const ALL: [Store; 5] = [
        Store::Generic,
        Store::Kindle,
        Store::Apple,
        Store::Kobo,
        Store::Google,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Edition {
    pub id: Uuid,
    pub book_id: Uuid,
    pub name: String,
    pub kind: EditionKind,
    /// Trim as `WIDTHxHEIGHT` in inches, e.g. `"6x9"` or `"5.5x8.5"`. `None` for EPUB.
    pub trim_size: Option<String>,
    /// `None` for EPUB.
    pub paper: Option<Paper>,
    pub preset_id: Option<Uuid>,
    pub pen_name_profile_id: Option<Uuid>,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub series_name: Option<String>,
    pub series_number: Option<String>,
    pub isbn: Option<String>,
    pub settings: EditionSettings,
    pub position: i32,
    pub created_at: String,
    pub modified_at: String,
}

impl Edition {
    /// A new edition with sensible defaults for its kind: 6x9 cream for print,
    /// no trim or paper for EPUB.
    pub fn new(book_id: Uuid, name: String, kind: EditionKind, position: i32) -> Self {
        let created = now();
        let (trim_size, paper) = if kind.is_print() {
            (Some("6x9".to_string()), Some(Paper::Cream))
        } else {
            (None, None)
        };
        Self {
            id: Uuid::new_v4(),
            book_id,
            name,
            kind,
            trim_size,
            paper,
            preset_id: None,
            pen_name_profile_id: None,
            title: None,
            subtitle: None,
            series_name: None,
            series_number: None,
            isbn: None,
            settings: EditionSettings::default(),
            position,
            created_at: created.clone(),
            modified_at: created,
        }
    }
}

// ============================================================================
// Front and back matter
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum MatterKind {
    HalfTitle,
    Title,
    Copyright,
    Dedication,
    Epigraph,
    Contents,
    AlsoBy,
    /// The other books in the book's series, in reading order.
    AlsoInSeries,
    Acknowledgments,
    AboutAuthor,
    Newsletter,
    Custom,
}

text_enum!(MatterKind {
    HalfTitle => "half-title",
    Title => "title",
    Copyright => "copyright",
    Dedication => "dedication",
    Epigraph => "epigraph",
    Contents => "contents",
    AlsoBy => "also-by",
    AlsoInSeries => "also-in-series",
    Acknowledgments => "acknowledgments",
    AboutAuthor => "about-author",
    Newsletter => "newsletter",
    Custom => "custom",
});

impl MatterKind {
    /// Where a new item of this kind goes unless the writer moves it.
    pub fn default_placement(&self) -> Placement {
        match self {
            MatterKind::Acknowledgments
            | MatterKind::AboutAuthor
            | MatterKind::Newsletter
            | MatterKind::AlsoInSeries => Placement::Back,
            _ => Placement::Front,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Placement {
    Front,
    Back,
}

text_enum!(Placement {
    Front => "front",
    Back => "back",
});

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MatterItem {
    pub id: Uuid,
    pub book_id: Uuid,
    pub kind: MatterKind,
    pub placement: Placement,
    pub position: i32,
    pub title: Option<String>,
    /// HTML, the same subset as scene prose.
    pub content_html: String,
    /// `true`: every edition includes it, including ones added later.
    /// `false`: only the editions in `edition_ids`.
    pub all_editions: bool,
    pub edition_ids: Vec<Uuid>,
    pub created_at: String,
    pub modified_at: String,
}

impl MatterItem {
    pub fn new(book_id: Uuid, kind: MatterKind, placement: Placement, position: i32) -> Self {
        let created = now();
        Self {
            id: Uuid::new_v4(),
            book_id,
            kind,
            placement,
            position,
            title: None,
            content_html: String::new(),
            all_editions: true,
            edition_ids: Vec::new(),
            created_at: created.clone(),
            modified_at: created,
        }
    }

    pub fn in_edition(&self, edition_id: &Uuid) -> bool {
        self.all_editions || self.edition_ids.contains(edition_id)
    }
}

// ============================================================================
// Presets
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChapterNumberStyle {
    #[default]
    Word,
    Numeral,
    Ornament,
    None,
}

/// Where print puts the manuscript's notes. The ebook always links them to
/// endnotes at the end of each chapter.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NoteStyle {
    /// At the foot of the page.
    #[default]
    Footnotes,
    /// Gathered under "Notes" at the end of each chapter.
    Endnotes,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum HeadingAlign {
    #[default]
    Center,
    Left,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum RunningHeads {
    /// Verso: author; recto: book title.
    #[default]
    AuthorTitle,
    /// Verso: book title; recto: chapter title.
    TitleChapter,
    None,
}

/// Typographic style of a preset, stored as JSON in `presets.settings`.
/// Placeholder values from PLAN.md section 5; tune them with real samples.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PresetSettings {
    pub body_font: String,
    pub heading_font: String,
    pub body_size_pt: f32,
    pub leading_pt: f32,
    pub justify: bool,
    pub hyphenation: bool,
    /// Distance from the top margin to the chapter heading.
    pub chapter_sink_in: f32,
    pub chapter_number_style: ChapterNumberStyle,
    pub heading_align: HeadingAlign,
    pub drop_cap: bool,
    pub small_caps_lead_in: bool,
    /// Glyph used for scene breaks, e.g. `"❦"` or `"* * *"`.
    pub scene_break_glyph: String,
    pub running_heads: RunningHeads,
    pub small_caps_running_heads: bool,
    pub chapters_start_recto: bool,
    /// A large print design: preflight warns when the body type is below
    /// [`LARGE_PRINT_MIN_PT`].
    pub large_print: bool,
    /// Default margins closer to the platform minimums, for small trims.
    pub compact_margins: bool,
    /// Poetry: every line set as written (line breaks and stanzas kept, no
    /// justification or first-line indents), wrapped lines hang.
    pub verse: bool,
    /// Chapters (poems) follow on from the one before instead of starting a
    /// new page.
    pub run_on_chapters: bool,
    /// Where print sets the manuscript's notes.
    pub notes: NoteStyle,
}

/// The smallest body size preflight accepts in a large print design.
pub const LARGE_PRINT_MIN_PT: f32 = 16.0;

impl Default for PresetSettings {
    fn default() -> Self {
        Self {
            body_font: "EB Garamond".into(),
            heading_font: "EB Garamond".into(),
            body_size_pt: 11.0,
            leading_pt: 14.5,
            justify: true,
            hyphenation: true,
            chapter_sink_in: 2.0,
            chapter_number_style: ChapterNumberStyle::Word,
            heading_align: HeadingAlign::Center,
            drop_cap: false,
            small_caps_lead_in: true,
            scene_break_glyph: "* * *".into(),
            running_heads: RunningHeads::AuthorTitle,
            small_caps_running_heads: false,
            chapters_start_recto: false,
            large_print: false,
            compact_margins: false,
            verse: false,
            run_on_chapters: false,
            notes: NoteStyle::Footnotes,
        }
    }
}

impl PresetSettings {
    /// This preset with an edition's overrides applied. Override keys that
    /// aren't preset fields are ignored, and so is a value of the wrong type
    /// (the preset value stays), so a stale override never breaks a render.
    pub fn with_overrides(&self, overrides: &serde_json::Map<String, serde_json::Value>) -> Self {
        let Ok(serde_json::Value::Object(mut merged)) = serde_json::to_value(self) else {
            return self.clone();
        };
        for (key, value) in overrides {
            if !merged.contains_key(key) {
                continue;
            }
            let mut candidate = merged.clone();
            candidate.insert(key.clone(), value.clone());
            if serde_json::from_value::<PresetSettings>(candidate.clone().into()).is_ok() {
                merged = candidate;
            }
        }
        serde_json::from_value(merged.into()).unwrap_or_else(|_| self.clone())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Preset {
    pub id: Uuid,
    pub name: String,
    pub imprint: Option<String>,
    /// Built-in presets ship with the app, are refreshed on every launch, and
    /// can't be edited or deleted. Duplicate one to customise it.
    pub builtin: bool,
    pub based_on: Option<Uuid>,
    pub settings: PresetSettings,
    pub created_at: String,
    pub modified_at: String,
}

// ============================================================================
// Pen-name profiles
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct AlsoByEntry {
    pub title: String,
    pub series: Option<String>,
    /// Store link for the ebook's "Also by" page; print shows the title only.
    pub url: Option<String>,
}

/// Author and imprint details reused by every book under one pen name.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PenNameProfile {
    pub id: Uuid,
    pub pen_name: String,
    pub imprint: Option<String>,
    pub logo_path: Option<String>,
    /// Copyright page text with `{year}`, `{pen_name}`, `{imprint}` and
    /// `{isbn}` placeholders.
    pub copyright_template: Option<String>,
    pub also_by: Vec<AlsoByEntry>,
    pub bio_html: Option<String>,
    pub website: Option<String>,
    pub newsletter_url: Option<String>,
    pub created_at: String,
    pub modified_at: String,
}

impl PenNameProfile {
    pub fn new(pen_name: String) -> Self {
        let created = now();
        Self {
            id: Uuid::new_v4(),
            pen_name,
            imprint: None,
            logo_path: None,
            copyright_template: None,
            also_by: Vec::new(),
            bio_html: None,
            website: None,
            newsletter_url: None,
            created_at: created.clone(),
            modified_at: created,
        }
    }
}

// ============================================================================
// Per-chapter and per-scene print overrides
// ============================================================================

/// Which manuscript row a set of print flags belongs to.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum FlagTarget {
    Chapter,
    Scene,
}

text_enum!(FlagTarget {
    Chapter => "chapter",
    Scene => "scene",
});

/// Overrides for one chapter or scene. `None` inherits the preset.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct PrintOverrides {
    pub start_on_recto: Option<bool>,
    pub drop_cap: Option<bool>,
    pub ornament: Option<bool>,
}

impl PrintOverrides {
    pub fn is_empty(&self) -> bool {
        *self == PrintOverrides::default()
    }

    /// `self`, with any unset field taken from `fallback`.
    pub fn or(self, fallback: PrintOverrides) -> PrintOverrides {
        PrintOverrides {
            start_on_recto: self.start_on_recto.or(fallback.start_on_recto),
            drop_cap: self.drop_cap.or(fallback.drop_cap),
            ornament: self.ornament.or(fallback.ornament),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrintFlags {
    pub target: FlagTarget,
    pub target_id: Uuid,
    pub overrides: PrintOverrides,
}
