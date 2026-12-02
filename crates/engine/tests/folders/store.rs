use super::*;

use diesel::prelude::*;
use engine::db::schema::folders;
use engine::error::StorageError;
use engine::folders::board::{BoardPoint, columns_in, zone_height};
use engine::folders::model::{FolderColour, FolderContents, NoteFiling};
use engine::folders::store::board::{frame_of, positions, set_frame, set_position};
use engine::folders::store::{
    belongs_to, by_id, contents, delete, exists, file_many, lineage, move_into, recolour, rename,
    restore_filings, subtree,
};
use engine::notes::store::trash::{list_trashed, trash};

fn sorted(mut filings: Vec<NoteFiling>) -> Vec<NoteFiling> {
    filings.sort_by(|left, right| left.note_id.cmp(&right.note_id));
    filings
}

fn filing(note_id: &str, folder_id: Option<&str>) -> NoteFiling {
    NoteFiling {
        note_id: note_id.to_string(),
        folder_id: folder_id.map(str::to_string),
    }
}

fn tall_enough(notes: usize, nested: bool) -> i32 {
    zone_height(notes, columns_in(default_zone_width()), nested, CARD)
}

fn height_of(connection: &mut Library, folder_id: &str) -> i32 {
    frame_of(connection.db(), folder_id)
        .unwrap()
        .unwrap()
        .height
}

/// The order the board lays its zones out in: a rename does not reshuffle it.
#[test]
fn folders_are_listed_in_the_order_they_were_made_one_space_or_every_one() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let zeta = create(&mut connection, &work, None, "Zeta", t1())
        .unwrap()
        .id;
    create(&mut connection, &work, None, "Alpha", t0()).unwrap();
    create(&mut connection, &home, None, "Garden", t0()).unwrap();
    rename(&mut connection, &zeta, "Aardvark").unwrap();

    let mut every: Vec<String> = list(&mut connection, None)
        .unwrap()
        .into_iter()
        .map(|folder| folder.name)
        .collect();
    every.sort();

    assert_eq!(names(&mut connection, &work), ["Alpha", "Aardvark"]);
    assert_eq!(every, ["Aardvark", "Alpha", "Garden"]);
}

#[test]
fn a_folder_s_name_is_sealed_in_its_column() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    folder(&mut connection, &work, None, "Secret plans");

    let stored: String = folders::table
        .select(folders::name)
        .first(connection.db())
        .unwrap();

    assert!(!stored.contains("Secret"));
}

/// A folder is worth more than its swatch.
#[test]
fn a_colour_the_column_does_not_name_reads_as_blue() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    folder(&mut connection, &work, None, "First");
    let second = folder(&mut connection, &work, None, "Second");
    diesel::update(folders::table.find(&second))
        .set(folders::colour.eq("teal"))
        .execute(connection.db())
        .unwrap();

    let read = list(&mut connection, Some(&work)).unwrap();

    assert_eq!(read[1].colour, FolderColour::Blue);
}

#[test]
fn an_unreadable_creation_instant_is_answered_as_a_corrupt_row() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let id = folder(&mut connection, &work, None, "Perf");
    diesel::update(folders::table.find(&id))
        .set(folders::created_at.eq("yesterday"))
        .execute(connection.db())
        .unwrap();

    assert!(matches!(
        list(&mut connection, Some(&work)),
        Err(StorageError::CorruptRow { id: row, field: "createdAt" }) if row == id
    ));
}

/// Counted inside the space, sub-folders included.
#[test]
fn a_new_folder_takes_the_next_colour_of_its_space() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let mut colour = |space_id: &str, parent: Option<&str>, name: &str| {
        create(&mut connection, space_id, parent, name, t0()).unwrap()
    };

    let first = colour(&work, None, "A");
    let second = colour(&work, None, "B");
    let nested = colour(&work, Some(&first.id), "C");
    let elsewhere = colour(&home, None, "A");

    assert_eq!(
        [first.colour, second.colour, nested.colour, elsewhere.colour],
        [
            FolderColour::Blue,
            FolderColour::Amber,
            FolderColour::Purple,
            FolderColour::Blue
        ]
    );
}

#[test]
fn a_folder_is_made_only_in_a_space_that_exists() {
    let mut connection = open_in_memory().unwrap();

    assert!(matches!(
        create(&mut connection, "missing", None, "Perf", t0()),
        Err(StorageError::SpaceNotFound(id)) if id == "missing"
    ));
}

#[test]
fn a_folder_is_made_only_under_a_folder_of_its_own_space() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let garden = folder(&mut connection, &home, None, "Garden");

    for parent in [garden.as_str(), "missing"] {
        assert!(matches!(
            create(&mut connection, &work, Some(parent), "Perf", t0()),
            Err(StorageError::Invalid(refused)) if refused.field == "parentId"
        ));
    }
    assert!(names(&mut connection, &work).is_empty());
}

/// Two folders may each hold a "Perf", as two spaces may.
#[test]
fn a_name_is_unique_among_its_siblings_whatever_its_case() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let perf = folder(&mut connection, &work, None, "Perf");

    assert!(matches!(
        create(&mut connection, &work, None, "PERF", t0()),
        Err(StorageError::DuplicateFolderName(name)) if name == "PERF"
    ));
    assert!(create(&mut connection, &work, Some(&perf), "perf", t0()).is_ok());
    assert!(create(&mut connection, &home, None, "Perf", t0()).is_ok());
}

#[test]
fn a_folder_renamed_keeps_the_rest_and_may_correct_its_own_case() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let parent = folder(&mut connection, &work, None, "Parent");
    let made = create(&mut connection, &work, Some(&parent), "perf", t1()).unwrap();

    let renamed = rename(&mut connection, &made.id, "Perf").unwrap();

    assert_eq!(renamed.name, "Perf");
    assert_eq!(
        (renamed.colour, renamed.parent_id, renamed.created_at),
        (made.colour, made.parent_id, made.created_at)
    );
    assert_eq!(names(&mut connection, &work), ["Parent", "Perf"]);
}

#[test]
fn a_folder_is_not_renamed_after_a_sibling_nor_when_it_is_gone() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    folder(&mut connection, &work, None, "Perf");
    let other = folder(&mut connection, &work, None, "Other");

    assert!(matches!(
        rename(&mut connection, &other, "perf"),
        Err(StorageError::DuplicateFolderName(_))
    ));
    assert!(matches!(
        rename(&mut connection, "missing", "x"),
        Err(StorageError::FolderNotFound(id)) if id == "missing"
    ));
}

#[test]
fn a_folder_recoloured_answers_its_new_colour() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let id = folder(&mut connection, &work, None, "Perf");

    let recoloured = recolour(&mut connection, &id, FolderColour::Red).unwrap();

    assert_eq!(recoloured.colour, FolderColour::Red);
    assert_eq!(
        list(&mut connection, None).unwrap()[0].colour,
        FolderColour::Red
    );
    assert!(matches!(
        recolour(&mut connection, "missing", FolderColour::Red),
        Err(StorageError::FolderNotFound(_))
    ));
}

#[test]
fn a_folder_exists_and_belongs_only_to_its_own_space() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let id = folder(&mut connection, &work, None, "Perf");
    let db = connection.db();

    assert!(exists(db, &id).unwrap());
    assert!(!exists(db, "missing").unwrap());
    assert!(belongs_to(db, &id, &work).unwrap());
    assert!(!belongs_to(db, &id, &home).unwrap());
}

/// What a card's chip shows, its path said on hover.
#[test]
fn each_folder_is_named_with_its_colour_and_its_path_from_the_top() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let infra = folder(&mut connection, &work, None, "Infra");
    let perf = folder(&mut connection, &work, Some(&infra), "Perf");
    folder(&mut connection, &home, None, "Garden");

    let chips = by_id(&mut connection, Some(&work)).unwrap();

    assert_eq!(chips.len(), 2);
    let chip = &chips[&perf];
    assert_eq!(
        (chip.name.as_str(), chip.colour),
        ("Perf", FolderColour::Amber)
    );
    assert_eq!(chip.path, ["Infra", "Perf"]);
    assert_eq!(chips[&infra].path, ["Infra"]);
}

#[test]
fn a_space_s_tree_and_a_folder_s_subtree_are_read_from_the_store() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let perf = folder(&mut connection, &work, Some(&infra), "Perf");
    let docs = create(&mut connection, &work, None, "Docs", t1())
        .unwrap()
        .id;

    let tree = lineage(connection.db(), &work).unwrap();

    assert_eq!(tree.children(None), [infra.clone(), docs]);
    assert_eq!(subtree(connection.db(), &infra).unwrap(), [infra, perf]);
    assert!(matches!(
        subtree(connection.db(), "missing"),
        Err(StorageError::FolderNotFound(_))
    ));
}

#[test]
fn a_folder_s_contents_are_the_live_notes_under_it_and_its_sub_folders() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let perf = folder(&mut connection, &work, Some(&infra), "Perf");
    filed(&mut connection, &work, &infra);
    filed(&mut connection, &work, &perf);
    let trashed = filed(&mut connection, &work, &perf);
    trash(&mut connection, &trashed, t1()).unwrap();
    note_in(&mut connection, &work);

    assert_eq!(
        contents(&mut connection, &infra).unwrap(),
        FolderContents {
            notes: 2,
            folders: 1
        }
    );
    assert!(matches!(
        contents(&mut connection, "missing"),
        Err(StorageError::FolderNotFound(_))
    ));
}

/// Its sub-folders keep what they hold, and let go of their place on its board.
#[test]
fn a_folder_deleted_hands_its_notes_and_its_sub_folders_to_its_parent() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let perf = folder(&mut connection, &work, Some(&infra), "Perf");
    let deep = folder(&mut connection, &work, Some(&perf), "Deep");
    set_frame(connection.db(), &deep, flat_frame()).unwrap();
    let held = filed(&mut connection, &work, &perf);
    let deeper = filed(&mut connection, &work, &deep);

    let counted = delete(&mut connection, &perf, CARD, None).unwrap();

    assert_eq!(counted, 2);
    let mut left = names(&mut connection, &work);
    left.sort();
    assert_eq!(left, ["Deep", "Infra"]);
    assert_eq!(parent_of(&mut connection, &deep), Some(infra.clone()));
    assert_eq!(frame_of(connection.db(), &deep).unwrap(), None);
    assert_eq!(
        place_of(&mut connection, &held),
        (work.clone(), Some(infra))
    );
    assert_eq!(place_of(&mut connection, &deeper), (work, Some(deep)));
}

/// The user aimed at the folder, not at its notes.
#[test]
fn a_folder_deleted_at_the_top_leaves_its_notes_loose_undated_and_its_sub_folders_at_the_top() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let perf = folder(&mut connection, &work, None, "Perf");
    let below = folder(&mut connection, &work, Some(&perf), "Below");
    let id = filed(&mut connection, &work, &perf);

    delete(&mut connection, &perf, CARD, None).unwrap();

    let note = get(&mut connection, &id).unwrap();
    assert_eq!((note.folder_id, note.updated_at), (None, t0()));
    assert_eq!(parent_of(&mut connection, &below), None);
}

/// A place on the deleted folder's board means nothing on its parent's.
#[test]
fn a_folder_deleted_forgets_where_its_notes_sat() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let perf = folder(&mut connection, &work, None, "Perf");
    let id = filed(&mut connection, &work, &perf);
    set_position(connection.db(), &id, BoardPoint { x: 40, y: 40 }).unwrap();

    delete(&mut connection, &perf, CARD, None).unwrap();

    assert!(!positions(connection.db(), &work).unwrap().contains_key(&id));
}

/// They come back loose: the folder they were in is gone.
#[test]
fn a_folder_deleted_with_its_notes_trashes_everything_under_it() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let perf = folder(&mut connection, &work, Some(&infra), "Perf");
    filed(&mut connection, &work, &infra);
    filed(&mut connection, &work, &perf);
    let loose = note_in(&mut connection, &work).id;

    let counted = delete(&mut connection, &infra, CARD, Some(t1())).unwrap();

    assert_eq!(counted, 2);
    assert!(names(&mut connection, &work).is_empty());
    let trashed = list_trashed(&mut connection).unwrap();
    assert_eq!(trashed.len(), 2);
    assert!(
        trashed
            .iter()
            .all(|(note, at)| note.folder_id.is_none() && *at == t1())
    );
    assert!(get(&mut connection, &loose).is_ok());
}

#[test]
fn a_note_already_in_the_trash_keeps_its_date_when_its_folder_goes() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let perf = folder(&mut connection, &work, None, "Perf");
    let earlier = filed(&mut connection, &work, &perf);
    trash(&mut connection, &earlier, t0()).unwrap();

    let counted = delete(&mut connection, &perf, CARD, Some(t1())).unwrap();

    assert_eq!(counted, 0);
    assert_eq!(list_trashed(&mut connection).unwrap()[0].1, t0());
}

#[test]
fn deleting_a_folder_that_is_not_there_fails_by_name() {
    let mut connection = open_in_memory().unwrap();

    assert!(matches!(
        delete(&mut connection, "missing", CARD, None),
        Err(StorageError::FolderNotFound(id)) if id == "missing"
    ));
}

/// The parent now shows the notes, and so does every zone above it.
#[test]
fn a_deletion_opens_the_zones_that_now_show_its_notes_tall_enough() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let top = folder(&mut connection, &work, None, "Top");
    let middle = folder(&mut connection, &work, Some(&top), "Middle");
    let doomed = folder(&mut connection, &work, Some(&middle), "Doomed");
    for zone in [&top, &middle] {
        set_frame(connection.db(), zone, flat_frame()).unwrap();
    }
    for _ in 0..3 {
        filed(&mut connection, &work, &doomed);
    }

    delete(&mut connection, &doomed, CARD, None).unwrap();

    assert_eq!(height_of(&mut connection, &top), tall_enough(3, true));
    assert_eq!(height_of(&mut connection, &middle), tall_enough(3, false));
}

#[test]
fn filing_answers_where_each_note_was_and_leaves_out_one_already_there() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let docs = folder(&mut connection, &work, None, "Docs");
    let loose = note_in(&mut connection, &work).id;
    let in_docs = filed(&mut connection, &work, &docs);
    let there = filed(&mut connection, &work, &infra);
    let ids = [loose.clone(), in_docs.clone(), there.clone()];

    let filings = file_many(&mut connection, &ids, Some(&infra), CARD).unwrap();

    assert_eq!(
        sorted(filings),
        sorted(vec![filing(&loose, None), filing(&in_docs, Some(&docs))])
    );
    for id in &ids {
        assert_eq!(
            place_of(&mut connection, id).1.as_deref(),
            Some(infra.as_str())
        );
    }
}

#[test]
fn filing_into_no_folder_takes_notes_out_of_theirs() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let id = filed(&mut connection, &work, &infra);

    let filings = file_many(&mut connection, std::slice::from_ref(&id), None, CARD).unwrap();

    assert_eq!(filings, [filing(&id, Some(&infra))]);
    assert_eq!(place_of(&mut connection, &id).1, None);
}

/// A chip of another space would point where the switcher cannot reach.
#[test]
fn only_live_notes_of_the_folder_s_own_space_are_filed() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let infra = folder(&mut connection, &work, None, "Infra");
    let elsewhere = note_in(&mut connection, &home).id;
    let trashed = note_in(&mut connection, &work).id;
    trash(&mut connection, &trashed, t1()).unwrap();

    let ids = [elsewhere.clone(), trashed];
    let filings = file_many(&mut connection, &ids, Some(&infra), CARD).unwrap();

    assert!(filings.is_empty());
    assert_eq!(place_of(&mut connection, &elsewhere), (home, None));
    assert_eq!(list_trashed(&mut connection).unwrap()[0].0.folder_id, None);
}

#[test]
fn filing_into_a_folder_that_is_not_there_fails_by_name_unless_nothing_is_filed() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let id = note_in(&mut connection, &work).id;

    assert!(matches!(
        file_many(&mut connection, &[id], Some("missing"), CARD),
        Err(StorageError::FolderNotFound(_))
    ));
    assert_eq!(
        file_many(&mut connection, &[], Some("missing"), CARD).unwrap(),
        []
    );
}

/// A filed card flows in its zone: the place it had loose is let go.
#[test]
fn filing_forgets_where_a_note_sat_and_leaves_its_instant_alone() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let id = note_in(&mut connection, &work).id;
    set_position(connection.db(), &id, BoardPoint { x: 40, y: 40 }).unwrap();

    file_many(
        &mut connection,
        std::slice::from_ref(&id),
        Some(&infra),
        CARD,
    )
    .unwrap();

    assert!(!positions(connection.db(), &work).unwrap().contains_key(&id));
    assert_eq!(get(&mut connection, &id).unwrap().updated_at, t0());
}

/// The gesture that filled the zone is the one that makes room in it.
#[test]
fn filing_opens_the_folder_s_zone_and_its_ancestors_tall_enough() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let perf = folder(&mut connection, &work, Some(&infra), "Perf");
    for zone in [&infra, &perf] {
        set_frame(connection.db(), zone, flat_frame()).unwrap();
    }
    let ids: Vec<String> = (0..3).map(|_| note_in(&mut connection, &work).id).collect();

    file_many(&mut connection, &ids, Some(&perf), CARD).unwrap();

    assert_eq!(height_of(&mut connection, &perf), tall_enough(3, false));
    assert_eq!(height_of(&mut connection, &infra), tall_enough(3, true));
}

/// From any space: a move is not a filing.
#[test]
fn notes_moved_into_a_folder_join_its_space_and_answer_where_they_were() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let garden = folder(&mut connection, &home, None, "Garden");
    let infra = folder(&mut connection, &work, None, "Infra");
    let loose = note_in(&mut connection, &work).id;
    let in_infra = filed(&mut connection, &work, &infra);
    let there = filed(&mut connection, &home, &garden);
    let trashed = note_in(&mut connection, &work).id;
    trash(&mut connection, &trashed, t1()).unwrap();
    let ids = [loose.clone(), in_infra.clone(), there, trashed];

    let mut moved = move_into(&mut connection, &ids, &garden, CARD).unwrap();
    moved.sort_by(|left, right| left.note_id.cmp(&right.note_id));

    let was: Vec<(&str, &str, Option<&str>)> = moved
        .iter()
        .map(|one| {
            (
                one.note_id.as_str(),
                one.space_id.as_str(),
                one.folder_id.as_deref(),
            )
        })
        .collect();
    let mut expected = vec![
        (loose.as_str(), work.as_str(), None),
        (in_infra.as_str(), work.as_str(), Some(infra.as_str())),
    ];
    expected.sort_unstable();
    assert_eq!(was, expected);
    for id in [&loose, &in_infra] {
        assert_eq!(
            place_of(&mut connection, id),
            (home.clone(), Some(garden.clone()))
        );
    }
    assert_eq!(list_trashed(&mut connection).unwrap()[0].0.space_id, work);
}

#[test]
fn moving_into_a_folder_that_is_not_there_fails_by_name_unless_nothing_moves() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let id = note_in(&mut connection, &work).id;

    assert!(matches!(
        move_into(&mut connection, &[id], "missing", CARD),
        Err(StorageError::FolderNotFound(_))
    ));
    assert!(
        move_into(&mut connection, &[], "missing", CARD)
            .unwrap()
            .is_empty()
    );
}

/// Undoing is not editing: the instant stays.
#[test]
fn a_filing_undone_puts_each_note_back_where_it_was() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let docs = folder(&mut connection, &work, None, "Docs");
    let loose = note_in(&mut connection, &work).id;
    let in_docs = filed(&mut connection, &work, &docs);
    let ids = [loose.clone(), in_docs.clone()];
    let filings = file_many(&mut connection, &ids, Some(&infra), CARD).unwrap();

    let restored = restore_filings(&mut connection, &filings, CARD).unwrap();

    assert_eq!(restored, 2);
    assert_eq!(place_of(&mut connection, &loose).1, None);
    assert_eq!(place_of(&mut connection, &in_docs).1, Some(docs));
    assert_eq!(get(&mut connection, &in_docs).unwrap().updated_at, t0());
}

/// A folder deleted since is not an error: the other notes go back, that one stays where it is.
#[test]
fn an_undo_leaves_a_note_whose_folder_went_since_where_it_is() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let gone = folder(&mut connection, &work, None, "Gone");
    let docs = folder(&mut connection, &work, None, "Docs");
    let from_gone = filed(&mut connection, &work, &gone);
    let from_docs = filed(&mut connection, &work, &docs);
    let ids = [from_gone.clone(), from_docs.clone()];
    let filings = file_many(&mut connection, &ids, Some(&infra), CARD).unwrap();
    delete(&mut connection, &gone, CARD, None).unwrap();

    let restored = restore_filings(&mut connection, &filings, CARD).unwrap();

    assert_eq!(restored, 1);
    assert_eq!(place_of(&mut connection, &from_gone).1, Some(infra));
    assert_eq!(place_of(&mut connection, &from_docs).1, Some(docs));
}

/// A note trashed since is left in the trash, out of any folder.
#[test]
fn an_undo_leaves_a_note_trashed_since_where_it_is() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let trashed = note_in(&mut connection, &work).id;
    trash(&mut connection, &trashed, t1()).unwrap();

    let filings = [filing(&trashed, Some(&infra))];
    let restored = restore_filings(&mut connection, &filings, CARD).unwrap();

    assert_eq!(restored, 0);
    assert_eq!(list_trashed(&mut connection).unwrap()[0].0.folder_id, None);
    assert_eq!(restore_filings(&mut connection, &[], CARD).unwrap(), 0);
}

/// Putting notes back may fill a zone past its height.
#[test]
fn an_undo_opens_the_zones_it_files_back_into_tall_enough() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let ids: Vec<String> = (0..3)
        .map(|_| filed(&mut connection, &work, &infra))
        .collect();
    let filings = file_many(&mut connection, &ids, None, CARD).unwrap();
    set_frame(connection.db(), &infra, flat_frame()).unwrap();

    restore_filings(&mut connection, &filings, CARD).unwrap();

    assert_eq!(height_of(&mut connection, &infra), tall_enough(3, false));
}
