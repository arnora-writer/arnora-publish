//! The only module that talks to the Typst compiler (with `print_pdf.rs` for
//! export). Typst is pinned to an exact version in Cargo.toml; an upgrade
//! should only need changes here.
//!
//! The world is sealed: it serves the bundled template, the book's JSON and
//! the bundled OFL fonts, and nothing else. No system fonts, no file system,
//! no package downloads, so a render is the same on every machine and never
//! touches the network.

use std::sync::OnceLock;
use typst::diag::{FileError, FileResult, SourceDiagnostic, Warned};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World, WorldExt};
use typst_layout::PagedDocument;

pub const TEMPLATE: &str = include_str!("../../../resources/typst/book.typ");

/// Bundled OFL fonts as (file name, family, bytes). Each family's licence
/// is next to it in `resources/fonts/`. The EPUB writer embeds these too.
pub const FONT_ASSETS: &[(&str, &str, &[u8])] = &[
    (
        "EBGaramond-Regular.ttf",
        "EB Garamond",
        include_bytes!("../../../resources/fonts/EBGaramond-Regular.ttf"),
    ),
    (
        "EBGaramond-Italic.ttf",
        "EB Garamond",
        include_bytes!("../../../resources/fonts/EBGaramond-Italic.ttf"),
    ),
    (
        "EBGaramond-Bold.ttf",
        "EB Garamond",
        include_bytes!("../../../resources/fonts/EBGaramond-Bold.ttf"),
    ),
    (
        "EBGaramond-BoldItalic.ttf",
        "EB Garamond",
        include_bytes!("../../../resources/fonts/EBGaramond-BoldItalic.ttf"),
    ),
    (
        "CormorantGaramond-Regular.ttf",
        "Cormorant Garamond",
        include_bytes!("../../../resources/fonts/CormorantGaramond-Regular.ttf"),
    ),
    (
        "CormorantGaramond-Italic.ttf",
        "Cormorant Garamond",
        include_bytes!("../../../resources/fonts/CormorantGaramond-Italic.ttf"),
    ),
    (
        "CormorantGaramond-SemiBold.ttf",
        "Cormorant Garamond",
        include_bytes!("../../../resources/fonts/CormorantGaramond-SemiBold.ttf"),
    ),
    (
        "Spectral-Regular.ttf",
        "Spectral",
        include_bytes!("../../../resources/fonts/Spectral-Regular.ttf"),
    ),
    (
        "Spectral-Italic.ttf",
        "Spectral",
        include_bytes!("../../../resources/fonts/Spectral-Italic.ttf"),
    ),
    (
        "Spectral-SemiBold.ttf",
        "Spectral",
        include_bytes!("../../../resources/fonts/Spectral-SemiBold.ttf"),
    ),
    (
        "Spectral-Bold.ttf",
        "Spectral",
        include_bytes!("../../../resources/fonts/Spectral-Bold.ttf"),
    ),
    (
        "Spectral-BoldItalic.ttf",
        "Spectral",
        include_bytes!("../../../resources/fonts/Spectral-BoldItalic.ttf"),
    ),
    (
        "LibreBaskerville-Regular.ttf",
        "Libre Baskerville",
        include_bytes!("../../../resources/fonts/LibreBaskerville-Regular.ttf"),
    ),
    (
        "LibreBaskerville-Italic.ttf",
        "Libre Baskerville",
        include_bytes!("../../../resources/fonts/LibreBaskerville-Italic.ttf"),
    ),
    (
        "LibreBaskerville-Bold.ttf",
        "Libre Baskerville",
        include_bytes!("../../../resources/fonts/LibreBaskerville-Bold.ttf"),
    ),
    (
        "Literata-Regular.ttf",
        "Literata",
        include_bytes!("../../../resources/fonts/Literata-Regular.ttf"),
    ),
    (
        "Literata-Italic.ttf",
        "Literata",
        include_bytes!("../../../resources/fonts/Literata-Italic.ttf"),
    ),
    (
        "Literata-SemiBold.ttf",
        "Literata",
        include_bytes!("../../../resources/fonts/Literata-SemiBold.ttf"),
    ),
    (
        "Literata-Bold.ttf",
        "Literata",
        include_bytes!("../../../resources/fonts/Literata-Bold.ttf"),
    ),
    (
        "Literata-BoldItalic.ttf",
        "Literata",
        include_bytes!("../../../resources/fonts/Literata-BoldItalic.ttf"),
    ),
];

struct Fonts {
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
}

fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let fonts: Vec<Font> = FONT_ASSETS
            .iter()
            .flat_map(|(_, _, data)| Font::iter(Bytes::new(*data)))
            .collect();
        Fonts {
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
        }
    })
}

fn library() -> &'static LazyHash<Library> {
    static LIBRARY: OnceLock<LazyHash<Library>> = OnceLock::new();
    LIBRARY.get_or_init(|| LazyHash::new(Library::default()))
}

/// Family names of the bundled fonts, lowercase, sorted and de-duplicated.
pub fn bundled_families() -> Vec<String> {
    let mut families: Vec<String> = fonts()
        .book
        .families()
        .map(|(name, _)| name.to_lowercase())
        .collect();
    families.sort();
    families.dedup();
    families
}

pub fn has_family(name: &str) -> bool {
    let wanted = name.trim().to_lowercase();
    bundled_families().contains(&wanted)
}

fn file_id(path: &str) -> FileId {
    FileId::new(RootedPath::new(
        VirtualRoot::Project,
        VirtualPath::new(path).expect("static virtual path is valid"),
    ))
}

struct BookWorld {
    main: Source,
    data_id: FileId,
    data: Bytes,
    /// Extra files by name, such as cover images (`compile_with_files`).
    files: Vec<(FileId, Bytes)>,
}

impl World for BookWorld {
    fn library(&self) -> &LazyHash<Library> {
        library()
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &fonts().book
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.data_id {
            return Ok(self.data.clone());
        }
        self.files
            .iter()
            .find(|(f, _)| *f == id)
            .map(|(_, bytes)| bytes.clone())
            .ok_or(FileError::AccessDenied)
    }

    fn font(&self, index: usize) -> Option<Font> {
        fonts().fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

/// A compiled book and the compiler's warnings as plain text.
pub struct Compiled {
    pub document: PagedDocument,
    pub warnings: Vec<String>,
}

fn describe(world: &BookWorld, diag: &SourceDiagnostic) -> String {
    let snippet = world
        .range(diag.span)
        .and_then(|r| world.main.text().get(r))
        .map(|s| format!(" (at `{}`)", s.chars().take(60).collect::<String>()))
        .unwrap_or_default();
    let hints = diag
        .hints
        .iter()
        .map(|h| format!(" Hint: {}", h.v))
        .collect::<String>();
    format!("{}{snippet}.{hints}", diag.message)
}

/// Compile `source` with `data` served as `book.json`.
pub fn compile_source(source: &str, data: Vec<u8>) -> Result<Compiled, String> {
    compile_with_files(source, data, Vec::new())
}

/// Compile `source` with `data` as `book.json` and each `(name, bytes)` in
/// `files` served under that name, and nothing else (cover images).
pub fn compile_with_files(
    source: &str,
    data: Vec<u8>,
    files: Vec<(&str, Vec<u8>)>,
) -> Result<Compiled, String> {
    let world = BookWorld {
        main: Source::new(file_id("main.typ"), source.to_string()),
        data_id: file_id("book.json"),
        data: Bytes::new(data),
        files: files
            .into_iter()
            .map(|(name, bytes)| (file_id(name), Bytes::new(bytes)))
            .collect(),
    };
    let Warned { output, warnings } = typst::compile::<PagedDocument>(&world);
    let warnings = warnings.iter().map(|w| describe(&world, w)).collect();
    match output {
        Ok(document) => Ok(Compiled { document, warnings }),
        Err(errors) => Err(format!(
            "Typst couldn't lay out the book: {}",
            errors
                .iter()
                .map(|e| describe(&world, e))
                .collect::<Vec<_>>()
                .join("; ")
        )),
    }
}

/// Compile the bundled book template against a book's JSON and its image
/// files.
pub fn compile_book(data: Vec<u8>, files: Vec<(&str, Vec<u8>)>) -> Result<Compiled, String> {
    compile_with_files(TEMPLATE, data, files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_bundled_fonts_are_visible() {
        let families = bundled_families();
        assert_eq!(
            families,
            [
                "cormorant garamond",
                "eb garamond",
                "libre baskerville",
                "literata",
                "spectral"
            ]
        );
        assert!(has_family(" EB Garamond "));
        assert!(!has_family("Times New Roman"));
    }

    #[test]
    fn the_world_serves_nothing_but_the_book() {
        let source = "#let d = json(\"book.json\")\n#d.title\n#read(\"/etc/passwd\")";
        let err = compile_source(source, br#"{"title": "Hi"}"#.to_vec())
            .err()
            .unwrap();
        assert!(err.contains("Typst couldn't lay out the book"), "{err}");
        assert!(err.contains("access denied"), "{err}");
    }

    #[test]
    fn a_hard_coded_three_page_document_compiles_with_an_embedded_font() {
        // The Phase 2 spike, kept as a smoke test of the Typst stack.
        let source = "#set page(width: 6in, height: 9in)\n#set text(font: \"EB Garamond\", fallback: false)\nOne\n#pagebreak()\n_Two_\n#pagebreak()\nThree\n#text(font: \"Nope\")[x]";
        let compiled = compile_source(source, Vec::new()).unwrap();
        assert_eq!(compiled.document.pages().len(), 3);
        // Asking for a font that isn't bundled warns instead of silently
        // falling back to a system font.
        assert!(
            compiled
                .warnings
                .iter()
                .any(|w| w.contains("unknown font family")),
            "{:?}",
            compiled.warnings
        );
    }
}
