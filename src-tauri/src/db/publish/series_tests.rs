use super::*;
use crate::db::{insert_book, open_in_memory, BookMeta};

fn book(title: &str) -> SeriesBook {
    SeriesBook {
        title: title.into(),
        ..Default::default()
    }
}

#[test]
fn books_are_read_in_number_order() {
    let mut s = Series::new("The Lantern Ledger".into());
    s.books = vec![
        SeriesBook {
            number: Some("2".into()),
            ..book("Second Light")
        },
        SeriesBook {
            number: Some("Prequel".into()),
            ..book("Before the Lamps")
        },
        SeriesBook {
            number: Some("1".into()),
            ..book("Harbour Lamps")
        },
        SeriesBook {
            number: Some("1.5".into()),
            ..book("A Lamp Between")
        },
        book("   "),
    ];
    let titles: Vec<_> = s.in_order().iter().map(|b| b.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Harbour Lamps",
            "A Lamp Between",
            "Second Light",
            "Before the Lamps"
        ]
    );
}

#[test]
fn the_title_line_fills_its_placeholders() {
    let mut s = Series::new("The Lantern Ledger".into());
    assert_eq!(
        s.title_line_for(Some(" 2 ")).as_deref(),
        Some("Book 2 of The Lantern Ledger")
    );
    assert_eq!(
        s.title_line_for(None).as_deref(),
        Some("The Lantern Ledger")
    );
    s.title_line = Some("A {series} novel".into());
    assert_eq!(
        s.title_line_for(Some("3")).as_deref(),
        Some("A The Lantern Ledger novel")
    );
    assert_eq!(
        s.title_line_for(None).as_deref(),
        Some("A The Lantern Ledger novel")
    );
    s.title_line = Some(" ".into());
    assert_eq!(
        s.title_line_for(Some("1")),
        None,
        "an empty line turns it off"
    );
}

#[test]
fn a_book_finds_its_place_once() {
    let id = Uuid::new_v4();
    let mut s = Series::new("The Lantern Ledger".into());
    s.books.push(book("harbour lamps"));
    assert!(s.place_book(id, "Harbour Lamps", Some("1")));
    assert_eq!(
        s.books.len(),
        1,
        "a typed-in book with the same title is claimed"
    );
    assert_eq!(s.books[0].book_id, Some(id));
    assert!(
        !s.place_book(id, "Harbour Lamps", Some("1")),
        "nothing changed"
    );
    assert!(s.place_book(id, "Harbour Lamps", Some(" ")));
    assert_eq!(s.books[0].number, None);
    assert!(s.place_book(Uuid::new_v4(), "Second Light", Some("2")));
    assert_eq!(s.books.len(), 2);
    assert!(s.remove_book(id));
    assert!(!s.remove_book(id));
    assert_eq!(s.books.len(), 1);
}

#[test]
fn series_round_trip_and_books_move_between_them() {
    let conn = open_in_memory().unwrap();
    let meta = BookMeta::new("Harbour Lamps");
    insert_book(&conn, &meta).unwrap();
    let mut a = Series::new("The Lantern Ledger".into());
    a.pen_name_profile_id = Some(Uuid::new_v4());
    a.newsletter_html = Some("<p>Join the readers.</p>".into());
    let b = Series::new("Northlight Tales".into());
    put_series(&conn, &a).unwrap();
    put_series(&conn, &b).unwrap();
    assert_eq!(get_series(&conn, &a.id).unwrap().unwrap(), a);
    assert_eq!(
        get_book_series(&conn, &meta.id).unwrap(),
        BookSeries::default()
    );
    assert!(place_book_in_series(&conn).unwrap().is_empty());

    let join = |id: Uuid, n: &str| BookSeries {
        series_id: Some(id),
        series_number: Some(n.into()),
    };
    set_book_series(&conn, &meta.id, &join(a.id, " 1 ")).unwrap();
    assert_eq!(
        get_book_series(&conn, &meta.id).unwrap(),
        join(a.id, "1"),
        "the number is trimmed"
    );
    let changed = place_book_in_series(&conn).unwrap();
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].books[0].book_id, Some(meta.id));
    assert!(changed[0].modified_at >= a.modified_at);

    set_book_series(&conn, &meta.id, &join(b.id, "4")).unwrap();
    let changed = place_book_in_series(&conn).unwrap();
    assert_eq!(changed.len(), 2, "left one series, joined the other");
    assert!(get_series(&conn, &a.id).unwrap().unwrap().books.is_empty());
    assert_eq!(
        get_series(&conn, &b.id).unwrap().unwrap().books[0]
            .number
            .as_deref(),
        Some("4")
    );

    assert!(delete_series(&conn, &b.id).unwrap());
    assert_eq!(
        get_book_series(&conn, &meta.id).unwrap().series_id,
        None,
        "deleting a series takes the book out of it"
    );
    let names: Vec<_> = get_series_list(&conn)
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(names, ["The Lantern Ledger"]);
}

#[test]
fn an_empty_book_file_has_nothing_to_place() {
    let conn = open_in_memory().unwrap();
    assert!(place_book_in_series(&conn).unwrap().is_empty());
}
