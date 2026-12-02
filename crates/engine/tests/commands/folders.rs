use chrono::Utc;
use engine::Engine;
use engine::error::ErrorCode;
use engine::folders::board::{
    BoardFrame, BoardQuery, BoardScope, BoardView, PreviewLines, ZonePlacement,
};
use engine::folders::model::{FolderColour, FolderContents, FolderDraft};
use engine::folders::{
    arrange_board, board_view, count_folder_contents, create_folder, delete_folder, file_notes,
    file_notes_back, list_folders, move_folder, move_folder_back, move_notes_into, recolour_folder,
    rename_folder, save_board_layout,
};
use engine::notes::model::{HeldNotes, NoteDraft};
use engine::notes::view::{Grouping, NoteFilter, NoteOrder, NotesQuery, NotesView};
use engine::notes::{
    create_note, get_note, list_trash, move_notes_back, query_notes, restore_notes,
};

use super::common::snippet;
use super::{Session, code};

const LINES: PreviewLines = PreviewLines::Four;

fn draft(space_id: &str, parent_id: Option<&String>, name: &str) -> FolderDraft {
    FolderDraft {
        space_id: space_id.to_string(),
        name: name.to_string(),
        parent_id: parent_id.cloned(),
    }
}

fn board_query(space_id: &str, root_id: Option<&String>) -> BoardQuery {
    BoardQuery {
        space_id: space_id.to_string(),
        root_id: root_id.cloned(),
        search: String::new(),
        filter: NoteFilter::All,
        tags: Vec::new(),
        languages: Vec::new(),
        kinds: Vec::new(),
        priorities: Vec::new(),
        now: Utc::now(),
        tz_offset_minutes: 0,
        preview_lines: LINES,
    }
}

fn list_query(space_id: &str, folder_id: Option<&String>) -> NotesQuery {
    NotesQuery {
        space_id: Some(space_id.to_string()),
        folder_id: folder_id.cloned(),
        search: String::new(),
        filter: NoteFilter::All,
        tags: Vec::new(),
        languages: Vec::new(),
        kinds: Vec::new(),
        priorities: Vec::new(),
        order: NoteOrder::default(),
        grouping: Grouping::default(),
        ranked: false,
        now: Utc::now(),
        tz_offset_minutes: 0,
        pinned_first: true,
    }
}

impl Session {
    fn folder(&self, space_id: &str, parent_id: Option<&String>, name: &str) -> String {
        let draft = draft(space_id, parent_id, name);
        self.call(|e| create_folder(e, &draft)).unwrap().id
    }

    fn note(&self, space_id: &str, folder_id: Option<&String>) -> String {
        let draft = NoteDraft {
            folder_id: folder_id.cloned(),
            ..snippet(space_id)
        };
        self.call(|e| create_note(e, draft)).unwrap().note.id
    }

    /// A note's space and folder, as the library has them.
    fn place(&self, id: &str) -> (String, Option<String>) {
        let note = self.call(|e| get_note(e, id)).unwrap();
        (note.note.space_id, note.note.folder_id)
    }

    fn board(&self, space_id: &str, root_id: Option<&String>) -> BoardView {
        let query = board_query(space_id, root_id);
        self.call(|e| board_view(e, &query)).unwrap()
    }

    fn list(&self, space_id: &str, folder_id: Option<&String>) -> NotesView {
        let query = list_query(space_id, folder_id);
        self.call(|e| query_notes(e, &query)).unwrap()
    }

    /// The index read whole, so a write that forgets to say what it changed leaves it stale.
    fn fill_index(&self) {
        self.wait(engine::index::fill);
    }

    fn index_holds(&self) {
        assert_eq!(self.call(Engine::index_matches_library), Ok(()));
    }
}

#[test]
fn nothing_answers_before_a_library_is_open() {
    let session = Session::locked();
    let work = "s".to_string();
    let named = draft(&work, None, "Infra");
    let ids = ["n".to_string()];
    let query = board_query(&work, None);

    let codes = [
        code(session.call(|e| list_folders(e, None))),
        code(session.call(|e| create_folder(e, &named))),
        code(session.call(|e| rename_folder(e, "f", "Ops"))),
        code(session.call(|e| recolour_folder(e, "f", FolderColour::Red))),
        code(session.call(|e| move_folder(e, "f", (&work, None)))),
        code(session.call(|e| count_folder_contents(e, "f"))),
        code(session.call(|e| delete_folder(e, "f", LINES, HeldNotes::Keep))),
        code(session.call(|e| file_notes(e, &ids, None, LINES))),
        code(session.call(|e| move_notes_into(e, &ids, "f", LINES))),
        code(session.call(|e| file_notes_back(e, &[], LINES))),
        code(session.call(|e| board_view(e, &query))),
        code(session.call(|e| save_board_layout(e, None, &[], &[]))),
        code(session.call(|e| arrange_board(e, &work, None, BoardScope::Everything, LINES))),
    ];

    assert!(
        codes.iter().all(|found| *found == ErrorCode::Locked),
        "{codes:?}"
    );
}

/// Checked before the lock: a name with nothing readable never reaches it.
#[test]
fn a_folder_name_with_nothing_readable_is_refused_as_input_first() {
    let session = Session::locked();

    assert_eq!(
        code(session.call(|e| create_folder(e, &draft("s", None, "  ")))),
        ErrorCode::InvalidInput
    );
    assert_eq!(
        code(session.call(|e| rename_folder(e, "f", "\t"))),
        ErrorCode::InvalidInput
    );
}

#[test]
fn a_folder_is_created_and_renamed_trimmed_and_recoloured() {
    let session = Session::open();
    let work = session.space("Work");
    let id = session.folder(&work, None, "  Infra ");

    let renamed = session.call(|e| rename_folder(e, &id, " Ops ")).unwrap();
    let recoloured = session
        .call(|e| recolour_folder(e, &id, FolderColour::Red))
        .unwrap();

    assert_eq!(renamed.name, "Ops");
    assert_eq!(recoloured.colour, FolderColour::Red);
    let listed = session.call(|e| list_folders(e, Some(&work))).unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|folder| (folder.name.as_str(), folder.colour))
            .collect::<Vec<_>>(),
        [("Ops", FolderColour::Red)]
    );
}

#[test]
fn what_cannot_be_done_is_answered_by_its_code() {
    let session = Session::open();
    let work = session.space("Work");
    let home = session.space("Home");
    let garden = session.folder(&home, None, "Garden");
    session.folder(&work, None, "Infra");
    let note = [session.note(&work, None)];

    let cases = [
        (
            code(session.call(|e| create_folder(e, &draft("missing", None, "Infra")))),
            ErrorCode::SpaceNotFound,
        ),
        (
            code(session.call(|e| create_folder(e, &draft(&work, None, "infra")))),
            ErrorCode::DuplicateFolderName,
        ),
        (
            code(session.call(|e| create_folder(e, &draft(&work, Some(&garden), "Perf")))),
            ErrorCode::InvalidInput,
        ),
        (
            code(session.call(|e| rename_folder(e, "missing", "Ops"))),
            ErrorCode::FolderNotFound,
        ),
        (
            code(session.call(|e| recolour_folder(e, "missing", FolderColour::Red))),
            ErrorCode::FolderNotFound,
        ),
        (
            code(session.call(|e| count_folder_contents(e, "missing"))),
            ErrorCode::FolderNotFound,
        ),
        (
            code(session.call(|e| delete_folder(e, "missing", LINES, HeldNotes::Keep))),
            ErrorCode::FolderNotFound,
        ),
        (
            code(session.call(|e| file_notes(e, &note, Some(&"missing".to_string()), LINES))),
            ErrorCode::FolderNotFound,
        ),
        (
            code(session.call(|e| move_notes_into(e, &note, "missing", LINES))),
            ErrorCode::FolderNotFound,
        ),
        (
            code(session.call(|e| {
                let gone = [ZonePlacement {
                    folder_id: "missing".to_string(),
                    frame: BoardFrame {
                        x: 0,
                        y: 0,
                        width: 600,
                        height: 400,
                    },
                }];
                save_board_layout(e, None, &gone, &[])
            })),
            ErrorCode::FolderNotFound,
        ),
    ];

    for (index, (found, expected)) in cases.into_iter().enumerate() {
        assert_eq!(found, expected, "case {index}");
    }
}

/// Its sub-tree and every note filed in it go along, in the index too; the undo brings them back.
#[test]
fn a_folder_moved_to_another_space_takes_its_notes_and_comes_back_with_them() {
    let session = Session::open();
    let work = session.space("Work");
    let home = session.space("Home");
    let infra = session.folder(&work, None, "Infra");
    let perf = session.folder(&work, Some(&infra), "Perf");
    let id = session.note(&work, Some(&perf));
    session.fill_index();

    let was = session
        .call(|e| move_folder(e, &infra, (&home, None)))
        .unwrap();

    assert_eq!(was.notes, std::slice::from_ref(&id));
    assert_eq!(session.place(&id), (home, Some(perf.clone())));
    session.index_holds();
    assert!(session.call(|e| move_folder_back(e, &was)).unwrap());
    assert_eq!(session.place(&id), (work, Some(perf)));
    session.index_holds();
}

#[test]
fn a_folder_moved_under_another_lands_there_with_what_it_holds() {
    let session = Session::open();
    let work = session.space("Work");
    let docs = session.folder(&work, None, "Docs");
    let infra = session.folder(&work, None, "Infra");
    let perf = session.folder(&work, Some(&infra), "Perf");

    session
        .call(|e| move_folder(e, &infra, (&work, Some(&docs))))
        .unwrap();

    let parents: Vec<(String, Option<String>)> = session
        .call(|e| list_folders(e, Some(&work)))
        .unwrap()
        .into_iter()
        .map(|folder| (folder.id, folder.parent_id))
        .collect();
    assert!(parents.contains(&(infra.clone(), Some(docs))));
    assert!(parents.contains(&(perf, Some(infra))));
}

/// Its old parent gone, it stays where it is: `false`, and no error.
#[test]
fn a_move_whose_old_parent_is_gone_is_not_undone() {
    let session = Session::open();
    let work = session.space("Work");
    let docs = session.folder(&work, None, "Docs");
    let infra = session.folder(&work, Some(&docs), "Infra");
    let was = session
        .call(|e| move_folder(e, &infra, (&work, None)))
        .unwrap();
    session
        .call(|e| delete_folder(e, &docs, LINES, HeldNotes::Keep))
        .unwrap();

    assert!(!session.call(|e| move_folder_back(e, &was)).unwrap());
}

#[test]
fn a_folder_counts_the_live_notes_under_it_and_its_sub_folders() {
    let session = Session::open();
    let work = session.space("Work");
    let infra = session.folder(&work, None, "Infra");
    let perf = session.folder(&work, Some(&infra), "Perf");
    session.note(&work, Some(&infra));
    session.note(&work, Some(&perf));

    assert_eq!(
        session.call(|e| count_folder_contents(e, &infra)).unwrap(),
        FolderContents {
            notes: 2,
            folders: 1
        }
    );
}

/// Kept, its notes go to its parent; the index follows.
#[test]
fn a_folder_deleted_keeping_its_notes_hands_them_to_its_parent() {
    let session = Session::open();
    let work = session.space("Work");
    let infra = session.folder(&work, None, "Infra");
    let perf = session.folder(&work, Some(&infra), "Perf");
    let id = session.note(&work, Some(&perf));
    session.fill_index();

    let held = session
        .call(|e| delete_folder(e, &perf, LINES, HeldNotes::Keep))
        .unwrap();

    assert_eq!(held, 1);
    assert_eq!(session.place(&id), (work, Some(infra)));
    session.index_holds();
}

/// Nothing is erased: trashed, its notes come back loose in the space.
#[test]
fn a_folder_deleted_with_its_notes_sends_them_to_the_trash_to_come_back_loose() {
    let session = Session::open();
    let work = session.space("Work");
    let infra = session.folder(&work, None, "Infra");
    let id = session.note(&work, Some(&infra));
    session.fill_index();

    let held = session
        .call(|e| delete_folder(e, &infra, LINES, HeldNotes::Trash))
        .unwrap();

    assert_eq!(held, 1);
    assert_eq!(session.call(|e| list_trash(e, "")).unwrap().len(), 1);
    session.index_holds();
    session
        .call(|e| restore_notes(e, std::slice::from_ref(&id)))
        .unwrap();
    assert_eq!(session.place(&id), (work, None));
}

#[test]
fn a_filing_answers_where_each_note_was_and_its_undo_puts_them_back() {
    let session = Session::open();
    let work = session.space("Work");
    let infra = session.folder(&work, None, "Infra");
    let ids = [session.note(&work, None), session.note(&work, None)];
    session.fill_index();

    let filings = session
        .call(|e| file_notes(e, &ids, Some(&infra), LINES))
        .unwrap();

    assert_eq!(filings.len(), 2);
    assert!(
        ids.iter()
            .all(|id| session.place(id).1.as_ref() == Some(&infra))
    );
    session.index_holds();
    let undone = session
        .call(|e| file_notes_back(e, &filings, LINES))
        .unwrap();
    assert_eq!(undone, 2);
    assert!(ids.iter().all(|id| session.place(id).1.is_none()));
    session.index_holds();
}

/// From any space, each answered where it was; one already there is left out. The notes' own
/// move back undoes it.
#[test]
fn notes_moved_into_a_folder_join_its_space_until_the_move_is_undone() {
    let session = Session::open();
    let home = session.space("Home");
    let work = session.space("Work");
    let scripts = session.folder(&home, None, "Scripts");
    let runbooks = session.folder(&work, None, "Runbooks");
    let filed = session.note(&home, Some(&scripts));
    let loose = session.note(&work, None);
    let ids = [filed.clone(), loose.clone()];
    session.fill_index();

    let placements = session
        .call(|e| move_notes_into(e, &ids, &runbooks, LINES))
        .unwrap();

    assert_eq!(placements.len(), 2);
    for id in &ids {
        assert_eq!(session.place(id), (work.clone(), Some(runbooks.clone())));
    }
    let again = session.call(|e| move_notes_into(e, &ids, &runbooks, LINES));
    assert!(again.unwrap().is_empty());
    session.index_holds();
    session.call(|e| move_notes_back(e, &placements)).unwrap();
    assert_eq!(session.place(&filed), (home, Some(scripts)));
    assert_eq!(session.place(&loose), (work, None));
    session.index_holds();
}

/// The zone says where a card is; only a card from below it names its folder, by its path.
#[test]
fn the_board_draws_the_zones_and_names_a_card_s_folder_only_from_below() {
    let session = Session::open();
    let work = session.space("Work");
    let infra = session.folder(&work, None, "Infra");
    let perf = session.folder(&work, Some(&infra), "Perf");
    let own = session.note(&work, Some(&infra));
    let deeper = session.note(&work, Some(&perf));
    session.note(&work, None);

    let board = session.board(&work, None);

    let chip = |id: &str| {
        let entry = board.zones[0]
            .notes
            .iter()
            .find(|entry| entry.note.note.id == id);
        entry.and_then(|entry| entry.note.folder.clone())
    };
    assert_eq!(board.zones.len(), 1);
    assert!(chip(&own).is_none());
    assert_eq!(chip(&deeper).unwrap().path, ["Infra", "Perf"]);
    assert_eq!(board.loose.len(), 1);
    assert!(board.loose[0].note.folder.is_none());
}

/// The list inside an opened folder follows the same rule as its zone.
#[test]
fn an_opened_folder_s_list_names_only_the_folders_below_it() {
    let session = Session::open();
    let work = session.space("Work");
    let infra = session.folder(&work, None, "Infra");
    let perf = session.folder(&work, Some(&infra), "Perf");
    session.note(&work, Some(&infra));
    session.note(&work, Some(&perf));

    let view = session.list(&work, Some(&infra));

    let chips: Vec<Option<String>> = view
        .cards()
        .map(|card| {
            view.display(card)
                .folder
                .as_ref()
                .map(|chip| chip.name.clone())
        })
        .collect();
    assert_eq!(chips.len(), 2);
    assert!(chips.contains(&None) && chips.contains(&Some("Perf".to_string())));
}

/// A sheet's `aujourd'hui` is the local day on the board as in the list: at 00:30 at UTC+2,
/// both read the same date.
#[test]
fn the_board_reads_today_as_the_list_does() {
    let session = Session::open();
    let work = session.space("Work");
    let sheet = NoteDraft {
        kind: engine::notes::kind::NoteKind::Calc,
        content: "jour = aujourd'hui".to_string(),
        ..snippet(&work)
    };
    session.call(|e| create_note(e, sheet)).unwrap();
    let now = chrono::DateTime::parse_from_rfc3339("2026-07-25T22:30:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let in_list = NotesQuery {
        now,
        tz_offset_minutes: -120,
        ..list_query(&work, None)
    };
    let on_board = BoardQuery {
        now,
        tz_offset_minutes: -120,
        ..board_query(&work, None)
    };

    let listed = session.call(|e| query_notes(e, &in_list)).unwrap();
    let board = session.call(|e| board_view(e, &on_board)).unwrap();

    let card = listed.display(listed.cards().next().unwrap());
    assert_eq!(board.loose[0].note.calc, card.calc);
}

/// A read that writes, once: the first layout is what the next read hands back.
#[test]
fn the_board_s_first_layout_is_kept_for_the_next_read() {
    let session = Session::open();
    let work = session.space("Work");
    session.folder(&work, None, "Infra");
    session.note(&work, None);

    let first = session.board(&work, None);
    let again = session.board(&work, None);

    assert_eq!(first.zones[0].frame, again.zones[0].frame);
    assert_eq!(first.loose[0].position, again.loose[0].position);
}

/// The undo of a tidy-up is a save of the layout it answered.
#[test]
fn a_tidy_up_answers_the_layout_it_replaced_and_saving_that_puts_the_board_back() {
    let session = Session::open();
    let work = session.space("Work");
    let infra = session.folder(&work, None, "Infra");
    let by_hand = BoardFrame {
        x: 2_000,
        y: 2_000,
        width: 900,
        height: 900,
    };
    let zones = [ZonePlacement {
        folder_id: infra.clone(),
        frame: by_hand,
    }];
    session
        .call(|e| save_board_layout(e, None, &zones, &[]))
        .unwrap();

    let done = session
        .call(|e| arrange_board(e, &work, None, BoardScope::Everything, LINES))
        .unwrap();

    assert_eq!(done.moved, 1);
    assert_ne!(session.board(&work, None).zones[0].frame, by_hand);
    let previous = done.previous;
    session
        .call(|e| save_board_layout(e, None, &previous.zones, &previous.cards))
        .unwrap();
    assert_eq!(session.board(&work, None).zones[0].frame, by_hand);
}
