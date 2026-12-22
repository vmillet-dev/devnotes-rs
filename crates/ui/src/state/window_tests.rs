//! What the palette, the menus and the editor's files change, without a window.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use engine::notes::kind::NoteKind;
use platform::desktop::Opener;
use platform::dialog::{Fixed, NoDialog};

use super::Area;
use super::attachments::Asked as Attach;
use super::held::{Held, held};
use crate::action::{Action, AppAction, GlobalAction};
use crate::notes::{Action as Notes, Editing, bench};
use crate::palette::Asked;
use crate::palette::commands::Command;
use crate::palette::options::Chosen;
use crate::testing;
use crate::titlebar::Action as Menu;

fn with_a_note() -> (Held, String) {
    let (backend, profile) = testing::unlocked();
    let id = testing::note(&backend, "psql").id.clone();
    (held((backend, profile)), id)
}

// The palette

fn choose(held: &mut Held, chosen: Chosen) {
    held.state.palette.open(&held.backend, false);
    held.settle();
    held.apply(Action::Palette(Asked::Choose(chosen)));
    assert!(!held.state.palette.is_open(), "chosen, it closes");
}

#[test]
fn what_is_chosen_in_the_palette_shows_its_area() {
    for (chosen, from, shown) in [
        (Chosen::Command(Command::Area(Area::Tools)), Area::Notes, Area::Tools),
        (Chosen::Command(Command::Area(Area::Notes)), Area::Http, Area::Notes),
        (Chosen::Command(Command::Request), Area::Notes, Area::Http),
        (Chosen::Tool("uuid"), Area::Notes, Area::Tools),
        (Chosen::Command(Command::Folder), Area::Tools, Area::Notes),
        (Chosen::Create("psql".to_owned()), Area::Http, Area::Notes),
        (Chosen::Command(Command::Preferences), Area::Http, Area::Http),
        (Chosen::Command(Command::Shortcuts), Area::Tools, Area::Tools),
    ] {
        let (mut held, _) = with_a_note();
        held.state.settings.area = from;
        choose(&mut held, chosen.clone());
        assert_eq!(held.state.settings.area, shown, "{chosen:?}");
    }
}

#[test]
fn a_note_chosen_in_the_palette_opens() {
    let (mut held, id) = with_a_note();
    choose(&mut held, Chosen::Note(id.clone()));

    assert_eq!(held.state.editor.open_id(), Some(id.as_str()));
}

#[test]
fn a_kind_chosen_in_the_palette_is_a_draft_of_it() {
    for kind in [NoteKind::Snippet, NoteKind::Note, NoteKind::Checklist, NoteKind::Calc] {
        let (mut held, _) = with_a_note();
        choose(&mut held, Chosen::Command(Command::Create(kind)));
        let opened = held.state.editor.opened().unwrap();
        assert!(opened.is_draft());
        assert_eq!(opened.note().unwrap().kind, kind);
    }
}

#[test]
fn what_was_typed_in_the_palette_is_the_title_of_the_note_made_of_it() {
    let (mut held, _) = with_a_note();
    choose(&mut held, Chosen::Create("pg_dump".to_owned()));

    assert_eq!(held.state.editor.opened().unwrap().note().unwrap().title, "pg_dump");
}

#[test]
fn a_space_chosen_in_the_palette_is_the_one_shown() {
    let (mut held, id) = with_a_note();
    let space = held.note(&id).space_id.clone();
    held.notes(Notes::ChooseSpace(None));
    choose(&mut held, Chosen::Space(space.clone()));

    assert_eq!(held.state.spaces.active_space(), Some(space.as_str()));
}

#[test]
fn a_request_asked_of_the_palette_is_a_draft_in_its_tab() {
    let (mut held, _) = with_a_note();
    choose(&mut held, Chosen::Command(Command::Request));

    assert!(held.state.http.tabs().active().is_some());
}

#[test]
fn a_copy_asked_of_the_palette_closes_it_and_is_said() {
    let (mut held, id) = with_a_note();
    held.state.palette.open(&held.backend, false);
    held.settle();
    held.apply(Action::Palette(Asked::Copy(id)));

    assert!(!held.state.palette.is_open());
    assert!(held.done().unwrap().contains("psql"));
}

#[test]
fn a_copy_is_not_said_to_a_person_who_asked_not_to_be_told() {
    let (mut held, id) = with_a_note();
    held.state.settings.copy_confirmation = false;
    held.notes(Notes::Copy(id));

    assert_eq!(held.done(), None);
    assert_eq!(held.failed(), None);
}

#[test]
fn a_drawing_cannot_be_copied_as_text_and_says_so() {
    let (backend, profile) = testing::unlocked();
    let space = bench::space(&backend, "Home");
    let mut draft = testing::snippet(space.id, "plan".to_owned());
    draft.kind = NoteKind::Drawing;
    draft.content = r#"{"version":1,"scene":{"objects":[]}}"#.to_owned();
    let id = engine::db::run_here(backend.engine(), move |engine| engine::notes::create_note(engine, draft))
        .unwrap()
        .id
        .clone();
    let mut held = held((backend, profile));
    held.notes(Notes::Copy(id));

    assert_eq!(held.state.status.latest().unwrap().1.key, i18n::keys::notes::DRAWING_NOT_COPIED);
}

// The menus

#[test]
fn an_export_of_a_space_or_of_a_selection_needs_one() {
    let (mut held, _) = with_a_note();
    held.notes(Notes::ChooseSpace(None));
    for menu in [Menu::ExportSpace, Menu::ExportSelection, Menu::CopyMarkdown] {
        held.apply(Action::Menu(menu));
        assert!(!held.state.transfer.is_busy());
        assert_eq!(held.done(), None);
    }
}

#[test]
fn the_notes_ticked_are_shared_as_markdown() {
    let (mut held, id) = with_a_note();
    held.notes(Notes::Check(id));
    held.apply(Action::Menu(Menu::CopyMarkdown));

    assert_eq!(held.state.status.latest().unwrap().1.key, i18n::keys::file::COPIED);
}

#[test]
fn a_panel_of_the_menus_opens_once_and_closes() {
    use crate::titlebar::about_menu::{self, Panel};
    let (mut held, _) = with_a_note();
    held.apply(Action::Menu(Menu::OpenHelp(Panel::Sheet)));
    assert!(held.state.dialogs.is_open(about_menu::id()));
    held.apply(Action::Menu(Menu::CloseHelp));
    assert!(!held.state.dialogs.is_open(about_menu::id()));

    held.apply(Action::Menu(Menu::OpenLibraries));
    assert!(held.state.dialogs.is_open(crate::titlebar::libraries::id()));
    held.apply(Action::Menu(Menu::Libraries(crate::titlebar::libraries::Ask::Close)));
    assert_eq!(held.state.dialogs.top(), None);
}

/// The draft is dropped, whatever it held.
#[test]
fn the_preferences_discarded_change_nothing() {
    use crate::titlebar::preferences::{self, Ask};
    let (mut held, _) = with_a_note();
    let before = held.state.settings.clone();
    held.apply(Action::Menu(Menu::OpenPreferences));
    assert!(held.state.dialogs.is_open(preferences::id()));

    held.apply(Action::Menu(Menu::Preferences(Ask::Discard)));
    assert_eq!(held.state.settings, before);
    assert!(!held.state.dialogs.is_open(preferences::id()));
    assert_eq!(held.state.titlebar_view.previewed(), None);
}

#[test]
fn a_look_chosen_and_the_rail_put_away_are_kept_for_the_next_launch() {
    let (mut held, _) = with_a_note();
    let shown = held.state.settings.rail_shown;
    held.apply(Action::App(AppAction::ToggleRail));
    held.apply(Action::App(AppAction::SetRailWidth(300)));
    held.apply(Action::App(AppAction::SetHistoryWidth(420)));
    held.apply(Action::App(AppAction::SetEditorPanelWidth(600)));

    let settings = &held.state.settings;
    assert_eq!(settings.rail_shown, !shown);
    assert_eq!(
        (settings.rail_width, settings.history_list_width, settings.editor_panel_width),
        (300, 420, 600)
    );
    let written = crate::services::preferences::Preferences::read(
        &held.profile.path().join(engine::layout::PREFERENCES),
    );
    assert_eq!(&crate::services::settings::Settings::read(&written), settings);
}

#[test]
fn what_is_said_is_dismissed_by_its_number() {
    let (mut held, id) = with_a_note();
    held.notes(Notes::Copy(id));
    let (number, _) = held.state.status.latest().unwrap();
    held.apply(Action::App(AppAction::DismissStatus(number + 1)));
    assert!(held.done().is_some());

    held.apply(Action::App(AppAction::DismissStatus(number)));
    assert_eq!(held.done(), None);
}

// From outside the window

#[derive(Clone)]
struct Clip(String);

impl platform::clipboard::Clipboard for Clip {
    fn html(&self) -> Option<String> {
        None
    }

    fn text(&self) -> Option<String> {
        Some(self.0.clone())
    }
}

/// Code makes a snippet, prose a Note, and either is written at once.
#[test]
fn a_capture_is_a_note_of_what_the_clipboard_holds() {
    for (text, kind) in [
        ("SELECT id, title FROM notes WHERE pinned = 1 ORDER BY id;", NoteKind::Snippet),
        ("Penser à rappeler le support demain matin.", NoteKind::Note),
    ] {
        let (mut held, _) = with_a_note();
        held.state.clipboard = Arc::new(Clip(text.to_owned()));
        held.apply(Action::Global(GlobalAction::Capture));

        let opened = held.state.editor.opened().unwrap();
        assert!(!opened.is_draft());
        assert_eq!((opened.note().unwrap().kind, opened.note().unwrap().content.as_str()), (kind, text));
    }
}

#[test]
fn a_capture_of_nothing_opens_nothing() {
    let (mut held, _) = with_a_note();
    held.apply(Action::Global(GlobalAction::Capture));
    held.state.clipboard = Arc::new(Clip("  \n".to_owned()));
    held.apply(Action::Global(GlobalAction::Capture));

    assert!(!held.state.editor.is_open());
    assert_eq!(held.shown(), ["psql"]);
}

#[test]
fn a_capture_before_the_library_is_open_is_left_alone() {
    let (backend, profile) = testing::backend();
    let mut held = held((backend, profile));
    held.state.clipboard = Arc::new(Clip("words".to_owned()));
    held.apply(Action::Global(GlobalAction::Capture));

    assert!(!held.state.editor.is_open());
}

// The files of a note

#[derive(Clone, Default)]
struct Opened(Arc<Mutex<Vec<PathBuf>>>);

impl Opener for Opened {
    fn open(&self, path: &Path) -> std::io::Result<()> {
        self.0.lock().unwrap().push(path.to_owned());
        Ok(())
    }
}

/// A note open with `plan.txt` attached, and where the test writes.
fn with_a_file() -> (Held, String, tempfile::TempDir) {
    let (mut held, id) = with_a_note();
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("plan.txt");
    std::fs::write(&file, "the plan").unwrap();
    held.notes(Notes::OpenNote(id));
    attach(&mut held, Attach::Dropped(vec![file]));
    let attached = held.state.attachments.list()[0].id.clone();
    (held, attached, directory)
}

fn attach(held: &mut Held, asked: Attach) {
    held.notes(Notes::Editor(Editing::Attachment(asked)));
}

#[test]
fn a_file_dropped_on_a_note_is_attached_to_it() {
    let (held, _, _directory) = with_a_file();
    let names: Vec<&str> = held
        .state
        .attachments
        .list()
        .iter()
        .map(|file| file.file_name.as_str())
        .collect();

    assert_eq!(names, ["plan.txt"]);
    assert!(!held.state.attachments.is_busy());
}

#[test]
fn a_file_picked_is_attached_and_a_dialog_cancelled_attaches_none() {
    let (mut held, _, directory) = with_a_file();
    let other = directory.path().join("other.txt");
    std::fs::write(&other, "other").unwrap();
    held.state.dialog = Arc::new(NoDialog);
    attach(&mut held, Attach::Pick);
    assert_eq!(held.state.attachments.list().len(), 1);

    held.state.dialog = Arc::new(Fixed(other));
    attach(&mut held, Attach::Pick);
    assert_eq!(held.state.attachments.list().len(), 2);
}

#[test]
fn a_file_that_is_not_there_is_not_attached_and_says_so() {
    let (mut held, _, directory) = with_a_file();
    attach(&mut held, Attach::Dropped(vec![directory.path().join("gone.txt")]));

    assert_eq!(held.state.attachments.list().len(), 1);
    assert!(held.failed().is_some());
}

#[test]
fn an_attachment_is_saved_where_the_dialog_says() {
    let (mut held, id, directory) = with_a_file();
    let copy = directory.path().join("copy.txt");
    held.state.dialog = Arc::new(Fixed(copy.clone()));
    attach(&mut held, Attach::Save(id));

    assert_eq!(std::fs::read_to_string(copy).unwrap(), "the plan");
    assert!(held.done().is_some());
}

#[test]
fn a_save_cancelled_or_of_no_attachment_says_nothing() {
    let (mut held, id, directory) = with_a_file();
    held.state.dialog = Arc::new(NoDialog);
    attach(&mut held, Attach::Save(id));
    held.state.dialog = Arc::new(Fixed(directory.path().join("copy.txt")));
    attach(&mut held, Attach::Save("gone".to_owned()));

    assert!(!directory.path().join("copy.txt").exists());
    assert_eq!(held.failed(), None);
}

#[test]
fn a_save_that_cannot_be_written_is_said() {
    let (mut held, id, directory) = with_a_file();
    held.state.dialog = Arc::new(Fixed(directory.path().join("plan.txt").join("copy.txt")));
    attach(&mut held, Attach::Save(id));

    assert!(held.failed().is_some());
}

#[test]
fn an_attachment_is_handed_to_the_desktop_and_a_refusal_is_said() {
    let (mut held, id, _directory) = with_a_file();
    attach(&mut held, Attach::Open(id.clone()));
    assert_eq!(held.state.errors.notice().unwrap().key, i18n::keys::errors::ATTACHMENT_OPEN_FAILED);

    let opened = Opened::default();
    held.state.opener = Arc::new(opened.clone());
    attach(&mut held, Attach::Open(id));
    let paths = opened.0.lock().unwrap();
    assert_eq!(paths.len(), 1);
    assert_eq!(std::fs::read_to_string(&paths[0]).unwrap(), "the plan");
}

#[test]
fn a_picture_attached_is_shown_at_once_until_it_is_removed() {
    let (mut held, _, directory) = with_a_file();
    let picture = directory.path().join("plan.png");
    image::RgbaImage::from_pixel(4, 4, image::Rgba([240, 160, 40, 255]))
        .save(&picture)
        .unwrap();
    attach(&mut held, Attach::Dropped(vec![picture]));
    let mut listed = held.state.attachments.list().iter();
    let id = listed.find(|file| file.file_name == "plan.png").unwrap().id.clone();
    assert_eq!(held.state.attachments.preview_id(), Some(id.as_str()));
    attach(&mut held, Attach::Zoom(true));
    assert_eq!(held.state.attachments.zoomed().unwrap().0, "plan.png");

    attach(&mut held, Attach::Remove(id));
    assert_eq!(held.state.attachments.list().len(), 1);
    assert_eq!(held.state.attachments.preview_id(), None);
    assert!(held.state.attachments.zoomed().is_none());
}

/// Anything else is opened, not shown.
#[test]
fn a_text_has_no_preview() {
    let (mut held, id, _directory) = with_a_file();
    attach(&mut held, Attach::TogglePreview(id));

    assert_eq!(held.state.attachments.preview_id(), None);
}

#[test]
fn what_is_refused_about_a_file_is_said() {
    let asked: [fn(String) -> Attach; 3] = [Attach::Open, Attach::Save, Attach::Remove];
    for asked in asked {
        let (mut held, id, directory) = with_a_file();
        held.state.dialog = Arc::new(Fixed(directory.path().join("copy.txt")));
        held.close_library();
        attach(&mut held, asked(id.clone()));
        assert!(held.failed().is_some(), "{:?}", asked(id));
    }
}

// The editor

#[test]
fn a_note_that_cannot_be_read_closes_the_editor_and_says_so() {
    let (mut held, _) = with_a_note();
    held.notes(Notes::OpenNote("gone".to_owned()));

    assert!(!held.state.editor.is_open());
    assert!(held.failed().is_some());
}

/// What was typed stays on screen: nothing says it is written.
#[test]
fn a_draft_that_cannot_be_written_says_so_and_stays_a_draft() {
    let (mut held, _) = with_a_note();
    held.notes(Notes::NewNote(Some(NoteKind::Snippet)));
    held.close_library();
    let session = held.state.editor.opened().unwrap().session;
    let edit = super::editor::Edit { title: Some("typed".to_owned()), ..Default::default() };
    held.notes(Notes::Editor(Editing::Save { session, edit }));

    assert!(held.failed().is_some());
    assert!(held.state.editor.opened().unwrap().is_draft());
}

/// Refused while it was typed, it is not taken for written: the next save sends it again.
#[test]
fn what_is_refused_while_typing_is_said_and_still_to_be_written() {
    let (mut held, id) = with_a_note();
    held.notes(Notes::OpenNote(id));
    held.close_library();
    let session = held.state.editor.opened().unwrap().session;
    let edit = super::editor::Edit { title: Some("typed".to_owned()), ..Default::default() };
    held.state.editor.save_ahead(&held.backend, session, edit);
    assert!(held.state.editor.is_ahead());
    held.settle();

    assert!(held.failed().is_some());
    assert!(!held.state.editor.is_ahead());
}

/// What the editor sends as it closes, in one frame.
fn close_with(held: &mut Held, title: &str) {
    let session = held.state.editor.opened().unwrap().session;
    let edit = super::editor::Edit { title: Some(title.to_owned()), ..Default::default() };
    for asked in [Editing::Save { session, edit }, Editing::Close] {
        held.state.act(Action::Notes(Notes::Editor(asked)), &held.ctx, &held.backend);
    }
    held.settle();
}

#[test]
fn a_note_closes_once_what_it_wrote_has_answered() {
    let (mut held, id) = with_a_note();
    held.notes(Notes::OpenNote(id.clone()));

    close_with(&mut held, "renamed");

    assert!(!held.state.editor.is_open());
    assert_eq!(held.note(&id).title, "renamed");
}

/// The text is on screen still, as what is said of it: nothing else opens over it.
#[test]
fn a_note_whose_last_save_is_refused_stays_open_and_the_next_one_waits_no_more() {
    let (mut held, id) = with_a_note();
    held.notes(Notes::OpenNote(id.clone()));
    held.notes(Notes::OpenNote("another".to_owned()));
    held.close_library();

    close_with(&mut held, "an hour of work");

    assert!(held.failed().is_some());
    assert_eq!(held.state.editor.open_id(), Some(id.as_str()));
    assert!(held.state.editor_next.is_none());
}

/// Told once, the person who quits again with the text still refused is let out.
#[test]
fn a_quit_is_held_back_once_by_a_refused_save() {
    let (mut held, id) = with_a_note();
    held.notes(Notes::OpenNote(id));
    held.close_library();
    for stays in [true, false] {
        held.state.quitting = true;
        assert!(!held.state.may_close(), "a note open closes first");

        close_with(&mut held, "an hour of work");

        assert_eq!((held.state.editor.is_open(), held.state.quitting), (stays, !stays));
    }
}

#[test]
fn an_edit_of_a_note_closed_since_or_of_nothing_is_left_alone() {
    let (mut held, id) = with_a_note();
    held.notes(Notes::OpenNote(id.clone()));
    let session = held.state.editor.opened().unwrap().session;
    let save = |held: &mut Held, session, edit| held.notes(Notes::Editor(Editing::Save { session, edit }));

    let launched = held.backend.launched();
    save(&mut held, session, super::editor::Edit::default());
    assert_eq!(held.backend.launched(), launched, "nothing left, nothing asked");
    let edit = super::editor::Edit { title: Some("late".to_owned()), ..Default::default() };
    save(&mut held, session + 7, edit);
    assert_eq!(held.note(&id).title, "psql");
}

#[test]
fn a_step_past_the_first_or_the_last_card_stays_where_it_is() {
    let (mut held, id) = with_a_note();
    held.notes(Notes::Editor(Editing::Step(1)));
    assert!(!held.state.editor.is_open());
    held.notes(Notes::OpenNote(id.clone()));
    for by in [1, -1] {
        held.notes(Notes::Editor(Editing::Step(by)));
        assert_eq!(held.state.editor.open_id(), Some(id.as_str()));
    }
}
