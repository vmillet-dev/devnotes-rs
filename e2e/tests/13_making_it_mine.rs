//! Journey 13, « Making it mine »: what is chosen in the preferences and seen where it acts, the
//! keys, the areas, the window, and a new version offered.

use e2e::{
    App, Area, CardKey, DefaultKind, Density, Indent, Key, Kind, Language, Page, Sample, Screen, Shortcut,
    Switch, Theme, VERSION, step,
};

#[test]
fn making_it_mine() {
    let mut app = App::open_before_an_update("13_making_it_mine");

    the_look(&mut app);
    where_they_act(&mut app);
    a_global_variable(&mut app);
    the_keys(&mut app);
    the_areas(&mut app);
    the_window(&mut app);
    what_the_about_menu_says(&mut app);

    step("*File → Quit* asks for a second click, and ends the application", || {
        app.quit_from_the_menu();
    });
}

fn the_look(app: &mut App) {
    let apart = step("the cards are measured as they stand", || app.notes().cards_apart());

    step("the theme and the density show while chosen, and Cancel takes them back", || {
        app.prefs().open();
        app.prefs().choose_theme(Theme::Dark);
        app.prefs().apply();
        app.prefs().expect_stored("theme", "dark", "what was applied is on the disk");
        let dark = app.window().theme_offered();
        app.prefs().choose_theme(Theme::Light);
        app.prefs().choose_density(Density::Compact);
        app.expect(
            |s| s.theme_offered().is_some_and(|now| now != dark),
            "the window previews the light theme",
        );
        app.expect(|s| s.cards_apart().is_some_and(|now| now < apart - 1.0), "the cards preview the density");
        app.prefs()
            .expect_stored("theme", "dark", "nothing is written before « Apply »");
        app.prefs().cancel();
        app.expect(|s| s.theme_offered().is_some_and(|now| now == dark), "the dark theme is back");
        app.expect(
            |s| s.cards_apart().is_some_and(|now| (now - apart).abs() < 1.0),
            "the cards are as far apart as before",
        );
    });

    step("« Apply » keeps them, one text a setting on the disk", || {
        app.prefs().open();
        app.prefs().choose_density(Density::Compact);
        app.prefs().apply();
        app.prefs().expect_stored("density", "compact", "the density is on the disk");
        app.prefs().expect_stored_as_texts("the file holds one text per setting");
        app.capture("preferences");
        app.prefs().close();
        app.expect(|s| s.cards_apart().is_some_and(|now| now < apart - 1.0), "the cards stand closer");
    });

    step("the language is switched by « Apply »", || {
        app.prefs().open();
        app.prefs().choose_language(Language::French);
        app.prefs().apply();
        app.expect_eq(Screen::file_menu, "Fichier", "the window speaks French");
        app.prefs().choose_language(Language::English);
        app.prefs().apply();
        app.expect_eq(Screen::file_menu, "File", "the window speaks English");
        app.prefs().expect_stored("locale", "en", "the language is on the disk");
        app.prefs().close();
    });

    step("the title bar switches the theme in one click", || {
        let dark = app.window().theme_offered();
        app.window().switch_theme();
        app.expect(|s| s.theme_offered().is_some_and(|now| now != dark), "the light theme is on");
        app.prefs().expect_stored("theme", "light", "it is kept");
    });
}

fn where_they_act(app: &mut App) {
    step("« New note » makes the kind chosen", || {
        app.prefs().change(|prefs| prefs.choose_default_kind(DefaultKind::Note));
        app.notes().new_note();
        app.editor().expect_note_open("a Note is open");
        app.editor().close();
        app.prefs().change(|prefs| prefs.choose_default_kind(DefaultKind::Snippet));
        app.notes().new_note();
        app.editor().expect_code_open("a snippet is open");
        app.editor().close();
    });

    step("a card previews as many lines as chosen", || {
        let four = app.notes().card_height();
        app.prefs().change(|prefs| prefs.choose_preview_lines(5));
        // 160 points for five lines against 140 for four, the window's scale aside.
        app.expect(
            |s| s.card_height().is_some_and(|now| (now / four - 160.0 / 140.0).abs() < 0.02),
            "the cards grew by a line",
        );
    });

    step("Tab writes what was chosen", || {
        app.prefs().change(|prefs| prefs.choose_indent(Indent::FourSpaces));
        app.notes().new_note();
        app.editor().type_code("indented");
        app.editor().go_to_start();
        app.press(Shortcut::Tab);
        app.editor().expect_code("    indented", "four spaces stand before the code");
        app.editor().close();
    });

    step("a long line is wrapped, or goes on, as chosen", || {
        let line = "echo ".repeat(60);
        app.notes().new_note();
        app.editor().type_code(&line);
        app.editor().go_to_start();
        app.editor().mark_the_row_below();
        app.expect(|s| s.editor().code.trim_end().ends_with('|'), "the line goes on past the edge");
        app.editor().close();
        app.prefs().change(|prefs| prefs.flip(Switch::WrapLines));
        app.notes().new_note();
        app.editor().type_code(&line);
        app.editor().go_to_start();
        app.editor().mark_the_row_below();
        app.expect(
            |s| {
                let code = s.editor().code;
                code.contains('|') && !code.trim_end().ends_with('|')
            },
            "the line is laid out over several rows",
        );
        app.editor().close();
    });

    step("a calculation has the decimals chosen", || {
        app.prefs().change(|prefs| prefs.choose_decimals(2));
        app.notes().new_of_kind(Kind::Calculation);
        app.editor().type_code("10 / 3");
        app.expect_eq(Screen::results, ["333"], "the result has two decimals");
        app.editor().close();
    });

    step("a copy is acknowledged, or not, as chosen", || {
        app.notes().copy(Sample::SnippetToFormat);
        app.expect(|s| !s.toasts().is_empty(), "a toast says the copy was done");
        app.notes().clear_toasts();
        app.prefs().change(|prefs| prefs.flip(Switch::CopyAcknowledged));
        app.notes().copy(Sample::ApiResponse);
        app.clipboard().expect_saying("billing", "the second one is copied");
        app.expect_still(|s| s.toasts().is_empty(), "no toast this time");
    });
}

fn a_global_variable(app: &mut App) {
    step("a global variable is offered to the fields of its name", || {
        app.prefs().open();
        app.prefs().go_to(Page::Variables);
        app.prefs().add_variable("host", "db.global");
        app.prefs().close();
        app.notes().write_snippet("Ping", "ping {{host}}");
        app.notes().copy_filled("Ping");
        app.fields().copy();
        app.clipboard()
            .expect("ping db.global", "the variable fills the field left as it was");
    });

    step("what is typed on the note comes first", || {
        app.notes().copy_filled("Ping");
        app.fields().type_value(0, "db.mine");
        app.fields().copy();
        app.clipboard().expect("ping db.mine", "the value typed is the one copied");
    });
}

fn the_keys(app: &mut App) {
    step("a key another action holds is flagged", || {
        app.prefs().open();
        app.prefs().go_to(Page::Shortcuts);
        app.prefs().take_key(CardKey::Check, Key::P);
        app.expect(|s| s.card_key_taken(CardKey::Check), "the panel says the key is taken");
    });

    step("a free key is taken, and the cards answer to it", || {
        app.prefs().take_key(CardKey::Check, Key::J);
        app.expect_eq(|s| s.card_key(CardKey::Check), "J", "the panel shows the new key");
        app.prefs().close();
        app.notes().go_to_first_card();
        app.press(Shortcut::CardKey(Key::J));
        app.selection().expect(1, "the first card is selected");
        app.press(Shortcut::Escape);
    });

    step("« Reset » goes back to the first key", || {
        app.prefs().open();
        app.prefs().go_to(Page::Shortcuts);
        app.prefs().reset_key(CardKey::Check);
        app.expect_eq(|s| s.card_key(CardKey::Check), "X", "the panel shows the first key again");
        app.prefs().close();
    });

    step("the areas' keys are read by their place, whatever is printed on them", || {
        app.press_on_another_layout(Shortcut::ToolsArea);
        app.window().expect_area(Area::Tools, "the tools are on the screen");
        app.press_on_another_layout(Shortcut::NotesArea);
        app.window().expect_area(Area::Notes, "the notes are on the screen");
    });
}

fn the_areas(app: &mut App) {
    step("each area is left as it is and found again, by its key", || {
        app.notes().search("zz nothing is called this");
        app.expect(Screen::nothing_found, "nothing answers the search");
        app.press(Shortcut::ToolsArea);
        app.tools().open("Case converter");
        app.press(Shortcut::HttpArea);
        app.http().new_draft();
        app.press(Shortcut::NotesArea);
        app.expect(Screen::nothing_found, "the search is as it was");
        app.press(Shortcut::ToolsArea);
        app.expect(|s| !s.tool_open().is_empty(), "the tool is as it was");
        app.press(Shortcut::HttpArea);
        app.expect_eq(|s| s.tabs().len(), 1, "the draft is as it was");
        app.http().close_last_tab_discarding();
    });

    step("the switch of the areas leads there too", || {
        app.window().go_to(Area::Notes);
        app.window().expect_area(Area::Notes, "the notes are on the screen");
        app.notes().clear_search();
        app.window().go_to(Area::Http);
        app.window().expect_area(Area::Http, "the HTTP area is on the screen");
        app.window().go_to(Area::Tools);
        app.window().expect_area(Area::Tools, "the tools are on the screen");
    });

    step("the side rail is put away in every area at once, and taken back", || {
        app.press(Shortcut::SideRail);
        app.expect(Screen::rail_away, "the areas' switch went up to the title bar");
        app.press(Shortcut::NotesArea);
        app.expect(Screen::rail_away, "the rail is away in the notes too");
        app.press(Shortcut::SideRail);
        app.expect(Screen::rail_shown, "the rail is back");
        app.press(Shortcut::ToolsArea);
        app.expect(Screen::rail_shown, "it is back in the tools too");
    });

    step("the window reopens on the area it was left in, as it was set", || {
        app.relaunch_and_unlock();
        app.window().expect_area(Area::Tools, "the tools are on the screen");
        app.expect_eq(Screen::file_menu, "File", "the window still speaks English");
        app.window().go_to(Area::Notes);
    });
}

/// macOS keeps its own three buttons: the steps that press the application's own say what it shows
/// instead.
fn the_window(app: &mut App) {
    if cfg!(target_os = "macos") {
        step("the window wears the system's own buttons", || {
            app.expect(|s| !s.own_window_controls(), "the application draws none of its own");
        });
        return;
    }
    let maximize = app.window().maximize_offered();

    step("maximised by its control, the window is found so at the next launch", || {
        app.window().maximize_or_restore();
        app.expect(|s| s.maximize_offered().is_some_and(|now| now != maximize), "the window is maximised");
        app.relaunch_and_unlock();
        app.expect(
            |s| s.maximize_offered().is_some_and(|now| now != maximize),
            "the window is still maximised",
        );
    });

    step("a double click on the title bar restores it, and it is found so", || {
        app.window().double_click_title_bar();
        app.expect(|s| s.maximize_offered().is_some_and(|now| now == maximize), "the window is restored");
        app.relaunch_and_unlock();
        app.expect(
            |s| s.maximize_offered().is_some_and(|now| now == maximize),
            "the window is still restored",
        );
    });

    step("minimised, it goes out of sight, and a new launch brings it back", || {
        app.window().minimize();
        app.window().start_again();
        app.window().expect_back("the window went out of sight and is back");
    });

    step("closed, with « Close to tray » off, it ends the application", || {
        app.prefs().change(|prefs| prefs.flip(Switch::CloseToTray));
        app.window().close_for_good();
        app.start_after_the_end();
    });
}

fn what_the_about_menu_says(app: &mut App) {
    step("the version, the shortcuts and the changelog are read from the menu", || {
        app.help().open_about();
        app.expect_eq(Screen::version_said, VERSION, "the version is said");
        app.help().close();
        app.help().open_shortcuts();
        app.expect(|s| s.shortcut_groups() > 1, "the shortcuts are listed, group by group");
        app.help().close();
        app.help().open_whats_new();
        app.expect(|s| s.releases_read() > 1, "the changelog is read, release by release");
        app.help().close();
    });

    step("a new version is offered, and « Later » closes the offer", || {
        app.expect(|s| s.update_known() && !s.update_offered(), "the menu says a version waits");
        app.help().check_for_updates();
        app.expect(Screen::update_offered, "the version is offered with its notes");
        app.capture("update");
        app.help().update_later();
    });

    step("« Do not offer this version again » silences it over a relaunch", || {
        app.help().check_for_updates();
        app.help().skip_update();
        app.relaunch();
        app.gate()
            .expect_no_update("the gate says nothing of it, once the check has answered");
        app.gate().unlock(e2e::PASSPHRASE);
    });

    step("asked from the menu, it is found again", || {
        app.help().check_for_updates();
        app.expect(Screen::update_offered, "the version is offered again");
        app.help().update_later();
    });
}
