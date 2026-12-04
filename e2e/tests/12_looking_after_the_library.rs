//! Journey 12, « Looking after the library »: its phrase changed, a copy put back, a damaged file
//! set aside and a forgotten phrase, none of what it sets aside readable. It ends on a profile with
//! no library.

use e2e::{App, PASSPHRASE, Sample, step};

const NEXT: &str = "a second end-to-end passphrase";
const LATER: &str = "Written after the copy";

#[test]
fn looking_after_the_library() {
    let mut app = App::open("12_looking_after_the_library");
    app.window().widen();

    step("a copy is taken at the first launch of the day, and no other", || {
        app.relaunch_and_unlock();
        app.window().widen();
        app.security().open_copies();
        app.expect_eq(|s| s.copies().len(), 1, "the launch's copy is listed");
        app.capture("copies");
        app.prefs().close();
        app.relaunch_and_unlock();
        app.window().widen();
        app.security().open_copies();
        app.expect_eq(|s| s.copies().len(), 1, "a second launch took no other");
        app.prefs().close();
    });

    step("the passphrase is changed, and the session carries on", || {
        app.security().ask_change();
        app.security().try_change("not the current one", NEXT);
        app.expect(|s| !s.phrase_change_problem().is_empty(), "a wrong phrase changes nothing");
        app.security().try_change(PASSPHRASE, NEXT);
        app.security().expect_changed("the phrase is changed");
    });

    step("after a quit, the old phrase is refused and the new one opens", || {
        app.relaunch();
        app.gate().try_phrase(PASSPHRASE);
        app.gate().expect_wrong_phrase("the old phrase is refused");
        app.gate().unlock(NEXT);
        app.window().widen();
    });

    step("the copy taken before the change is put back, what it replaces set aside", || {
        let gone = app.notes().title_of(Sample::SnippetToFormat);
        app.notes().delete_from_the_keyboard(&gone);
        app.notes().dismiss_undo();
        app.notes().clear_search();
        app.trash().open();
        app.trash().empty();
        app.trash().close();
        app.notes().write_snippet(LATER, "echo later");
        app.security().open_copies();
        app.security().ask_restore();
        app.capture("restore");
        app.security().cancel_restore();
        app.security().ask_restore();
        app.security().confirm_restore();
        app.expect(
            |s| s.toasts().iter().any(|toast| toast.contains("replaced")),
            "the place of the library it replaced is told",
        );
        app.capture("restored");
    });

    step("the copy opens with the new phrase, the library as it was", || {
        app.gate().unlock(NEXT);
        app.window().widen();
        app.notes().expect_samples("the note erased is back, what came after is gone");
    });

    step("a damaged database is said, set aside, and the phrase unchanged", || {
        app.relaunch_damaged();
        app.gate().try_phrase(NEXT);
        app.expect(|s| s.gate().damaged && !s.unlocked(), "the gate says so, and starts nothing on it");
        app.capture("damaged");
        app.gate().set_aside();
        app.expect(|s| s.toasts().iter().any(|toast| toast.contains("damaged")), "its place is told");
        app.gate().unlock(NEXT);
        app.notes().expect_samples("a fresh library opens");
    });

    step("a forgotten phrase archives the library, and the gate asks for a new one", || {
        app.relaunch();
        app.gate().forget();
        app.capture("forgotten");
        app.gate().keep_trying();
        app.gate().forget();
        app.gate().archive();
        app.expect(|s| s.gate().confirmation && !s.unlocked(), "a new library would begin");
        app.expect(
            |s| s.toasts().iter().any(|toast| toast.contains("archived")),
            "the place of the old one is told",
        );
    });

    step("what was set aside reads nothing of what was written, nor either phrase", || {
        app.while_closed(|disk| {
            let written = [LATER, "echo later", PASSPHRASE, NEXT];
            disk.expect_nowhere(&written, "the libraries replaced, damaged and archived stay sealed");
        });
    });

    app.quit();
}
