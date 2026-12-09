//! A Dessin's pictures, sealed, one row per drawing, two on each theme's paper: written with the
//! patch that saves the drawing, read one at a time where it is shown. The rules are in
//! `notes::drawing`.

use diesel::prelude::*;

use crate::db::schema::{drawing_pictures, notes};
use crate::error::StorageError;
use crate::notes::drawing::{ByPaper, DrawingRef, Paper, Pictures, sort_drawings, uri_of};
use crate::notes::kind::NoteKind;
use crate::vault::key::Vault;

#[derive(Insertable)]
#[diesel(table_name = drawing_pictures)]
struct PicturesRow<'a> {
    note_id: &'a str,
    /// The dark paper's, the columns from before there were two.
    thumbnail: Vec<u8>,
    picture: Vec<u8>,
    /// `None` in a row from before them alone.
    light_thumbnail: Option<Vec<u8>>,
    light_picture: Option<Vec<u8>>,
}

/// Replaces whatever the drawing had: the pictures are always taken together.
pub fn save(
    connection: &mut SqliteConnection,
    vault: &Vault,
    note_id: &str,
    pictures: &ByPaper<Pictures>,
) -> Result<(), StorageError> {
    let (dark, light) = (&pictures.dark, &pictures.light);
    diesel::replace_into(drawing_pictures::table)
        .values(PicturesRow {
            note_id,
            thumbnail: vault.seal_bytes(&dark.thumbnail)?,
            picture: vault.seal_bytes(&dark.picture)?,
            light_thumbnail: Some(vault.seal_bytes(&light.thumbnail)?),
            light_picture: Some(vault.seal_bytes(&light.picture)?),
        })
        .execute(connection)?;
    Ok(())
}

pub fn remove(connection: &mut SqliteConnection, note_id: &str) -> Result<(), StorageError> {
    diesel::delete(drawing_pictures::table.find(note_id)).execute(connection)?;
    Ok(())
}

#[derive(Clone, Copy)]
pub enum Which {
    Thumbnail,
    Picture,
}

/// One of a drawing's pictures on `paper`, opened, as a data URI. `None` for a drawing in the
/// trash, one whose pictures on that paper were never taken, or no drawing at all.
pub fn read(
    connection: &mut SqliteConnection,
    vault: &Vault,
    note_id: &str,
    (which, paper): (Which, Paper),
) -> Result<Option<String>, StorageError> {
    let live = drawing_pictures::table
        .inner_join(notes::table)
        .filter(drawing_pictures::note_id.eq(note_id))
        .filter(notes::deleted_at.is_null());
    // Only the one asked for leaves the database: the others are bigger, or on another paper.
    let sealed: Option<Option<Vec<u8>>> = match (which, paper) {
        (Which::Thumbnail, Paper::Dark) => {
            live.select(drawing_pictures::thumbnail.nullable()).first(connection)
        }
        (Which::Picture, Paper::Dark) => live.select(drawing_pictures::picture.nullable()).first(connection),
        (Which::Thumbnail, Paper::Light) => live.select(drawing_pictures::light_thumbnail).first(connection),
        (Which::Picture, Paper::Light) => live.select(drawing_pictures::light_picture).first(connection),
    }
    .optional()?;

    sealed.flatten().map(|bytes| Ok(uri_of(&vault.open_bytes(&bytes)?))).transpose()
}

/// Every drawing out of the trash, by title: only their titles are opened.
pub fn drawings(connection: &mut SqliteConnection, vault: &Vault) -> Result<Vec<DrawingRef>, StorageError> {
    let rows: Vec<(String, String)> = notes::table
        .filter(notes::kind.eq(NoteKind::Drawing.as_str()))
        .filter(notes::deleted_at.is_null())
        .select((notes::id, notes::title))
        .load(connection)?;
    let mut drawings = rows
        .into_iter()
        .map(|(id, title)| Ok(DrawingRef { id, title: vault.open(&title)? }))
        .collect::<Result<Vec<_>, StorageError>>()?;
    sort_drawings(&mut drawings);
    Ok(drawings)
}

/// A duplicate's: the sealed bytes as they are, under the copy's id.
pub fn copy(connection: &mut SqliteConnection, from: &str, to: &str) -> Result<(), StorageError> {
    let columns = (
        drawing_pictures::thumbnail,
        drawing_pictures::picture,
        drawing_pictures::light_thumbnail,
        drawing_pictures::light_picture,
    );
    let Some((thumbnail, picture, light_thumbnail, light_picture)) = drawing_pictures::table
        .filter(drawing_pictures::note_id.eq(from))
        .select(columns)
        .first::<(Vec<u8>, Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>)>(connection)
        .optional()?
    else {
        return Ok(());
    };

    diesel::insert_into(drawing_pictures::table)
        .values(PicturesRow { note_id: to, thumbnail, picture, light_thumbnail, light_picture })
        .execute(connection)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Library, open_in_memory};
    use crate::notes::fixtures::{NOW, at, note};
    use crate::notes::model::Note;
    use crate::notes::store;

    fn shelf() -> (Library, String) {
        let mut library = open_in_memory().unwrap();
        let space = crate::spaces::store::create(&mut library, "Work").unwrap().id;
        (library, space)
    }

    fn drawing(library: &mut Library, space: &str, id: &str, title: &str) {
        let drawn = Note {
            id: id.into(),
            space_id: space.into(),
            title: title.into(),
            kind: NoteKind::Drawing,
            ..note()
        };
        store::insert_imported(library, &drawn).unwrap();
    }

    /// The same two on both papers.
    fn taken(thumbnail: &[u8], picture: &[u8]) -> ByPaper<Pictures> {
        let both = Pictures { thumbnail: thumbnail.to_vec(), picture: picture.to_vec() };
        ByPaper { dark: both.clone(), light: both }
    }

    /// The thumbnail and the picture on `paper`.
    fn shown_on(library: &mut Library, id: &str, paper: Paper) -> (Option<String>, Option<String>) {
        let (db, vault) = library.split();
        let small = read(db, vault, id, (Which::Thumbnail, paper)).unwrap();
        (small, read(db, vault, id, (Which::Picture, paper)).unwrap())
    }

    fn shown(library: &mut Library, id: &str) -> (Option<String>, Option<String>) {
        shown_on(library, id, Paper::Dark)
    }

    #[test]
    fn a_drawing_s_pictures_read_back_each_as_a_data_uri() {
        let (mut library, space) = shelf();
        drawing(&mut library, &space, "d-1", "Plan");
        let (db, vault) = library.split();

        save(db, vault, "d-1", &taken(b"small", b"large")).unwrap();

        assert_eq!(shown(&mut library, "d-1"), (Some(uri_of(b"small")), Some(uri_of(b"large"))));
    }

    #[test]
    fn each_paper_reads_its_own_pictures() {
        let (mut library, space) = shelf();
        drawing(&mut library, &space, "d-1", "Plan");
        let mut pictures = taken(b"dark-small", b"dark-large");
        pictures.light = Pictures { thumbnail: b"light-small".to_vec(), picture: b"light-large".to_vec() };
        let (db, vault) = library.split();

        save(db, vault, "d-1", &pictures).unwrap();

        let light = (Some(uri_of(b"light-small")), Some(uri_of(b"light-large")));
        assert_eq!(shown_on(&mut library, "d-1", Paper::Light), light);
        assert_eq!(shown(&mut library, "d-1"), (Some(uri_of(b"dark-small")), Some(uri_of(b"dark-large"))));
    }

    /// The pictures from before are the dark paper's; the light ones are not there yet.
    #[test]
    fn a_row_written_before_the_light_paper_keeps_its_pictures_as_the_dark_ones() {
        use diesel_migrations::MigrationHarness;
        let (mut library, space) = shelf();
        drawing(&mut library, &space, "d-1", "Plan");
        library.db().revert_last_migration(crate::db::migration::MIGRATIONS).unwrap();
        let (db, vault) = library.split();
        let (small, large) = (vault.seal_bytes(b"small").unwrap(), vault.seal_bytes(b"large").unwrap());
        diesel::sql_query("INSERT INTO drawing_pictures (note_id, thumbnail, picture) VALUES ('d-1', ?, ?)")
            .bind::<diesel::sql_types::Binary, _>(small)
            .bind::<diesel::sql_types::Binary, _>(large)
            .execute(db)
            .unwrap();

        library.db().run_pending_migrations(crate::db::migration::MIGRATIONS).unwrap();

        assert_eq!(shown(&mut library, "d-1"), (Some(uri_of(b"small")), Some(uri_of(b"large"))));
        assert_eq!(shown_on(&mut library, "d-1", Paper::Light), (None, None));
    }

    #[test]
    fn pictures_saved_again_replace_the_ones_before() {
        let (mut library, space) = shelf();
        drawing(&mut library, &space, "d-1", "Plan");
        let (db, vault) = library.split();
        save(db, vault, "d-1", &taken(b"old", b"old")).unwrap();

        save(db, vault, "d-1", &taken(b"new", b"newer")).unwrap();

        assert_eq!(shown(&mut library, "d-1").1, Some(uri_of(b"newer")));
    }

    #[test]
    fn a_drawing_without_pictures_a_trashed_one_or_none_at_all_shows_nothing() {
        let (mut library, space) = shelf();
        drawing(&mut library, &space, "bare", "Bare");
        drawing(&mut library, &space, "trashed", "Trashed");
        let (db, vault) = library.split();
        save(db, vault, "trashed", &taken(b"a", b"b")).unwrap();
        crate::notes::fixtures::trash(&mut library, "trashed", at(NOW));
        drawing(&mut library, &space, "removed", "Removed");
        let (db, vault) = library.split();
        save(db, vault, "removed", &taken(b"a", b"b")).unwrap();
        remove(db, "removed").unwrap();

        for id in ["bare", "trashed", "removed", "missing"] {
            assert_eq!(shown(&mut library, id), (None, None), "{id}");
            assert_eq!(shown_on(&mut library, id, Paper::Light), (None, None), "{id}");
        }
    }

    #[test]
    fn each_picture_is_sealed_in_its_column() {
        let (mut library, space) = shelf();
        drawing(&mut library, &space, "d-1", "Plan");
        let (db, vault) = library.split();
        save(db, vault, "d-1", &taken(b"secret-small", b"secret-large")).unwrap();

        let (dark, light): (Vec<u8>, Option<Vec<u8>>) = drawing_pictures::table
            .select((drawing_pictures::picture, drawing_pictures::light_thumbnail))
            .first(library.db())
            .unwrap();

        for stored in [dark, light.unwrap()] {
            assert!(!stored.windows(6).any(|window| window == b"secret"));
        }
    }

    #[test]
    fn the_drawings_are_those_out_of_the_trash_by_their_title() {
        let (mut library, space) = shelf();
        drawing(&mut library, &space, "d-1", "zèbre");
        drawing(&mut library, &space, "d-2", "Écran");
        drawing(&mut library, &space, "d-3", "gone");
        crate::notes::fixtures::trash(&mut library, "d-3", at(NOW));
        let snippet = Note { id: "s-1".into(), space_id: space.clone(), title: "a snippet".into(), ..note() };
        store::insert_imported(&mut library, &snippet).unwrap();

        let (db, vault) = library.split();
        let titles: Vec<String> =
            drawings(db, vault).unwrap().into_iter().map(|drawing| drawing.title).collect();

        assert_eq!(titles, ["Écran", "zèbre"]);
    }

    #[test]
    fn a_copy_takes_the_pictures_and_a_drawing_without_any_gives_none() {
        let (mut library, space) = shelf();
        drawing(&mut library, &space, "d-1", "Plan");
        drawing(&mut library, &space, "d-2", "Copy");
        drawing(&mut library, &space, "d-3", "Bare");
        drawing(&mut library, &space, "d-4", "Copy of bare");
        let (db, vault) = library.split();
        save(db, vault, "d-1", &taken(b"small", b"large")).unwrap();

        copy(db, "d-1", "d-2").unwrap();
        copy(db, "d-3", "d-4").unwrap();

        for paper in [Paper::Dark, Paper::Light] {
            assert_eq!(shown_on(&mut library, "d-2", paper), shown_on(&mut library, "d-1", paper));
        }
        assert_eq!(shown(&mut library, "d-4"), (None, None));
    }

    /// The drawing patched with `pictures` taken, or with none: emptied.
    fn patched(library: &mut Library, id: &str, pictures: Option<&ByPaper<Pictures>>) -> Note {
        let patch = crate::notes::model::NotePatch::default();
        store::update_drawn(library, id, &patch, Some(pictures), at("2026-07-26T09:00:00.000Z")).unwrap()
    }

    /// An imported drawing is pictured at its first opening, and that is no edit (DES-15).
    #[test]
    fn a_drawing_s_patch_writes_its_pictures_without_dating_it() {
        let (mut library, space) = shelf();
        drawing(&mut library, &space, "d-1", "Plan");

        let saved = patched(&mut library, "d-1", Some(&taken(b"small", b"large")));

        assert_eq!(saved.updated_at, at(NOW));
        assert_eq!(shown(&mut library, "d-1").0, Some(uri_of(b"small")));
    }

    #[test]
    fn a_drawing_emptied_by_its_patch_has_no_picture_any_more() {
        let (mut library, space) = shelf();
        drawing(&mut library, &space, "d-1", "Plan");
        patched(&mut library, "d-1", Some(&taken(b"small", b"large")));

        patched(&mut library, "d-1", None);

        assert_eq!(shown(&mut library, "d-1"), (None, None));
    }

    #[test]
    fn a_note_that_is_no_drawing_keeps_no_picture() {
        let (mut library, space) = shelf();
        let snippet = Note { id: "s-1".into(), space_id: space, ..note() };
        store::insert_imported(&mut library, &snippet).unwrap();

        patched(&mut library, "s-1", Some(&taken(b"small", b"large")));

        let left: i64 = drawing_pictures::table.count().get_result(library.db()).unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn a_purge_takes_a_drawing_s_pictures_with_it() {
        let (mut library, space) = shelf();
        drawing(&mut library, &space, "d-1", "Plan");
        patched(&mut library, "d-1", Some(&taken(b"small", b"large")));
        crate::notes::fixtures::trash(&mut library, "d-1", at(NOW));

        store::trash::purge(&mut library, &["d-1".to_string()]).unwrap();

        let left: i64 = drawing_pictures::table.count().get_result(library.db()).unwrap();
        assert_eq!(left, 0);
    }
}
