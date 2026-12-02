use super::*;

use engine::error::StorageError;
use engine::folders::model::{FolderMove, MAX_DEPTH};
use engine::folders::store::board::{frame_of, set_frame};
use engine::folders::store::{delete, move_back, move_to};
use engine::notes::store::trash::{list_trashed, trash};

/// f1 ─ f2 ─ … under the top of `space_id`, `levels` deep; the deepest is answered.
fn chain(connection: &mut Library, space_id: &str, levels: usize) -> String {
    let mut parent: Option<String> = None;
    for level in 1..=levels {
        let name = format!("f{level}");
        parent = Some(folder(connection, space_id, parent.as_deref(), &name));
    }
    parent.unwrap()
}

fn refused_as_parent(answer: Result<FolderMove, StorageError>) -> bool {
    matches!(answer, Err(StorageError::Invalid(refused)) if refused.field == "parentId")
}

#[test]
fn a_folder_moved_under_another_takes_what_it_holds_and_lets_go_of_its_frame() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    let perf = folder(&mut connection, &work, Some(&infra), "Perf");
    let docs = folder(&mut connection, &work, None, "Docs");
    set_frame(connection.db(), &infra, flat_frame()).unwrap();
    let held = filed(&mut connection, &work, &infra);

    let was = move_to(&mut connection, &infra, (&work, Some(&docs))).unwrap();

    assert_eq!(
        was,
        FolderMove {
            folder_id: infra.clone(),
            space_id: work.clone(),
            parent_id: None,
            frame: Some(flat_frame()),
            notes: Vec::new(),
        }
    );
    assert_eq!(parent_of(&mut connection, &infra), Some(docs));
    assert_eq!(parent_of(&mut connection, &perf), Some(infra.clone()));
    assert_eq!(frame_of(connection.db(), &infra).unwrap(), None);
    assert_eq!(place_of(&mut connection, &held), (work, Some(infra)));
}

#[test]
fn a_folder_moved_where_it_already_is_keeps_its_frame() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let infra = folder(&mut connection, &work, None, "Infra");
    set_frame(connection.db(), &infra, flat_frame()).unwrap();

    let was = move_to(&mut connection, &infra, (&work, None)).unwrap();

    assert_eq!(was.frame, Some(flat_frame()));
    assert_eq!(
        frame_of(connection.db(), &infra).unwrap(),
        Some(flat_frame())
    );
}

#[test]
fn a_folder_never_moves_into_itself_what_it_holds_or_a_folder_of_another_space() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let infra = folder(&mut connection, &work, None, "Infra");
    let perf = folder(&mut connection, &work, Some(&infra), "Perf");
    let garden = folder(&mut connection, &home, None, "Garden");

    for into in [&infra, &perf, &garden] {
        assert!(refused_as_parent(move_to(
            &mut connection,
            &infra,
            (&work, Some(into))
        )));
    }
    assert_eq!(parent_of(&mut connection, &infra), None);
}

#[test]
fn a_folder_moves_only_where_its_name_is_free_among_its_new_siblings() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let docs = folder(&mut connection, &work, None, "Docs");
    folder(&mut connection, &work, Some(&docs), "Perf");
    let perf = folder(&mut connection, &work, None, "PERF");

    assert!(matches!(
        move_to(&mut connection, &perf, (&work, Some(&docs))),
        Err(StorageError::DuplicateFolderName(_))
    ));
    assert_eq!(parent_of(&mut connection, &perf), None);
}

/// What it holds moves with it, and counts.
#[test]
fn a_folder_moves_only_where_its_deepest_sub_folder_stays_within_the_limit() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let deepest = chain(&mut connection, &work, MAX_DEPTH - 1);
    let moving = folder(&mut connection, &work, None, "Moving");
    folder(&mut connection, &work, Some(&moving), "Below");

    assert!(refused_as_parent(move_to(
        &mut connection,
        &moving,
        (&work, Some(&deepest))
    )));
    let above = parent_of(&mut connection, &deepest).unwrap();
    assert!(move_to(&mut connection, &moving, (&work, Some(&above))).is_ok());
}

/// Trashed notes go too: a restore must not bring one back into a space its folder left.
#[test]
fn a_folder_moved_to_another_space_takes_its_sub_folders_and_every_note_filed_in_them() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let infra = folder(&mut connection, &work, None, "Infra");
    let perf = folder(&mut connection, &work, Some(&infra), "Perf");
    let in_infra = filed(&mut connection, &work, &infra);
    let in_perf = filed(&mut connection, &work, &perf);
    let trashed = filed(&mut connection, &work, &perf);
    trash(&mut connection, &trashed, t1()).unwrap();
    let loose = note_in(&mut connection, &work).id;

    let was = move_to(&mut connection, &infra, (&home, None)).unwrap();

    let mut went = was.notes;
    went.sort();
    let mut expected = vec![in_infra.clone(), in_perf.clone(), trashed];
    expected.sort();
    assert_eq!(went, expected);
    let mut moved = names(&mut connection, &home);
    moved.sort();
    assert_eq!(moved, ["Infra", "Perf"]);
    assert_eq!(
        place_of(&mut connection, &in_perf),
        (home.clone(), Some(perf))
    );
    assert_eq!(list_trashed(&mut connection).unwrap()[0].0.space_id, home);
    assert_eq!(place_of(&mut connection, &loose), (work, None));
    assert_eq!(get(&mut connection, &in_infra).unwrap().updated_at, t0());
}

#[test]
fn a_folder_lands_in_another_space_only_under_its_folders_with_room_for_its_levels() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let infra = folder(&mut connection, &work, None, "Infra");
    folder(&mut connection, &work, Some(&infra), "Perf");
    let docs = folder(&mut connection, &work, None, "Docs");
    let deepest = chain(&mut connection, &home, MAX_DEPTH - 1);

    assert!(refused_as_parent(move_to(
        &mut connection,
        &infra,
        (&home, Some(&docs))
    )));
    assert!(refused_as_parent(move_to(
        &mut connection,
        &infra,
        (&home, Some(&deepest))
    )));
    assert_eq!(names(&mut connection, &work).len(), 3);
}

#[test]
fn a_move_undone_puts_the_folder_back_under_its_parent_in_its_frame() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let docs = folder(&mut connection, &work, None, "Docs");
    let infra = folder(&mut connection, &work, Some(&docs), "Infra");
    set_frame(connection.db(), &infra, flat_frame()).unwrap();
    let was = move_to(&mut connection, &infra, (&work, None)).unwrap();

    let went = move_back(&mut connection, &was).unwrap();

    assert_eq!(went, Some(Vec::new()));
    assert_eq!(parent_of(&mut connection, &infra), Some(docs));
    assert_eq!(
        frame_of(connection.db(), &infra).unwrap(),
        Some(flat_frame())
    );
}

#[test]
fn a_move_to_another_space_undone_brings_the_folder_s_notes_back() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let infra = folder(&mut connection, &work, None, "Infra");
    let id = filed(&mut connection, &work, &infra);
    let was = move_to(&mut connection, &infra, (&home, None)).unwrap();

    let went = move_back(&mut connection, &was).unwrap();

    assert_eq!(went, Some(vec![id.clone()]));
    assert_eq!(names(&mut connection, &work), ["Infra"]);
    assert_eq!(place_of(&mut connection, &id), (work, Some(infra)));
}

/// The undo answers `None` and moves nothing when the place it left cannot take it back.
#[test]
fn a_move_is_not_undone_into_a_parent_gone_since() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let docs = folder(&mut connection, &work, None, "Docs");
    let infra = folder(&mut connection, &work, Some(&docs), "Infra");
    let was = move_to(&mut connection, &infra, (&work, None)).unwrap();
    delete(&mut connection, &docs, CARD, None).unwrap();

    assert_eq!(move_back(&mut connection, &was).unwrap(), None);
    assert_eq!(parent_of(&mut connection, &infra), None);
}

#[test]
fn a_move_is_not_undone_into_a_parent_that_now_lies_under_the_folder() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let docs = folder(&mut connection, &work, None, "Docs");
    let infra = folder(&mut connection, &work, Some(&docs), "Infra");
    let was = move_to(&mut connection, &infra, (&work, None)).unwrap();
    move_to(&mut connection, &docs, (&work, Some(&infra))).unwrap();

    assert_eq!(move_back(&mut connection, &was).unwrap(), None);
    assert_eq!(parent_of(&mut connection, &infra), None);
}

#[test]
fn a_move_is_not_undone_where_its_name_is_now_taken() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let docs = folder(&mut connection, &work, None, "Docs");
    let infra = folder(&mut connection, &work, None, "Infra");
    let was = move_to(&mut connection, &infra, (&work, Some(&docs))).unwrap();
    folder(&mut connection, &work, None, "infra");

    assert_eq!(move_back(&mut connection, &was).unwrap(), None);
    assert_eq!(parent_of(&mut connection, &infra), Some(docs));
}

#[test]
fn moving_or_putting_back_a_folder_that_is_not_there_fails_by_name() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let gone = FolderMove {
        folder_id: "missing".to_string(),
        space_id: work.clone(),
        parent_id: None,
        frame: None,
        notes: Vec::new(),
    };

    assert!(matches!(
        move_to(&mut connection, "missing", (&work, None)),
        Err(StorageError::FolderNotFound(id)) if id == "missing"
    ));
    assert!(matches!(
        move_back(&mut connection, &gone),
        Err(StorageError::FolderNotFound(_))
    ));
}
