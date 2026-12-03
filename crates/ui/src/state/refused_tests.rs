//! What the core refuses is said, never swallowed, and the window goes on: each gesture asked of
//! a library that closed under it.

use engine::folders::board::{BoardFrame, BoardPoint, BoardScope};
use engine::folders::model::FolderColour;
use engine::notes::checklist::ChecklistItem;
use engine::notes::model::HeldNotes;
use engine::notes::priority::Priority;

use super::held::{Held, held};
use crate::action::Action;
use crate::notes::destinations::Destination;
use crate::notes::{Action as Notes, Batch, BoardGesture, Editing, Fill, Revisions, Tags, Trash};
use crate::state::board::Mode;
use crate::testing;

/// A library of a space, a folder in it and two notes, one with a field and a kept body.
struct Library {
    held: Held,
    space: String,
    folder: String,
    note: String,
}

fn library() -> Library {
    let (backend, profile) = testing::unlocked();
    let first = testing::note(&backend, "psql");
    testing::note(&backend, "curl");
    let folder = crate::notes::bench::spaces_of_backend(&backend)
        .first()
        .map(|space| crate::notes::bench::folder(&backend, space, None, "Scripts"))
        .unwrap();
    let mut held = held((backend, profile));
    let patch = engine::notes::model::NotePatch {
        content: Some("psql -h {{host}}".to_owned()),
        tags: Some(vec!["db".to_owned()]),
        ..Default::default()
    };
    let id = first.id.clone();
    engine::db::run_here(held.backend.engine(), move |engine| {
        engine::notes::update_note(engine, &id, &patch)
    })
    .unwrap();
    held.notes(Notes::Reload);
    Library {
        space: first.space_id.clone(),
        folder: folder.id,
        note: first.id.clone(),
        held,
    }
}

type Before = fn(&mut Library);
type Asks = fn(&mut Library);
type MakesBatch = fn(&Library) -> Batch;
type MakesEditing = fn(&Library) -> Editing;

fn nothing(_: &mut Library) {}

fn open_note(library: &mut Library) {
    library.held.notes(Notes::OpenNote(library.note.clone()));
}

fn check(library: &mut Library) {
    library.held.notes(Notes::Check(library.note.clone()));
}

fn on_the_board(library: &mut Library) {
    library
        .held
        .notes(Notes::ChooseSpace(Some(library.space.clone())));
    library.held.notes(Notes::SetView(Mode::Board));
}

#[track_caller]
fn said(name: &str, before: Before, asks: Asks) {
    let mut library = library();
    before(&mut library);
    assert_eq!(library.held.failed(), None, "{name}: before");
    library.held.close_library();

    asks(&mut library);
    library.held.settle();

    assert!(
        library.held.failed().is_some(),
        "{name} is refused and nothing says it"
    );
}

#[test]
fn a_gesture_on_notes_that_is_refused_is_said() {
    let gestures: [(&str, Asks); 10] = [
        ("open", open_note),
        ("pin", |l| {
            l.held.notes(Notes::Pin {
                id: l.note.clone(),
                pinned: true,
            });
        }),
        ("prioritise", |l| {
            l.held.notes(Notes::Prioritise {
                id: l.note.clone(),
                priority: Priority::Urgent,
            });
        }),
        ("move to a folder", |l| {
            l.held.notes(Notes::MoveTo {
                id: l.note.clone(),
                to: Destination::Folder(l.folder.clone()),
            });
        }),
        ("move to a space", |l| {
            l.held.notes(Notes::MoveTo {
                id: l.note.clone(),
                to: Destination::Space(l.space.clone()),
            });
        }),
        ("move out of a folder", |l| {
            l.held.notes(Notes::MoveTo {
                id: l.note.clone(),
                to: Destination::NoFolder,
            });
        }),
        ("delete", |l| l.held.notes(Notes::Delete(l.note.clone()))),
        ("duplicate", |l| {
            l.held.notes(Notes::Duplicate {
                id: l.note.clone(),
                title: "copy".to_owned(),
            });
        }),
        ("copy", |l| l.held.notes(Notes::Copy(l.note.clone()))),
        ("tick", |l| {
            let item = ChecklistItem {
                text: "a".to_owned(),
                done: true,
            };
            l.held.notes(Notes::SetItems {
                id: l.note.clone(),
                items: vec![item],
            });
        }),
    ];
    for (name, asks) in gestures {
        said(name, nothing, asks);
    }
}

#[test]
fn a_gesture_on_the_selection_that_is_refused_is_said() {
    let batches: [(&str, MakesBatch); 6] = [
        ("move", |l| {
            Batch::MoveTo(Destination::Folder(l.folder.clone()))
        }),
        ("prioritise", |_| Batch::Prioritise(Priority::High)),
        ("tag", |_| Batch::Tag("ops".to_owned())),
        ("untag", |_| Batch::Untag("db".to_owned())),
        ("pin", |_| Batch::Pin(true)),
        ("delete", |_| Batch::Delete),
    ];
    for (name, batch) in batches {
        let mut library = library();
        check(&mut library);
        library.held.close_library();
        let batch = batch(&library);
        library.held.notes(Notes::Batch(batch));
        assert!(library.held.failed().is_some(), "{name}");
    }
}

#[test]
fn a_gesture_on_spaces_that_is_refused_is_said() {
    let gestures: [(&str, Asks); 4] = [
        ("create", |l| {
            l.held.notes(Notes::CreateSpace("Work".to_owned()));
        }),
        ("rename", |l| {
            l.held.notes(Notes::RenameSpace {
                id: l.space.clone(),
                name: "Work".to_owned(),
            });
        }),
        ("pin", |l| {
            l.held.notes(Notes::PinSpace {
                id: l.space.clone(),
                pinned: true,
            });
        }),
        ("delete", |l| {
            let refuge = "another".to_owned();
            l.held.notes(Notes::DeleteSpace {
                id: l.space.clone(),
                refuge,
                held: HeldNotes::Keep,
            });
        }),
    ];
    for (name, asks) in gestures {
        said(name, nothing, asks);
    }
}

#[test]
fn a_gesture_on_folders_that_is_refused_is_said() {
    let gestures: [(&str, Asks); 5] = [
        ("create", |l| {
            l.held.notes(Notes::CreateFolder {
                space_id: l.space.clone(),
                parent_id: None,
                name: "New".to_owned(),
            });
        }),
        ("rename", |l| {
            l.held.notes(Notes::RenameFolder {
                id: l.folder.clone(),
                name: "New".to_owned(),
            });
        }),
        ("recolour", |l| {
            l.held.notes(Notes::RecolourFolder {
                id: l.folder.clone(),
                colour: FolderColour::Purple,
            });
        }),
        ("delete", |l| {
            l.held.notes(Notes::DeleteFolder {
                id: l.folder.clone(),
                held: HeldNotes::Keep,
            });
        }),
        ("move", |l| {
            let space = "another".to_owned();
            l.held.notes(Notes::MoveFolder {
                id: l.folder.clone(),
                parent: None,
                space,
            });
        }),
    ];
    for (name, asks) in gestures {
        said(name, nothing, asks);
    }
}

#[test]
fn a_gesture_on_the_board_that_is_refused_is_said() {
    let gestures: [(&str, Asks); 4] = [
        ("tidy", |l| {
            l.held.notes(Notes::Tidy(BoardScope::LooseCards));
        }),
        ("drop a card", |l| {
            let (note_id, folder) = (l.note.clone(), Some(l.folder.clone()));
            l.held.notes(Notes::Board(BoardGesture::DropCard {
                note_id,
                folder,
                at: BoardPoint { x: 10, y: 10 },
            }));
        }),
        ("file on the rail", |l| {
            let (note_id, folder) = (l.note.clone(), Some(l.folder.clone()));
            l.held
                .notes(Notes::Board(BoardGesture::FileOnRail { note_id, folder }));
        }),
        ("name a zone", |l| {
            l.held
                .notes(Notes::Board(BoardGesture::DrawZone(BoardFrame {
                    x: 0,
                    y: 0,
                    width: 200,
                    height: 200,
                })));
            l.held.notes(Notes::NameZone("Zone".to_owned()));
        }),
    ];
    for (name, asks) in gestures {
        said(name, on_the_board, asks);
    }
}

#[test]
fn a_gesture_on_the_trash_that_is_refused_is_said() {
    let trashed: Before = |l| {
        l.held.notes(Notes::Delete(l.note.clone()));
        l.held.notes(Notes::DismissUndo);
        l.held.notes(Notes::Trash(Trash::Open));
    };
    let gestures: [(&str, Asks); 4] = [
        ("restore", |l| {
            l.held.notes(Notes::Trash(Trash::Restore(l.note.clone())));
        }),
        ("purge", |l| {
            l.held.notes(Notes::Trash(Trash::Purge(l.note.clone())));
        }),
        ("restore all", |l| {
            l.held.notes(Notes::Trash(Trash::RestoreAll));
        }),
        ("empty", |l| l.held.notes(Notes::Trash(Trash::Empty))),
    ];
    for (name, asks) in gestures {
        said(name, trashed, asks);
    }
    said("open", nothing, |l| l.held.notes(Notes::Trash(Trash::Open)));
}

#[test]
fn a_gesture_on_the_tags_that_is_refused_is_said() {
    let ticked: Before = |l| {
        l.held.notes(Notes::Tags(Tags::Open));
        l.held.notes(Notes::Tags(Tags::Toggle("db".to_owned())));
    };
    let proposed: Before = |l| {
        l.held.notes(Notes::Tags(Tags::Open));
        l.held.notes(Notes::Tags(Tags::Toggle("db".to_owned())));
        l.held.notes(Notes::Tags(Tags::Delete));
    };
    said("open", nothing, |l| l.held.notes(Notes::Tags(Tags::Open)));
    said("rename", ticked, |l| {
        l.held.notes(Notes::Tags(Tags::Rename("base".to_owned())));
    });
    said("delete", ticked, |l| {
        l.held.notes(Notes::Tags(Tags::Delete));
    });
    said("confirm", proposed, |l| {
        l.held.notes(Notes::Tags(Tags::Confirm));
    });
}

#[test]
fn an_undo_that_is_refused_is_said() {
    said(
        "undo",
        |l| {
            l.held.notes(Notes::Pin {
                id: l.note.clone(),
                pinned: true,
            });
        },
        |l| l.held.notes(Notes::Undo),
    );
}

#[test]
fn a_write_of_the_editor_that_is_refused_is_said() {
    let editing: [(&str, MakesEditing); 6] = [
        ("save", |l| Editing::Save {
            session: l.held.state.editor.opened().unwrap().session,
            edit: crate::state::editor::Edit {
                title: Some("other".to_owned()),
                ..Default::default()
            },
        }),
        ("pin", |_| Editing::Pin(true)),
        ("prioritise", |_| Editing::Prioritise(Priority::Low)),
        ("move", |_| Editing::MoveTo("another".to_owned())),
        ("file", |l| Editing::File(Some(l.folder.clone()))),
        ("delete", |_| Editing::Delete),
    ];
    for (name, asked) in editing {
        let mut library = library();
        open_note(&mut library);
        library.held.close_library();
        let asked = asked(&library);
        library.held.notes(Notes::Editor(asked));
        assert!(library.held.failed().is_some(), "{name}");
    }
}

fn kept(library: &Library) -> String {
    library.held.state.revisions.kept()[0].id.clone()
}

#[test]
fn a_kept_body_that_cannot_be_read_or_put_back_is_said() {
    let listed: Before = |l| {
        open_note(l);
        l.held
            .notes(Notes::Editor(Editing::Revisions(Revisions::Toggle)));
    };
    let looked: Before = |l| {
        open_note(l);
        l.held
            .notes(Notes::Editor(Editing::Revisions(Revisions::Toggle)));
        l.held
            .notes(Notes::Editor(Editing::Revisions(Revisions::Look(kept(l)))));
    };
    said("look", listed, |l| {
        l.held
            .notes(Notes::Editor(Editing::Revisions(Revisions::Look(kept(l)))));
    });
    said("restore", looked, |l| {
        l.held
            .notes(Notes::Editor(Editing::Revisions(Revisions::Restore)));
    });
}

#[test]
fn fields_that_cannot_be_filled_are_said() {
    said(
        "fill",
        |l| l.held.notes(Notes::Copy(l.note.clone())),
        |l| {
            let values = [("host".to_owned(), "prod".to_owned())].into();
            l.held.notes(Notes::Fill(Fill::Submit(values)));
        },
    );
}

#[test]
fn a_menu_that_is_refused_is_said() {
    use crate::titlebar::Action as Menu;

    said("export", nothing, |l| {
        l.held.apply(Action::Menu(Menu::ExportAll));
    });
    said("the backups", nothing, |l| {
        l.held.apply(Action::Menu(Menu::OpenPreferences));
    });
}
