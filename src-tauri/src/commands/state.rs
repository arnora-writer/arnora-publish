//! What the running app holds: the book file that's open, if any.

use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::Mutex;
use uuid::Uuid;

/// An open `.arnorabook` file.
pub struct OpenBook {
    pub path: PathBuf,
    pub book_id: Uuid,
    pub conn: Connection,
}

#[derive(Default)]
pub struct AppState {
    book: Mutex<Option<OpenBook>>,
}

pub const NO_BOOK_OPEN: &str = "No book is open.";

impl AppState {
    /// Run `f` with the open book, or fail with [`NO_BOOK_OPEN`].
    pub fn with_book<T>(
        &self,
        f: impl FnOnce(&mut OpenBook) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut guard = self.book.lock().map_err(|e| e.to_string())?;
        match guard.as_mut() {
            Some(book) => f(book),
            None => Err(NO_BOOK_OPEN.to_string()),
        }
    }

    /// Make `book` the open book, closing any other.
    pub fn set_book(&self, book: OpenBook) -> Result<(), String> {
        *self.book.lock().map_err(|e| e.to_string())? = Some(book);
        Ok(())
    }

    /// Close the open book. Closing when none is open does nothing.
    pub fn close_book(&self) -> Result<(), String> {
        *self.book.lock().map_err(|e| e.to_string())? = None;
        Ok(())
    }

    pub fn is_open(&self) -> bool {
        self.book.lock().map(|b| b.is_some()).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_book() -> OpenBook {
        OpenBook {
            path: PathBuf::from("/tmp/x.arnorabook"),
            book_id: Uuid::new_v4(),
            conn: crate::db::open_in_memory().unwrap(),
        }
    }

    #[test]
    fn with_book_fails_until_a_book_is_open() {
        let state = AppState::default();
        assert!(!state.is_open());
        assert_eq!(
            state.with_book(|_| Ok(())).unwrap_err(),
            NO_BOOK_OPEN.to_string()
        );
        let book = open_book();
        let id = book.book_id;
        state.set_book(book).unwrap();
        assert!(state.is_open());
        assert_eq!(state.with_book(|b| Ok(b.book_id)).unwrap(), id);
        state.close_book().unwrap();
        assert!(!state.is_open());
        state.close_book().unwrap();
    }
}
