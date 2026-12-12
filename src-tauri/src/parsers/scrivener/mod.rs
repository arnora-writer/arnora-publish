//! Scrivener 3 manuscript importer.
//!
//! Reads a `.scriv` project (or the `.scrivx` file inside it, which is what
//! Windows shows) as a finished manuscript. Only the Draft folder is read, and
//! only the items with "Include in Compile" ticked:
//!
//! - a folder that holds other folders is a **part**, and its folders are chapters;
//! - any other folder is a **chapter** (a "Chapter 1:" prefix is dropped,
//!   since the template numbers chapters), and the text documents in it (with
//!   their sub-documents, in binder order) are its scenes. Text written on the
//!   folder itself becomes the chapter's opening scene;
//! - a text document straight in the Draft (or in a part) is a chapter of its
//!   own, with its sub-documents as further scenes.
//!
//! The result is the same [`ParsedDocx`] the Word and Markdown readers return,
//! so the mapping preview and the book file work the same way. Pictures in
//! the text (PNG and JPEG) become figures; Scrivener for Mac keeps them as
//! files beside each document's `content.rtf`.

mod rtf;
mod scrivx;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;

use super::docx::{
    chapter_title, file_stem, ChapterSummary, DocxOptions, DocxPreview, Dropped, ParsedDocx,
    SectionSummary,
};
use super::matter::SectionRole;
use crate::db::{BookMeta, Chapter, ImportedImage, Scene, SourceKind};
use crate::kindling_derived::html::count_words;
pub use rtf::rtf_to_html;
use scrivx::{parse_scrivx, BinderItem};

#[derive(Debug, Error)]
pub enum ScrivenerError {
    #[error("Couldn't read the Scrivener project: {0}")]
    Io(#[from] std::io::Error),
    #[error("Couldn't read the Scrivener project's binder: {0}")]
    Xml(#[from] quick_xml::Error),
    #[error("This folder isn't a Scrivener project: it has no .scrivx file.")]
    NoScrivx,
    #[error("This looks like a Scrivener 2 project. Open it in Scrivener 3 once to update it, then import it again.")]
    Scrivener2,
    #[error("The Scrivener project has no Draft folder.")]
    NoDraft,
    #[error("The Scrivener project is damaged: {0}")]
    Invalid(String),
}

/// Whether `path` is a Scrivener project: a `.scriv` bundle or its `.scrivx`.
pub fn is_scrivener(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "scriv" | "scrivx"))
}

/// The `.scriv` bundle folder for a path to the bundle or to its `.scrivx`.
pub fn bundle_dir(path: &Path) -> PathBuf {
    let is_scrivx = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("scrivx"));
    match path.parent() {
        Some(parent) if is_scrivx => parent.to_path_buf(),
        _ => path.to_path_buf(),
    }
}

fn find_scrivx(bundle: &Path) -> Result<PathBuf, ScrivenerError> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(bundle)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("scrivx"))
        })
        .collect();
    found.sort();
    found.into_iter().next().ok_or(ScrivenerError::NoScrivx)
}

/// A content hash of the project's binder and every document's text, so
/// Update manuscript can tell whether anything changed since the import.
/// Scrivener's own settings, search index and backups are left out, since
/// opening a project rewrites them.
pub fn bundle_hash(path: &Path) -> Result<String, ScrivenerError> {
    let bundle = bundle_dir(path);
    let scrivx = find_scrivx(&bundle)?;
    let mut hasher = Sha256::new();
    hasher.update(std::fs::read(&scrivx)?);
    let data = bundle.join("Files").join("Data");
    if data.is_dir() {
        let mut ids: Vec<String> = std::fs::read_dir(&data)?
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .collect();
        ids.sort();
        for id in ids {
            let content = data.join(&id).join("content.rtf");
            if let Ok(bytes) = std::fs::read(&content) {
                hasher.update(id.as_bytes());
                hasher.update([0]);
                hasher.update(&bytes);
                // Pictures sit beside the text on a Mac.
                let mut files: Vec<PathBuf> = std::fs::read_dir(data.join(&id))?
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_file() && p.file_name().is_some_and(|n| n != "content.rtf"))
                    .collect();
                files.sort();
                for file in files {
                    if let Ok(bytes) = std::fs::read(&file) {
                        hasher.update(file.file_name().unwrap_or_default().as_encoded_bytes());
                        hasher.update([0]);
                        hasher.update(&bytes);
                    }
                }
            }
        }
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Pictures read so far, and how many couldn't be used.
#[derive(Default)]
struct Pictures {
    images: Vec<ImportedImage>,
    dropped: u32,
}

/// Upper bound for one picture file.
const MAX_PICTURE_BYTES: u64 = 64 * 1024 * 1024;

impl Pictures {
    /// Store a picture and return its figure HTML. Files must sit right in
    /// the document's own folder.
    fn resolve(&mut self, doc_dir: &Path, picture: rtf::RtfPicture) -> Option<String> {
        let (image, width_in) = match picture {
            rtf::RtfPicture::Data { bytes, width_in } => {
                (ImportedImage::new("picture", bytes), width_in)
            }
            rtf::RtfPicture::File { name, width_in } => {
                let safe = !name.contains(['/', '\\']) && name != ".." && name != ".";
                let bytes = safe
                    .then(|| std::fs::File::open(doc_dir.join(&name)).ok())
                    .flatten()
                    .and_then(|file| {
                        let mut bytes = Vec::new();
                        std::io::Read::read_to_end(
                            &mut std::io::Read::take(file, MAX_PICTURE_BYTES + 1),
                            &mut bytes,
                        )
                        .ok()?;
                        (bytes.len() as u64 <= MAX_PICTURE_BYTES).then_some(bytes)
                    });
                (bytes.and_then(|b| ImportedImage::new(name, b)), width_in)
            }
        };
        let Some(image) = image else {
            self.dropped += 1;
            return None;
        };
        let html = format!(
            "<figure><img src=\"asset:{}\" alt=\"\"{}/></figure>",
            image.id,
            width_in
                .filter(|w| *w > 0.05)
                .map(|w| format!(" data-width-in=\"{w:.2}\""))
                .unwrap_or_default()
        );
        if !self.images.iter().any(|i| i.id == image.id) {
            self.images.push(image);
        }
        Some(html)
    }
}

/// Read and convert one document's `content.rtf`. `None` when the document
/// has no text file or it can't be read (Scrivener leaves empty documents
/// without one).
fn read_rtf_content(
    data_dir: &Path,
    uuid: &str,
    pictures: &mut Pictures,
) -> Result<Option<String>, ScrivenerError> {
    // Binder identifiers are directory names, never paths. Reject both
    // platforms' separators wherever the import runs.
    if uuid.is_empty() {
        return Ok(None);
    }
    if !uuid
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(ScrivenerError::Invalid(
            "a binder item has an invalid identifier".into(),
        ));
    }
    let Ok(canonical) = data_dir.join(uuid).join("content.rtf").canonicalize() else {
        return Ok(None);
    };
    if !canonical.starts_with(data_dir.canonicalize()?) {
        return Err(ScrivenerError::Invalid(
            "a document points outside the project".into(),
        ));
    }
    let Ok(bytes) = std::fs::read(canonical) else {
        return Ok(None);
    };
    let doc_dir = data_dir.join(uuid);
    let html = rtf::rtf_to_html_with_pictures(&rtf::decode_rtf_bytes(bytes), &mut |picture| {
        pictures.resolve(&doc_dir, picture)
    });
    Ok((!html.is_empty()).then_some(html))
}

/// Walks the Draft folder and collects chapters and scenes.
struct Builder<'a> {
    book_id: Uuid,
    data_dir: &'a Path,
    /// True when the project marks included items with an explicit tag, so an
    /// item without one is left out. Projects with no tags at all include
    /// everything.
    tagged: bool,
    chapters: Vec<Chapter>,
    scenes: Vec<Scene>,
    skipped: Vec<String>,
    pictures: Pictures,
}

fn any_tagged(items: &[BinderItem]) -> bool {
    items
        .iter()
        .any(|i| i.include_in_compile.is_some() || any_tagged(&i.children))
}

impl Builder<'_> {
    fn included(&self, item: &BinderItem) -> bool {
        if self.tagged {
            item.include_in_compile == Some(true)
        } else {
            item.include_in_compile != Some(false)
        }
    }

    /// Note an item that was left out, unless it's untitled.
    fn skip(&mut self, item: &BinderItem) {
        let title = if item.title.is_empty() {
            "Untitled".to_string()
        } else {
            item.title.clone()
        };
        self.skipped.push(title);
    }

    /// A part, or a chapter whose "Chapter 1:" prefix is dropped: the print
    /// template numbers chapters itself.
    fn add_chapter(&mut self, title: &str, is_part: bool) -> Uuid {
        let position = i32::try_from(self.chapters.len()).unwrap_or(i32::MAX);
        let title = if is_part {
            title.to_string()
        } else {
            chapter_title(title)
        };
        let chapter = Chapter::new(self.book_id, title, position).with_is_part(is_part);
        let id = chapter.id;
        self.chapters.push(chapter);
        id
    }

    fn add_scene(&mut self, chapter_id: Uuid, item: &BinderItem) -> Result<(), ScrivenerError> {
        let html =
            read_rtf_content(self.data_dir, &item.uuid, &mut self.pictures)?.unwrap_or_default();
        let position = self
            .scenes
            .iter()
            .filter(|s| s.chapter_id == chapter_id)
            .count();
        let position = i32::try_from(position).unwrap_or(i32::MAX);
        self.scenes
            .push(Scene::new(chapter_id, item.title.clone(), position).with_html(html));
        Ok(())
    }

    /// A text document and its included sub-documents, in binder order.
    fn add_text_tree(&mut self, chapter_id: Uuid, item: &BinderItem) -> Result<(), ScrivenerError> {
        self.add_scene(chapter_id, item)?;
        for child in &item.children {
            if child.item_type != "Text" {
                continue;
            }
            if self.included(child) {
                self.add_text_tree(chapter_id, child)?;
            } else {
                self.skip(child);
            }
        }
        Ok(())
    }

    fn walk(&mut self, items: &[BinderItem]) -> Result<(), ScrivenerError> {
        for item in items {
            if !matches!(item.item_type.as_str(), "Folder" | "Text") {
                continue;
            }
            if !self.included(item) {
                self.skip(item);
                continue;
            }
            if item.item_type == "Text" {
                let chapter_id = self.add_chapter(&item.title, false);
                self.add_text_tree(chapter_id, item)?;
                continue;
            }
            let is_part = item
                .children
                .iter()
                .any(|c| c.item_type == "Folder" && self.included(c));
            if is_part {
                self.add_chapter(&item.title, true);
                self.walk(&item.children)?;
                continue;
            }
            let chapter_id = self.add_chapter(&item.title, false);
            // Text typed on the folder itself opens the chapter.
            if let Some(html) = read_rtf_content(self.data_dir, &item.uuid, &mut self.pictures)? {
                let position = 0;
                self.scenes
                    .push(Scene::new(chapter_id, item.title.clone(), position).with_html(html));
            }
            for child in &item.children {
                if child.item_type != "Text" {
                    continue;
                }
                if self.included(child) {
                    self.add_text_tree(chapter_id, child)?;
                } else {
                    self.skip(child);
                }
            }
        }
        Ok(())
    }
}

/// Parse a Scrivener 3 project into a book ready to insert.
pub fn parse_scrivener(path: &Path) -> Result<ParsedDocx, ScrivenerError> {
    let bundle = bundle_dir(path);
    let scrivx = find_scrivx(&bundle)?;
    let binder = parse_scrivx(&std::fs::read_to_string(&scrivx)?)?;
    let data_dir = bundle.join("Files").join("Data");
    if !data_dir.is_dir() && bundle.join("Files").join("Docs").is_dir() {
        return Err(ScrivenerError::Scrivener2);
    }
    let draft = binder
        .iter()
        .find(|item| item.item_type == "DraftFolder")
        .ok_or(ScrivenerError::NoDraft)?;

    let book = BookMeta::new(file_stem(&bundle));
    let mut builder = Builder {
        book_id: book.id,
        data_dir: &data_dir,
        tagged: any_tagged(&draft.children),
        chapters: Vec::new(),
        scenes: Vec::new(),
        skipped: Vec::new(),
        pictures: Pictures::default(),
    };
    builder.walk(&draft.children)?;
    let Builder {
        chapters,
        scenes,
        skipped,
        pictures,
        ..
    } = builder;

    let summaries: Vec<ChapterSummary> = chapters
        .iter()
        .map(|chapter| {
            let own: Vec<&Scene> = scenes
                .iter()
                .filter(|s| s.chapter_id == chapter.id)
                .collect();
            ChapterSummary {
                title: chapter.title.clone(),
                is_part: chapter.is_part,
                scene_count: u32::try_from(own.len()).unwrap_or(u32::MAX),
                word_count: u32::try_from(own.iter().map(|s| count_words(&s.html)).sum::<usize>())
                    .unwrap_or(u32::MAX),
            }
        })
        .collect();
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let preview = DocxPreview {
        book_title: book.title.clone(),
        part_count: count(chapters.iter().filter(|c| c.is_part).count()),
        chapter_count: count(chapters.iter().filter(|c| !c.is_part).count()),
        scene_count: count(scenes.len()),
        word_count: summaries.iter().map(|c| c.word_count).sum(),
        levels: Vec::new(),
        headings_from_text: false,
        sections: summaries
            .iter()
            .map(|c| SectionSummary {
                key: c.title.clone(),
                title: c.title.clone(),
                is_part: c.is_part,
                role: SectionRole::Chapter,
                detected: SectionRole::Chapter,
                scene_count: c.scene_count,
                word_count: c.word_count,
            })
            .collect(),
        matter_count: 0,
        chapters: summaries,
        front_matter_paragraphs: 0,
        front_matter_words: 0,
        front_matter_kept: false,
        skipped_part_paragraphs: 0,
        single_blank_runs: 0,
        multi_blank_runs: 0,
        dropped: Dropped {
            images: pictures.dropped,
            ..Dropped::default()
        },
        image_count: count(pictures.images.len()),
        note_count: 0,
        skipped_documents: skipped,
        cover_picture: None,
        options: DocxOptions::default(),
    };
    Ok(ParsedDocx {
        book,
        source_kind: SourceKind::Scrivener,
        chapters,
        scenes,
        images: pictures.images,
        matter: Vec::new(),
        cover: None,
        preview,
    })
}
