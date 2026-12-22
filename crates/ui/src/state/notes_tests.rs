//! The notes' state as the actions change it, without a window.

use engine::folders::board::BoardFrame;
use engine::folders::model::Folder;
use engine::notes::kind::NoteKind;
use engine::notes::language::Language;
use engine::notes::model::{HeldNotes, NoteLifecycle};
use engine::notes::priority::Priority;

use super::held::{Held, held};
use crate::action::Action;
use crate::notes::canvas::grid::Direction;
use crate::notes::canvas::shortcuts::CanvasKey;
use crate::notes::{Action as Notes, Batch, BoardGesture, Editing, Tags, Trash, bench};
use crate::state::board::Mode;
use crate::state::editor::{Body, Edit};
use crate::state::folders::ACTIVE_FOLDER_KEY;
use crate::state::notes_query::Facet;
use crate::testing;

/// Notes of those titles in one space.
fn with_notes(titles: &[&str]) -> (Held, Vec<String>) {
    let (backend, profile) = testing::unlocked();
    let ids = titles.iter().map(|title| testing::note(&backend, title).id.clone()).collect();
    (held((backend, profile)), ids)
}

/// A folder `a` holding `b` holding `c`.
fn nested() -> (Held, [Folder; 3]) {
    let (backend, profile) = testing::unlocked();
    let space = bench::space(&backend, "Home");
    let a = bench::folder(&backend, &space, None, "a");
    let b = bench::folder(&backend, &space, Some(&a), "b");
    let c = bench::folder(&backend, &space, Some(&b), "c");
    (held((backend, profile)), [a, b, c])
}

fn focus(held: &mut Held, id: &str) {
    held.state.notes_view.canvas.focused = Some(id.to_owned());
}

// The keys of the canvas

#[test]
fn a_key_of_the_canvas_acts_on_the_card_with_the_focus() {
    let (mut held, ids) = with_notes(&["psql", "curl"]);
    focus(&mut held, &ids[0]);

    held.key(CanvasKey::Pin);
    assert!(held.note(&ids[0]).pinned && !held.note(&ids[1]).pinned);
    held.key(CanvasKey::Pin);
    assert!(!held.note(&ids[0]).pinned);
    held.key(CanvasKey::Priority(Priority::High));
    assert_eq!(held.note(&ids[0]).priority, Priority::High);
    held.key(CanvasKey::Check);
    assert!(held.state.selection.is_checked(&ids[0]));
    held.key(CanvasKey::Copy);
    assert!(held.done().unwrap().contains("psql"), "{:?}", held.done());
}

#[test]
fn without_a_card_in_focus_the_keys_that_need_one_do_nothing() {
    let (mut held, ids) = with_notes(&["psql"]);
    for key in [
        CanvasKey::Pin,
        CanvasKey::Priority(Priority::High),
        CanvasKey::Check,
        CanvasKey::Copy,
        CanvasKey::Trash,
    ] {
        held.key(key);
    }

    let note = held.note(&ids[0]);
    assert!(!note.pinned && note.priority == Priority::None);
    assert!(!held.state.selection.is_checked(&ids[0]));
    assert_eq!(held.done(), None);
}

/// The focused card can be scrolled out of view: it takes two.
#[test]
fn the_key_of_the_trash_is_pressed_twice() {
    let (mut held, ids) = with_notes(&["psql", "curl"]);
    focus(&mut held, &ids[0]);

    held.key(CanvasKey::Trash);
    assert_eq!(held.shown().len(), 2);
    held.key(CanvasKey::Trash);
    assert_eq!(held.shown(), ["curl"]);
}

#[test]
fn the_focus_moves_from_card_to_card_as_they_are_shown() {
    let (mut held, _) = with_notes(&["one", "two", "three"]);
    let order = held.state.on_screen();
    focus(&mut held, &order[0]);

    held.key(CanvasKey::Move(Direction::Next));
    assert_eq!(held.state.notes_view.canvas.request.as_ref(), Some(&order[1]));
}

#[test]
fn on_the_board_the_focus_walks_the_cards_one_by_one() {
    let (mut held, ids) = with_notes(&["one", "two"]);
    let space = held.note(&ids[0]).space_id.clone();
    held.notes(Notes::ChooseSpace(Some(space)));
    held.notes(Notes::SetView(Mode::Board));
    let order = held.state.on_screen();
    assert_eq!(order.len(), 2);
    focus(&mut held, &order[0]);

    held.key(CanvasKey::Move(Direction::Down));
    assert_eq!(held.state.notes_view.canvas.request.as_ref(), Some(&order[1]));
    held.key(CanvasKey::Pin);
    assert!(held.note(&order[0]).pinned, "read from the board's cards");
    held.key(CanvasKey::Pin);
    assert!(!held.note(&order[0]).pinned);
}

#[test]
fn the_key_of_undo_puts_the_last_write_back_once_its_bar_is_gone() {
    let (mut held, ids) = with_notes(&["psql"]);
    held.notes(Notes::Pin { id: ids[0].clone(), pinned: true });
    assert!(held.state.undo.banner(1e9).is_none());

    held.key(CanvasKey::Undo);
    assert!(!held.note(&ids[0]).pinned);
}

// Escape

#[test]
fn escape_goes_down_one_rung_at_a_time() {
    let (mut held, ids) = with_notes(&["psql", "curl"]);
    focus(&mut held, &ids[0]);
    held.notes(Notes::SetFilter(engine::notes::view::NoteFilter::Pinned));
    held.notes(Notes::SetFilter(engine::notes::view::NoteFilter::All));
    held.notes(Notes::Facet(Facet::Kind(NoteKind::Snippet)));
    held.notes(Notes::Check(ids[1].clone()));
    held.key(CanvasKey::Trash);

    held.key(CanvasKey::StepBack);
    assert!(held.state.selection.is_checked(&ids[1]), "what is armed first");
    held.key(CanvasKey::StepBack);
    assert!(!held.state.selection.is_checked(&ids[1]), "then the selection");
    assert!(held.state.notes_query.has_user_filters());
    held.key(CanvasKey::StepBack);
    assert!(!held.state.notes_query.has_user_filters(), "then the search");
}

#[test]
fn escape_climbs_the_folders_to_their_space_and_no_further() {
    let (mut held, [a, b, c]) = nested();
    held.notes(Notes::ChooseFolder(c.id.clone()));

    for shown in [Some(&b.id), Some(&a.id), None, None] {
        held.key(CanvasKey::StepBack);
        assert_eq!(held.state.active_folder(), shown.map(String::as_str));
    }
    assert_eq!(held.state.spaces.active_space(), Some(a.space_id.as_str()));
}

#[test]
fn escape_takes_back_what_the_bar_offers_while_it_is_there() {
    let (mut held, ids) = with_notes(&["psql"]);
    held.notes(Notes::Pin { id: ids[0].clone(), pinned: true });

    held.key(CanvasKey::StepBack);
    assert!(!held.note(&ids[0]).pinned);
}

// The selection

#[test]
fn each_batch_acts_on_the_notes_ticked_and_on_no_other() {
    let (mut held, ids) = with_notes(&["one", "two", "three"]);
    held.notes(Notes::Check(ids[0].clone()));
    held.notes(Notes::Check(ids[1].clone()));

    held.notes(Notes::Batch(Batch::Prioritise(Priority::Urgent)));
    held.notes(Notes::Batch(Batch::Tag("ops".to_owned())));
    held.notes(Notes::Batch(Batch::Pin(true)));
    for (id, ticked) in [(&ids[0], true), (&ids[1], true), (&ids[2], false)] {
        let note = held.note(id);
        assert_eq!(note.priority == Priority::Urgent, ticked);
        assert_eq!(note.tags == ["ops"], ticked);
        assert_eq!(note.pinned, ticked);
    }
    held.notes(Notes::Batch(Batch::Untag("ops".to_owned())));
    assert!(held.note(&ids[0]).tags.is_empty());
}

#[test]
fn a_batch_on_nothing_asks_nothing() {
    let (mut held, ids) = with_notes(&["one"]);
    held.notes(Notes::Batch(Batch::Delete));

    assert_eq!(held.shown(), ["one"]);
    assert!(!held.note(&ids[0]).pinned);
    assert!(held.state.undo.last().is_none());
}

#[test]
fn the_notes_deleted_together_are_ticked_no_more() {
    let (mut held, ids) = with_notes(&["one", "two"]);
    held.notes(Notes::Check(ids[0].clone()));
    held.notes(Notes::Batch(Batch::Delete));

    assert_eq!(held.shown(), ["two"]);
    assert!(!held.state.selection.is_checked(&ids[0]));
}

// Where a note goes

#[test]
fn a_new_note_goes_where_the_person_is_looking() {
    let (mut held, [a, ..]) = nested();
    held.notes(Notes::ChooseFolder(a.id.clone()));
    held.notes(Notes::NewNote(None));

    let draft = held.state.editor.opened().unwrap().note().unwrap();
    assert_eq!((&draft.space_id, draft.folder_id.as_ref()), (&a.space_id, Some(&a.id)));
    assert_eq!(draft.kind, held.state.settings.default_note_kind);
}

#[test]
fn over_all_the_spaces_a_new_note_goes_to_the_first() {
    let (mut held, [a, ..]) = nested();
    held.notes(Notes::ChooseSpace(None));
    held.notes(Notes::NewNote(Some(NoteKind::Calc)));

    let draft = held.state.editor.opened().unwrap().note().unwrap();
    assert_eq!((&draft.space_id, &draft.folder_id), (&a.space_id, &None));
    assert_eq!(draft.kind, NoteKind::Calc);
}

#[test]
fn without_a_space_a_new_note_is_refused_and_said() {
    let mut held = held(testing::unlocked());
    for action in [Notes::NewNote(None), Notes::Canvas(CanvasKey::New(NoteKind::Note))] {
        held.notes(action);
        assert!(!held.state.editor.is_open());
    }

    let said = held.state.errors.notice().unwrap().key;
    assert_eq!(said, i18n::keys::errors::SPACE_REQUIRED);
}

// The note being written

/// A draft has no row until its first write is answered: what is left meanwhile waits for it.
#[test]
fn every_field_left_while_a_note_is_first_written_goes_with_it() {
    let (backend, profile) = testing::unlocked();
    bench::space(&backend, "Home");
    let mut held = held((backend, profile));
    held.notes(Notes::NewNote(Some(NoteKind::Snippet)));
    let session = held.state.editor.opened().unwrap().session;
    let at = chrono::DateTime::from_timestamp(4_000_000_000, 0).unwrap();
    for edit in [
        Edit { title: Some("psql".to_owned()), ..Edit::default() },
        Edit {
            source: Some("the wiki".to_owned()),
            body: Some(Body::Content("select 1".to_owned())),
            tags: Some(vec!["db".to_owned()]),
            lifecycle: Some(NoteLifecycle::Expires { at }),
            language: Some(Language::Sql),
            ..Edit::default()
        },
        Edit { title: Some("psql, at last".to_owned()), ..Edit::default() },
    ] {
        let save = Action::Notes(Notes::Editor(Editing::Save { session, edit }));
        held.state.apply(save, &held.ctx, &held.backend);
    }
    held.settle();

    let note = held.note(held.state.editor.open_id().unwrap());
    assert_eq!((note.title.as_str(), note.source.as_str()), ("psql, at last", "the wiki"));
    assert_eq!((note.content.as_str(), &note.tags), ("select 1", &vec!["db".to_owned()]));
    assert_eq!(note.lifecycle, NoteLifecycle::Expires { at });
    assert_eq!(note.language, Language::Sql);
}

#[test]
fn a_body_formatted_is_awaited_until_its_answer_and_no_longer() {
    let (mut held, ids) = with_notes(&["psql"]);
    held.notes(Notes::OpenNote(ids[0].clone()));
    let session = held.state.editor.opened().unwrap().session;
    let request = text::format::Request {
        text: "{\"a\":1}".to_owned(),
        cursor: 0,
        parser: text::format::Parser::Json,
        options: text::format::Options {
            print_width: 80,
            tab_width: 2,
            use_tabs: false,
            single_quote: false,
            semi: true,
            trailing_comma: true,
        },
    };
    let format = Action::Notes(Notes::Editor(Editing::Format { session, request }));
    held.state.apply(format, &held.ctx, &held.backend);
    assert!(held.state.formatting.busy(session));
    assert!(!held.state.formatting.busy(session + 1), "another opening waits for nothing");

    held.settle();
    assert!(!held.state.formatting.busy(session));
    assert!(held.state.formatting.answered(session).is_some());
}

/// An exit waits for the writes and not for Prettier, which takes half a second to start.
#[test]
fn a_body_left_to_be_formatted_is_written_before_an_exit() {
    let (mut held, ids) = with_notes(&["psql"]);
    held.state.prettier.format_on_save = true;
    held.notes(Notes::OpenNote(ids[0].clone()));
    let session = held.state.editor.opened().unwrap().session;
    let save = |edit| Action::Notes(Notes::Editor(Editing::Save { session, edit }));
    held.apply(save(Edit { language: Some(Language::Ts), ..Edit::default() }));

    let typed = Edit { body: Some(Body::Content("const  b=1".to_owned())), ..Edit::default() };
    held.state.apply(save(typed), &held.ctx, &held.backend);
    assert!(held.backend.drain(std::time::Duration::from_secs(30)));

    assert_eq!(held.note(&ids[0]).content, "const  b=1");
}

// Folders

/// The rail sorts them by name, whatever was made first.
#[test]
fn a_folder_goes_into_the_one_above_it_on_the_rail() {
    let (backend, profile) = testing::unlocked();
    let space = bench::space(&backend, "Home");
    let zebra = bench::folder(&backend, &space, None, "Zebra");
    let apple = bench::folder(&backend, &space, None, "apple");
    let mut held = held((backend, profile));

    held.notes(Notes::NudgeFolder { id: apple.id.clone(), outwards: false });
    let refused = i18n::keys::sidebar::moved::refused::NO_FOLDER_ABOVE;
    assert_eq!(held.state.status.latest().unwrap().1.key, refused);
    held.notes(Notes::NudgeFolder { id: zebra.id.clone(), outwards: false });
    assert_eq!(held.state.folders.find(&zebra.id).unwrap().parent_id, Some(apple.id));
}

#[test]
fn the_open_folder_deleted_leaves_its_parent_open_and_the_next_launch_too() {
    let (mut held, [_, b, c]) = nested();
    held.notes(Notes::ChooseFolder(c.id.clone()));
    held.notes(Notes::DeleteFolder { id: c.id, held: HeldNotes::Keep });

    assert_eq!(held.state.active_folder(), Some(b.id.as_str()));
    assert_eq!(held.state.library_preferences.get(ACTIVE_FOLDER_KEY), Some(b.id.as_str()));
}

#[test]
fn a_folder_takes_a_name_used_elsewhere_and_its_own_writes_nothing() {
    let (mut held, [a, _, c]) = nested();
    held.notes(Notes::RenameFolder { id: c.id.clone(), name: a.name.clone() });
    assert_eq!(held.state.folders.find(&c.id).unwrap().name, a.name);

    for name in [a.name.clone(), format!("  {} ", a.name), "   ".to_owned()] {
        let before = held.backend.launched();
        held.notes(Notes::RenameFolder { id: c.id.clone(), name });
        assert_eq!(held.backend.launched(), before);
    }
}

#[test]
fn what_one_folder_holds_is_never_shown_for_another() {
    let (mut held, [a, b, _]) = nested();
    held.notes(Notes::CountFolder(a.id.clone()));
    assert!(held.state.folders.contents(&a.id).is_some());

    let count = Action::Notes(Notes::CountFolder(b.id.clone()));
    held.state.apply(count, &held.ctx, &held.backend);
    assert!(held.state.folders.contents(&b.id).is_none(), "not read yet");
    held.settle();
    assert!(held.state.folders.contents(&b.id).is_some());
}

#[test]
fn a_folder_is_nudged_out_a_level_and_into_the_one_above_it() {
    let (backend, profile) = testing::unlocked();
    let space = bench::space(&backend, "Home");
    let first = bench::folder(&backend, &space, None, "First");
    let second = bench::folder(&backend, &space, None, "Second");
    let mut held = held((backend, profile));
    let parent = |held: &Held| held.state.folders.find(&second.id).unwrap().parent_id.clone();

    held.notes(Notes::NudgeFolder { id: second.id.clone(), outwards: false });
    assert_eq!(parent(&held), Some(first.id.clone()));
    held.notes(Notes::NudgeFolder { id: second.id.clone(), outwards: true });
    assert_eq!(parent(&held), None);
}

#[test]
fn a_nudge_with_nowhere_to_go_is_said() {
    use i18n::keys::sidebar::moved::refused;
    let (mut held, [a, ..]) = nested();

    held.notes(Notes::NudgeFolder { id: a.id.clone(), outwards: true });
    assert_eq!(held.state.status.latest().unwrap().1.key, refused::AT_TOP);
    held.notes(Notes::NudgeFolder { id: a.id.clone(), outwards: false });
    assert_eq!(held.state.status.latest().unwrap().1.key, refused::NO_FOLDER_ABOVE);
}

#[test]
fn a_folder_that_cannot_go_there_is_refused_and_said() {
    use i18n::keys::sidebar::moved;
    let (mut held, [a, b, c]) = nested();
    for (id, parent, said) in [
        (&b.id, Some(a.id.clone()), moved::ALREADY),
        (&a.id, None, moved::ALREADY),
        (&a.id, Some(c.id.clone()), moved::refused::THERE),
        (&a.id, Some(a.id.clone()), moved::refused::THERE),
    ] {
        held.notes(Notes::MoveFolder { id: id.clone(), parent, space: a.space_id.clone() });
        assert_eq!(held.state.status.latest().unwrap().1.key, said);
        assert_eq!(held.failed(), None);
    }
}

#[test]
fn what_is_asked_of_a_folder_that_is_gone_does_nothing() {
    let (mut held, [a, ..]) = nested();
    let gone = "gone".to_owned();
    held.notes(Notes::MoveFolder { id: gone.clone(), parent: None, space: a.space_id.clone() });
    held.notes(Notes::NudgeFolder { id: gone.clone(), outwards: true });
    held.notes(Notes::ChooseFolder(gone));

    assert_eq!((held.done(), held.failed()), (None, None));
    assert_eq!(held.state.active_folder(), None);
}

// The board

/// There is no board across every space.
#[test]
fn over_all_the_spaces_there_is_no_board() {
    let (mut held, _) = with_notes(&["one"]);
    held.notes(Notes::ChooseSpace(None));
    held.notes(Notes::SetView(Mode::Board));
    held.notes(Notes::Board(BoardGesture::DrawZone(BoardFrame { x: 0, y: 0, width: 200, height: 200 })));

    assert!(held.state.board_place().is_none());
    assert!(held.state.board.drawn_zone().is_none());
}

#[test]
fn a_zone_is_made_once_it_is_named() {
    let (mut held, ids) = with_notes(&["one"]);
    let space = held.note(&ids[0]).space_id.clone();
    held.notes(Notes::ChooseSpace(Some(space)));
    held.notes(Notes::SetView(Mode::Board));
    let frame = BoardFrame { x: 0, y: 0, width: 240, height: 200 };

    held.notes(Notes::Board(BoardGesture::DrawZone(frame)));
    assert_eq!(held.state.board.drawn_zone(), Some(frame));
    held.notes(Notes::NameZone("   ".to_owned()));
    assert!(held.state.folders.list().is_empty(), "a name of spaces is none");
    held.notes(Notes::Board(BoardGesture::DrawZone(frame)));
    held.notes(Notes::NameZone(" Scripts ".to_owned()));
    let names: Vec<&str> = held.state.folders.list().iter().map(|folder| folder.name.as_str()).collect();
    assert_eq!(names, ["Scripts"]);
}

// The tags

fn tagged() -> (Held, Vec<String>) {
    let (mut held, ids) = with_notes(&["one", "two"]);
    held.notes(Notes::Check(ids[0].clone()));
    held.notes(Notes::Batch(Batch::Tag("db".to_owned())));
    held.notes(Notes::ClearSelection);
    held.notes(Notes::Check(ids[1].clone()));
    held.notes(Notes::Batch(Batch::Tag("ops".to_owned())));
    held.notes(Notes::Tags(Tags::Open));
    (held, ids)
}

fn tick(held: &mut Held, tag: &str) {
    held.notes(Notes::Tags(Tags::Toggle(tag.to_owned())));
}

/// One ticked is renamed, several are merged, and nothing is done before it is confirmed.
#[test]
fn a_change_of_tags_is_proposed_with_its_count_then_confirmed() {
    use crate::state::tags::ChangeKind;
    let (mut held, ids) = tagged();
    tick(&mut held, "db");
    held.notes(Notes::Tags(Tags::Rename(" base ".to_owned())));
    let pending = held.state.tags.pending().unwrap();
    assert_eq!((pending.kind, pending.notes, pending.into.as_str()), (ChangeKind::Rename, 1, "base"));
    assert_eq!(held.note(&ids[0]).tags, ["db"]);

    tick(&mut held, "ops");
    assert!(held.state.tags.pending().is_none(), "another selection withdraws it");
    held.notes(Notes::Tags(Tags::Rename("base".to_owned())));
    let pending = held.state.tags.pending().unwrap();
    assert_eq!((pending.kind, pending.notes), (ChangeKind::Merge, 2));
    held.notes(Notes::Tags(Tags::Confirm));
    assert_eq!([held.note(&ids[0]).tags.clone(), held.note(&ids[1]).tags.clone()], [["base"], ["base"]]);
}

#[test]
fn tags_are_deleted_from_their_notes_once_confirmed() {
    let (mut held, ids) = tagged();
    tick(&mut held, "db");
    held.notes(Notes::Tags(Tags::Delete));
    held.notes(Notes::Tags(Tags::Cancel));
    held.notes(Notes::Tags(Tags::Confirm));
    assert_eq!(held.note(&ids[0]).tags, ["db"], "cancelled");

    held.notes(Notes::Tags(Tags::Delete));
    held.notes(Notes::Tags(Tags::Confirm));
    assert!(held.note(&ids[0]).tags.is_empty());
    assert_eq!(held.note(&ids[1]).tags, ["ops"]);
}

#[test]
fn with_nothing_ticked_or_no_name_nothing_is_proposed() {
    let (mut held, _) = tagged();
    held.notes(Notes::Tags(Tags::Delete));
    held.notes(Notes::Tags(Tags::Rename("x".to_owned())));
    tick(&mut held, "db");
    held.notes(Notes::Tags(Tags::Rename("  ".to_owned())));

    assert!(held.state.tags.pending().is_none());
}

#[test]
fn the_tags_opened_again_have_nothing_ticked() {
    let (mut held, _) = tagged();
    tick(&mut held, "db");
    tick(&mut held, "ops");
    tick(&mut held, "ops");
    assert_eq!(held.state.tags.selected(), 1);
    held.notes(Notes::Tags(Tags::Close));
    assert!(!held.state.tags.is_open());

    held.notes(Notes::Tags(Tags::Open));
    assert_eq!(held.state.tags.selected(), 0);
    assert_eq!(held.state.tags.tags().len(), 2);
}

// The trash

#[test]
fn the_trash_gives_back_what_was_asked_and_for_good_takes_the_rest() {
    let (mut held, ids) = with_notes(&["one", "two", "three"]);
    for id in &ids {
        held.notes(Notes::Delete(id.clone()));
    }
    held.notes(Notes::Trash(Trash::Open));
    assert_eq!(held.state.trash.notes().len(), 3);

    held.notes(Notes::Trash(Trash::Restore(ids[0].clone())));
    held.notes(Notes::Trash(Trash::Purge(ids[1].clone())));
    assert_eq!(held.shown(), ["one"]);
    assert_eq!(held.state.trash.notes().len(), 1);
    held.notes(Notes::Trash(Trash::Empty));
    assert!(held.state.trash.notes().is_empty());
}

#[test]
fn everything_found_is_given_back_together() {
    let (mut held, ids) = with_notes(&["psql one", "psql two", "curl"]);
    for id in &ids {
        held.notes(Notes::Delete(id.clone()));
    }
    held.notes(Notes::Trash(Trash::Open));
    held.notes(Notes::Trash(Trash::Search(" psql ".to_owned())));
    assert!(held.state.trash.searching());
    held.notes(Notes::Trash(Trash::RestoreAll));

    let mut shown = held.shown();
    shown.sort();
    assert_eq!(shown, ["psql one", "psql two"]);
}

#[test]
fn the_trash_opened_again_searches_nothing() {
    let (mut held, _) = with_notes(&["one"]);
    held.notes(Notes::Trash(Trash::Open));
    held.notes(Notes::Trash(Trash::Search("psql".to_owned())));
    held.notes(Notes::Trash(Trash::Close));
    assert!(!held.state.trash.is_open());

    held.notes(Notes::Trash(Trash::Open));
    assert_eq!(held.state.trash.search(), "");
}

// The facets

#[test]
fn each_facet_is_pressed_then_let_go_and_all_of_a_kind_at_once() {
    let (mut held, _) = with_notes(&["one"]);
    let pressed = |held: &Held| held.state.notes_query.facets().count();
    for (each, all) in [
        (vec![Facet::Tag("db".to_owned()), Facet::Tag("ops".to_owned())], Facet::AllTags),
        (vec![Facet::Language(Language::Sql), Facet::Language(Language::Rs)], Facet::AllLanguages),
        (vec![Facet::Kind(NoteKind::Note), Facet::Kind(NoteKind::Calc)], Facet::AllKinds),
        (vec![Facet::Priority(Priority::Low), Facet::Priority(Priority::High)], Facet::AllPriorities),
    ] {
        for facet in &each {
            held.notes(Notes::Facet(facet.clone()));
        }
        assert_eq!(pressed(&held), 2, "{all:?}");
        held.notes(Notes::Facet(each[0].clone()));
        assert_eq!(pressed(&held), 1, "{all:?}: pressed again, let go");
        held.notes(Notes::Facet(all));
        assert_eq!(pressed(&held), 0);
    }
    assert!(!held.state.notes_query.has_user_filters());
}
