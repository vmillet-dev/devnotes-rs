//! Journey 5, « Finding things »: searched, filtered, sorted and grouped, by its tags, and several
//! notes at once. In a space of its own: the samples are in the machine's language.

use e2e::{App, FilterMenu, GroupBy, Key, Kind, QuickFilter, Screen, Shortcut, SortBy, step};

const DEPLOY: &str = "Déploiement";
const LIST: &str = "Before release";
const QUERY: &str = "Alpha query";
const PLAN: &str = "Zulu plan";

#[test]
fn finding() {
    let mut app = App::open("05_finding");
    app.window().widen();
    four_notes(&mut app);

    searching(&mut app);
    filtering(&mut app);
    sorting(&mut app);
    by_its_tags(&mut app);
    several_at_once(&mut app);

    app.quit();
}

fn four_notes(app: &mut App) {
    step("four notes to find, in a space of their own", || {
        app.rail().new_space("Work");
        app.press(Shortcut::NewSnippet);
        app.editor().type_title(DEPLOY);
        app.editor().type_code("kubectl apply -f api.yaml");
        app.editor().type_context("runbooks/zanzibar.md");
        app.editor().add_tag("quokka");
        app.editor().close();
        app.press(Shortcut::NewTodoList);
        app.editor().type_title(LIST);
        app.todo().add("warn the walrus");
        app.editor().add_tag("quokka");
        app.editor().choose_due_tomorrow();
        app.editor().close();
        app.press(Shortcut::NewSnippet);
        app.editor().type_title(QUERY);
        app.editor().choose_language("sql");
        app.editor().type_code("select 1");
        app.editor().add_tag("narwhal");
        app.editor().close();
        app.notes().write_note(PLAN, "one thing after another");
        app.notes().go_to_card(PLAN);
        app.press(Shortcut::CardKey(Key::P));
        app.notes().go_to_card(QUERY);
        app.press(Shortcut::CardKey(Key::Num4));
        // Esc would take it back while the bar offers to.
        app.notes().dismiss_undo();
        app.notes().clear_search();
        app.notes().expect_cards(4, "the four notes are cards");
    });
}

fn searching(app: &mut App) {
    step("Ctrl+K goes to the search, which reads words without their accents", || {
        app.press(Shortcut::Search);
        app.expect(Screen::search_has_keyboard, "the search has the keyboard");
        app.type_text("deploiement");
        app.notes().expect_cards(1, "one note answers");
        app.notes().expect_card(DEPLOY, "it is the one with the accents");
    });

    step("a word of a list, of a context and of a tag is found, and quoted on the card", || {
        for (word, note, quoted) in [
            ("walrus", LIST, "warn the walrus"),
            ("zanzibar", DEPLOY, "zanzibar"),
            ("quokk", DEPLOY, "quokka"),
        ] {
            app.notes().search(word);
            app.expect(
                |s| s.search_quoted() && s.card(note).is_some_and(|card| card.says(quoted)),
                "the card quotes the words found",
            );
        }
    });

    step("nothing found says so", || {
        app.notes().search("zz nothing is called this");
        app.expect(Screen::nothing_found, "the cards give way to a sentence");
        app.notes().clear_search();
        app.notes().expect_cards(4, "every note is back");
    });
}

fn filtering(app: &mut App) {
    step("« All », « Pinned » and « Untriaged » keep what they say", || {
        app.notes().filter(QuickFilter::Pinned);
        app.notes().expect_order(&[PLAN], "the pinned note is alone");
        app.notes().filter(QuickFilter::Untriaged);
        app.notes().expect_order(&[LIST], "the note with a due date is alone");
        app.notes().filter(QuickFilter::All);
        app.notes().expect_cards(4, "every note is back");
    });

    step("several values of one menu add up, and it says how many are ticked", || {
        app.filters().flip_band();
        app.filters().open(FilterMenu::Type);
        app.filters().tick_kind(Kind::Note);
        app.notes().expect_cards(1, "the Note is alone");
        app.filters().tick_kind(Kind::TodoList);
        app.notes().expect_cards(2, "the list joins it");
        app.expect(|s| s.filter_menu(FilterMenu::Type).contains('2'), "the menu says two");
        app.capture("filters");
        app.filters().close_menu();
        app.expect_eq(Screen::filters_ticked, 2, "the band says two");
        app.filters().clear();
        app.notes().expect_cards(4, "every note is back");
    });

    step("the other menus narrow too", || {
        app.filters().open(FilterMenu::Priority);
        app.filters().tick_urgent();
        app.notes().expect_order(&[QUERY], "the urgent note is alone");
        app.filters().close_menu();
        app.filters().clear();
        app.filters().open(FilterMenu::Tags);
        app.filters().tick_tag("quokka");
        app.notes().expect_cards(2, "the two notes with the tag are left");
        app.filters().close_menu();
        app.filters().open(FilterMenu::Format);
        app.filters().tick_format("SQL");
        app.expect(Screen::nothing_found, "none of the two is in that format");
        app.filters().close_menu();
    });

    step("« Clear the filters » removes them with the search", || {
        app.notes().search("alpha");
        app.filters().clear();
        app.expect(|s| s.search().is_empty(), "the search is empty");
        app.expect(|s| s.filters_ticked() == 0 && !s.filters_to_clear(), "no value is ticked");
        app.notes().expect_cards(4, "every note is back");
        app.filters().flip_band();
    });
}

fn sorting(app: &mut App) {
    step("sorted by title in one list, the pinned one first, or not", || {
        app.filters().group_by(GroupBy::Nothing);
        app.filters().sort_by(SortBy::Title);
        app.notes()
            .expect_order(&[PLAN, QUERY, LIST, DEPLOY], "the pinned one comes first");
        app.expect(|s| s.sections() <= 1, "the cards are in one list");
        app.filters().flip_pinned_first();
        app.notes()
            .expect_order(&[QUERY, LIST, DEPLOY, PLAN], "the titles alone decide");
    });

    step("sorted by date, by priority and by format", || {
        app.filters().sort_by(SortBy::Priority);
        app.expect(|s| s.cards().first().is_some_and(|card| card.is(QUERY)), "the urgent one comes first");
        app.filters().sort_by(SortBy::Format);
        app.expect(|s| s.cards().first().is_some_and(|card| card.is(QUERY)), "the snippets come first");
        app.filters().sort_by(SortBy::Modified);
        app.expect(
            |s| s.cards().first().is_some_and(|card| card.is(PLAN)),
            "the last one written comes first",
        );
    });

    step("grouped by date, priority and format", || {
        for grouping in [GroupBy::Date, GroupBy::Priority, GroupBy::Format] {
            app.filters().group_by(grouping);
            app.expect(|s| s.sections() > 1, "the cards are under headings");
        }
    });

    step("the choice comes back after a relaunch", || {
        app.filters().group_by(GroupBy::Nothing);
        app.filters().sort_by(SortBy::Title);
        app.relaunch_and_unlock();
        app.notes()
            .expect_order(&[QUERY, LIST, DEPLOY, PLAN], "the order is the one chosen");
        app.expect(|s| s.sections() <= 1, "the cards are in one list");
    });
}

fn by_its_tags(app: &mut App) {
    step("a tag is renamed on all its notes, once it has said which", || {
        app.filters().flip_band();
        app.filters().open(FilterMenu::Tags);
        app.filters().manage_tags();
        app.tags().tick("quokka");
        app.tags().ask_rename("wombat");
        app.expect(|s| s.tag_question().contains('2'), "two notes wear it");
        app.capture("tags");
        app.tags().give_up();
        app.expect(
            |s| s.managed_tags().is_some_and(|tags| tags.iter().any(|tag| tag == "quokka")),
            "given up, the tag is as it was",
        );
        app.tags().ask_rename("wombat");
        app.tags().confirm();
        app.expect(
            |s| s.managed_tags().is_some_and(|tags| tags.iter().any(|tag| tag == "wombat")),
            "the tag has its new name",
        );
        app.expect(
            |s| s.managed_tags().is_some_and(|tags| !tags.iter().any(|tag| tag == "quokka")),
            "the former one is gone",
        );
    });

    step("it is corrected in case alone", || {
        app.tags().tick("wombat");
        app.tags().ask_rename("Wombat");
        app.tags().confirm();
        app.expect(
            |s| s.managed_tags().is_some_and(|tags| tags.iter().any(|tag| tag == "Wombat")),
            "the tag is spelt as it was typed",
        );
    });

    step("onto an existing tag, it merges", || {
        app.tags().tick("narwhal");
        app.tags().ask_rename("Wombat");
        app.tags().confirm();
        app.expect(
            |s| s.managed_tags().is_some_and(|tags| !tags.iter().any(|tag| tag == "narwhal")),
            "one tag is left of the two",
        );
    });

    step("deleted, it leaves its notes", || {
        app.tags().tick("Wombat");
        app.tags().ask_delete();
        app.expect(|s| s.tag_question().contains('3'), "three notes wear it");
        app.tags().confirm();
        app.expect(
            |s| s.managed_tags().is_some_and(|tags| !tags.iter().any(|tag| tag == "Wombat")),
            "the tag is gone",
        );
        app.tags().close();
        app.filters().flip_band();
        app.notes().expect_cards(4, "every note stays");
    });
}

fn several_at_once(app: &mut App) {
    step("notes are ticked with X, a Ctrl-click and a Shift-click", || {
        app.notes().go_to_first_card();
        app.press(Shortcut::CardKey(Key::X));
        app.selection().expect(1, "one note is ticked");
        app.selection().ctrl_click(DEPLOY);
        app.selection().expect(2, "two are");
        app.selection().clear();
        app.notes().go_to_first_card();
        app.selection().shift_click(DEPLOY);
        app.selection().expect(3, "the three from the one with the keyboard are");
        app.capture("selection");
        app.selection().clear();
    });

    step("moved to another space, they are taken back", || {
        app.rail().new_space("Archive");
        app.rail().show_space("Work");
        app.selection().tick(QUERY);
        app.selection().tick(LIST);
        app.selection().move_to("Archive");
        app.notes().expect_undo_offered("the bar says what was done");
        app.notes().expect_cards(2, "two are left here");
        app.notes().undo();
        app.notes().expect_cards(4, "both are back");
        app.selection().clear();
    });

    step("given a priority, then a tag, they are taken back too", || {
        tick_two(app);
        app.selection().make_urgent();
        app.notes().expect_undo_offered("the bar says what was done");
        app.expect_eq(
            |s| s.cards().iter().filter(|card| card.prioritised).count(),
            3,
            "two cards more wear the priority",
        );
        app.notes().undo();
        app.expect_eq(|s| s.cards().iter().filter(|card| card.prioritised).count(), 1, "one does, as before");
        app.selection().clear();
        tick_two(app);
        app.selection().add_tag("batch");
        app.notes().expect_undo_offered("the bar says what was done");
        app.notes().dismiss_undo();
        app.selection().clear();
        app.notes().search("batch");
        app.notes().expect_cards(2, "the two notes wear the tag, and they alone");
        app.notes().clear_search();
    });

    step("sent to the trash, they are given back whole", || {
        tick_two(app);
        app.selection().delete();
        app.notes().expect_cards(2, "two are left");
        app.notes().undo();
        app.notes().expect_cards(4, "both are back");
    });

    step("Esc steps back from the selection, then the filter", || {
        app.filters().flip_band();
        app.filters().open(FilterMenu::Type);
        app.filters().tick_kind(Kind::Note);
        app.filters().close_menu();
        app.selection().tick(PLAN);
        app.press(Shortcut::Escape);
        app.expect_eq(Screen::ticked, 0, "the selection is let go");
        app.notes().expect_order(&[PLAN], "the filter is still there");
        app.press(Shortcut::Escape);
        app.notes().expect_cards(4, "the filter is gone too");
    });
}

fn tick_two(app: &mut App) {
    app.selection().tick(LIST);
    app.selection().tick(DEPLOY);
    app.selection().expect(2, "two notes are ticked");
}
