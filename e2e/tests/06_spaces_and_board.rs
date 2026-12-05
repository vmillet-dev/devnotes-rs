//! Journey 6, « Spaces, folders and the board »: a space made and chosen, its folders filed into,
//! dragged and deleted, its board arranged by hand, a folder opened.

use e2e::{App, Sample, Screen, Shortcut, step};

const SPACE: &str = "Workshop";
const QUERY: &str = "Slow query";
const DUMP: &str = "Nightly export";
const INDEX: &str = "Partial index";
const CACHE: &str = "Cache ratio";
const SAMPLES: usize = 6;

#[test]
fn spaces_and_board() {
    let mut app = App::open("06_spaces_and_board");
    app.window().widen();

    spaces(&mut app);
    folders(&mut app);
    folders_moved(&mut app);
    the_board(&mut app);
    a_folder_opened(&mut app);
    a_space_deleted(&mut app);

    app.quit();
}

fn spaces(app: &mut App) {
    step("the last space cannot be deleted", || {
        let only = app.rail().other_space("");
        app.rail().open_space_panel(&only);
        app.expect(Screen::space_kept, "the panel says why");
        app.rail().close_space_panel(&only);
    });

    step("a space is made, renamed, and pinned above the others", || {
        app.rail().new_space("Zebra");
        app.rail().rename_space("Zebra", SPACE);
        app.rail().pin_space(SPACE);
        app.expect(
            |s| s.spaces().first().is_some_and(|space| space == SPACE),
            "the pinned one heads the list",
        );
    });

    step("« All spaces » shows every note, a space its own", || {
        app.rail().show_all_spaces();
        app.notes().expect_cards(SAMPLES, "every note is listed");
        app.rail().show_space(SPACE);
        app.notes().write_snippet(QUERY, "SELECT 1;");
        app.notes().write_snippet(DUMP, "pg_dump prod");
        app.notes().expect_cards(2, "the space has its own two");
    });

    step("the one chosen is remembered", || {
        app.relaunch_and_unlock();
        app.expect_eq(Screen::space_shown, SPACE, "the space left is shown");
        app.notes().expect_cards(2, "its two notes are listed");
    });
}

fn folders(app: &mut App) {
    step("a folder is made, and a second one of the same name refused", || {
        app.rail().new_folder("Bases");
        app.rail().ask_folder("Bases");
        app.expect(Screen::banner, "a banner says it is taken");
        app.dismiss_banner();
        app.rail().put_the_field_away();
        app.expect_eq(
            |s| s.folders().iter().filter(|folder| *folder == "Bases").count(),
            1,
            "one folder has the name",
        );
    });

    step("a sub-folder is made, renamed, and given a colour", || {
        app.rail().new_sub_folder("Bases", "Indices");
        app.rail().rename_folder("Indices", "Indexes");
        app.rail().recolour_folder("Indexes");
        app.rail().new_folder("Reports");
    });

    step("a selection is filed into it, and taken back out", || {
        app.selection().tick(QUERY);
        app.selection().tick(DUMP);
        app.selection().move_to("Indexes");
        app.expect(
            |s| s.card(QUERY).is_some_and(|card| card.folder.ends_with("Bases › Indexes")),
            "the card says its folder",
        );
        app.expect_eq(
            |s| s.cards().iter().filter(|card| !card.folder.is_empty()).count(),
            2,
            "both cards wear the chip",
        );
        app.notes().dismiss_undo();
        app.selection().take_out_of_folders();
        app.expect_eq(
            |s| s.cards().iter().filter(|card| !card.folder.is_empty()).count(),
            0,
            "no card wears a chip any more",
        );
        app.notes().dismiss_undo();
        app.selection().clear();
    });

    step("a note filed from its card wears the folder's chip", || {
        app.notes().file_into(QUERY, "reports");
        app.expect(
            |s| s.card(QUERY).is_some_and(|card| card.folder.ends_with("Reports")),
            "the card says its folder",
        );
        app.notes().dismiss_undo();
    });

    step("deleting a folder leaves its notes in its parent", || {
        app.notes().file_into(DUMP, "indexes");
        app.expect(
            |s| s.card(DUMP).is_some_and(|card| card.folder.ends_with("Bases › Indexes")),
            "the note is in the sub-folder",
        );
        app.notes().dismiss_undo();
        app.rail().delete_folder("Indexes");
        app.expect(
            |s| s.card(DUMP).is_some_and(|card| card.folder.ends_with("Bases")),
            "the note is in the folder that held it",
        );
        app.notes().expect_cards(2, "both notes stay");
    });
}

fn folders_moved(app: &mut App) {
    step("a folder dragged onto another goes inside it, and Alt+← takes it out", || {
        app.rail().drag_folder_onto("Reports", "Bases");
        app.expect(|s| s.folder_inside("Reports", "Bases"), "it is drawn inside");
        app.capture("rail");
        app.notes().dismiss_undo();
        app.rail().move_folder_out("Reports");
        app.expect(|s| s.folders_beside("Reports", "Bases"), "it is beside it again");
        app.rail().show_space(SPACE);
    });

    step("dragged onto another space, it goes there with its notes, and comes back", || {
        let samples = app.rail().other_space(SPACE);
        app.rail().drag_folder_onto_space("Reports", &samples);
        app.notes().expect_undo_offered("the bar says where it went");
        app.rail().show_space(&samples);
        app.notes().expect_card(QUERY, "its note came with it");
        app.notes().undo();
        app.rail().show_space(SPACE);
        app.notes().expect_card(QUERY, "its note is back");
    });

    step("deleted with its notes, they wait in the trash", || {
        app.rail().new_folder("Drafts");
        app.rail().open_folder("Drafts");
        app.notes().write_snippet("To throw", "echo throw");
        app.rail().delete_folder_with_its_notes("Drafts");
        app.trash().open();
        app.trash().expect(&["To throw"], "the note is in the trash");
        app.trash().empty();
        app.trash().close();
    });
}

fn the_board(app: &mut App) {
    step("on the board, the folders are zones holding their notes", || {
        app.rail().show_space(SPACE);
        app.board().show();
        app.expect_eq(Screen::zones, ["Bases", "Reports"], "each folder is a zone");
        app.board().expect_in_zone("Bases", &[DUMP], "its note is in it");
        app.board().expect_in_zone("Reports", &[QUERY], "its note is in it");
        app.capture("board");
    });

    step("a card is dragged out of its zone, into another, and onto a folder of the rail", || {
        app.board().drag_card_out(DUMP);
        app.expect_eq(Screen::loose, [DUMP], "it stands loose on the ground");
        app.board().drag_card_into(DUMP, "Reports");
        app.board().expect_in_zone("Bases", &[], "its first zone is empty");
        app.expect(|s| s.zone_cards("Reports").iter().any(|card| card == DUMP), "the other one holds it");
        app.board().drag_card_out(DUMP);
        app.expect_eq(Screen::loose, [DUMP], "it is loose again");
        app.board().drag_card_onto_folder(DUMP, "Bases");
        app.board().expect_in_zone("Bases", &[DUMP], "it is filed again");
    });

    step("« File into » is the keyboard's twin", || {
        app.selection().tick(DUMP);
        app.selection().move_to("Reports");
        app.expect(
            |s| s.zone_cards("Reports").iter().any(|card| card == DUMP),
            "the note is in the other zone",
        );
        app.notes().undo();
        app.board().expect_in_zone("Bases", &[DUMP], "and back");
        app.selection().clear();
    });

    step("a zone's cards are ticked together", || {
        app.board().tick_zone("Bases");
        app.selection().expect(1, "its card is ticked");
        app.selection().clear();
    });

    step("a zone is moved, then widened, and keeps its notes", || {
        let before = app.board().place_of("Bases");
        app.board().move_zone("Bases");
        app.expect(
            |s| {
                s.zone_place("Bases")
                    .is_some_and(|now| now.moved_from(before) && now.as_wide_as(before))
            },
            "the zone is elsewhere, of the same size",
        );
        let moved = app.board().place_of("Bases");
        app.board().widen_zone("Bases");
        app.expect(
            |s| {
                s.zone_place("Bases")
                    .is_some_and(|now| now.width > moved.width + 100.0 && !now.moved_from(moved))
            },
            "the zone is wider, where it was",
        );
        app.board().expect_in_zone("Bases", &[DUMP], "its note is in it");
    });

    step("a folder is drawn on the ground", || {
        app.board().draw_folder("Sketches");
        app.expect_eq(Screen::zones, ["Bases", "Reports", "Sketches"], "it is a zone of the board");
    });

    step("« Align » and the other arrangements are taken back", || {
        app.board().align();
        let aligned = app.board().place_of("Bases");
        app.board().reorganise();
        app.expect(
            |s| s.zone_place("Bases").is_some_and(|now| now != aligned),
            "everything is put back in order",
        );
        app.notes().expect_undo_offered("the bar offers it back");
        app.notes().undo();
        app.expect_eq(|s| s.zone_place("Bases"), Some(aligned), "the hand's own is back");
    });

    step("a search dims what it leaves out", || {
        app.notes().search("pg_dump");
        app.expect(|s| s.dimmed(QUERY), "the other note is dimmed");
        app.notes().clear_search();
    });

    step("a relaunch finds the layout, and the view of each space", || {
        let left = app.board().place_of("Bases");
        app.relaunch_and_unlock();
        app.expect(Screen::board_shown, "the board is back");
        app.expect_eq(|s| s.zone_place("Bases"), Some(left), "its zones are as they were");
        let samples = app.rail().other_space(SPACE);
        app.rail().show_space(&samples);
        app.expect(Screen::list_shown, "the other space is a list");
        app.rail().show_space(SPACE);
        app.expect(Screen::board_shown, "this one is a board again");
    });
}

fn a_folder_opened(app: &mut App) {
    step("empty, a folder offers the card a note is made from", || {
        app.board().open_zone("Sketches");
        app.expect_eq(Screen::folder_open, "Sketches", "the breadcrumb names it");
        app.expect(Screen::ghost, "the card offers a note");
        app.notes().write_from_the_ghost(INDEX, "CREATE INDEX;");
        app.notes().leave_folder();
        app.board()
            .expect_in_zone("Sketches", &[INDEX], "the note made inside is filed there");
    });

    step("a folder that holds folders is a board one level down", || {
        app.rail().new_sub_folder("Bases", "Indexes");
        app.board().open_zone("Bases");
        app.expect_eq(Screen::folder_open, "Bases", "the breadcrumb names it");
        app.expect_eq(Screen::zones, ["Indexes"], "its sub-folder is the one zone");
        app.notes().write_snippet(CACHE, "SELECT ratio;");
        app.expect_eq(Screen::loose, [CACHE, DUMP], "its notes are beside it");
    });

    step("Esc gives the search back, then leaves the folder", || {
        app.notes().search("ratio");
        app.press(Shortcut::Escape);
        app.expect(|s| s.search().is_empty(), "the search is given back");
        app.expect_eq(Screen::folder_open, "Bases", "the folder is still open");
        app.press(Shortcut::Escape);
        app.expect(|s| s.folder_open().is_empty(), "the space's board is back");
        app.expect(|s| s.zone_place("Bases").is_some(), "its zones are there");
    });
}

fn a_space_deleted(app: &mut App) {
    step("deleting a space asks where its notes go, and moves them", || {
        app.rail().open_space_panel(SPACE);
        app.expect(Screen::space_notes_go_somewhere, "the panel says where they would go");
        app.capture("space-panel");
        app.rail().delete_space();
        app.expect_eq(|s| s.spaces().len(), 1, "one space is left");
        app.rail().show_all_spaces();
        app.notes().expect_card(QUERY, "its notes are in the other one");
        app.notes().expect_card(Sample::Welcome, "with those it already had");
    });
}
