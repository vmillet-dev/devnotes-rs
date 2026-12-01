//! The library's tags managed from the tag rail: a ticked tag's name filled in the field, renamed,
//! merged onto an existing tag, corrected in case alone, deleted — each said before it runs. The tags are the scenario's own, given
//! from the selection bar: the samples' are in the system's language.

use e2e::{App, step};
use egui::{Key, Modifiers};

const CARDS: usize = 6;

/// The cards at `positions` ticked from their boxes, then given `tag` from the selection bar.
fn tag(app: &mut App, positions: &[usize], tag: &str) {
    for at in positions {
        app.click_nth("note-card-check", *at);
    }
    app.eventually("the cards are ticked", |tree| {
        tree.text("selection-count")
            .is_some_and(|said| said.contains(&positions.len().to_string()))
    });
    app.fill("selection-tag", tag);
    app.press(Key::Enter, Modifiers::NONE);
    app.click("undo-dismiss");
    app.click("selection-clear");
    app.eventually("the selection is let go", |tree| {
        !tree.has("selection-count")
    });
}

fn listed(tree: &e2e::Tree, tag: &str) -> bool {
    let name = format!("#{tag}");
    tree.texts("tag-item").contains(&name)
}

fn tick(app: &mut App, tag: &str) {
    let name = format!("#{tag}");
    app.click_where("tag-item", |node| node.label() == Some(name.as_str()));
}

fn target(tree: &e2e::Tree) -> String {
    let field = tree.find("tag-target");
    field
        .and_then(|node| node.value())
        .unwrap_or_default()
        .to_owned()
}

/// The ticked tags under `into`, typed over what the field holds, proposed then confirmed.
fn rename(app: &mut App, into: &str) {
    app.fill("tag-target", "");
    app.press(Key::A, Modifiers::COMMAND);
    app.type_text(into);
    app.click("tag-apply");
    app.click("tag-confirm-apply");
}

#[test]
fn tag_manager() {
    let profile = tempfile::tempdir().unwrap();
    let mut app = App::launch("14_tag_manager", profile.path());
    app.create_library();
    app.eventually("the samples are drawn", |tree| {
        tree.count("note-card") == CARDS
    });
    tag(&mut app, &[0, 1], "staging");
    tag(&mut app, &[0], "urgent");
    tag(&mut app, &[2], "preprod");

    step(
        "the tags' menu opens the manager, which lists every tag",
        || {
            app.click("facets-toggle");
            app.click("facet-menu-tag");
            app.click("tag-manage");
            app.eventually("the scenario's tags are listed", |tree| {
                ["staging", "urgent", "preprod"]
                    .iter()
                    .all(|tag| listed(tree, tag))
            });
            assert!(
                app.tree()
                    .find("tag-apply")
                    .is_some_and(egui::accesskit::Node::is_disabled),
                "nothing ticked, nothing to apply"
            );
        },
    );

    step(
        "a rename says what it touches, and cancelling writes nothing",
        || {
            tick(&mut app, "staging");
            app.eventually("its name fills the field, which has the focus", |tree| {
                target(tree) == "staging" && tree.focused().starts_with("tag-target")
            });
            assert!(
                app.tree()
                    .find("tag-apply")
                    .is_some_and(egui::accesskit::Node::is_disabled),
                "its own name changes nothing"
            );
            assert!(app.tree().has("tag-target-reason"));
            // Selected: what is typed replaces it.
            app.type_text("recette");
            app.eventually("edited in place", |tree| target(tree) == "recette");
            app.click("tag-apply");
            app.eventually("two notes carry it, and the sentence says so", |tree| {
                tree.text("tag-confirm-text")
                    .is_some_and(|said| said.contains('2'))
            });
            app.capture("tag-confirm");
            app.click("tag-confirm-cancel");
            assert!(listed(&app.tree(), "staging"));
        },
    );

    step("confirmed, the rename reaches every note", || {
        app.click("tag-apply");
        app.click("tag-confirm-apply");
        app.eventually("recette replaces staging", |tree| {
            listed(tree, "recette") && !listed(tree, "staging")
        });
    });

    step("onto an existing tag it merges", || {
        tick(&mut app, "preprod");
        rename(&mut app, "recette");
        app.eventually("preprod is gone into recette", |tree| {
            listed(tree, "recette") && !listed(tree, "preprod")
        });
    });

    step("a change of case alone is written", || {
        tick(&mut app, "recette");
        rename(&mut app, "Recette");
        app.eventually("the new spelling", |tree| listed(tree, "Recette"));
    });

    step("a deleted tag leaves its notes", || {
        tick(&mut app, "urgent");
        app.click("tag-delete");
        app.click("tag-confirm-apply");
        app.eventually("urgent is gone", |tree| !listed(tree, "urgent"));
        app.click("tag-manager-close");
        app.eventually("the manager is closed", |tree| {
            !tree.has("tag-manager-close")
        });
        // The band takes room from the cards: how many are drawn under it depends on the window.
        app.click("facets-toggle");
        app.eventually("every note stays", |tree| tree.count("note-card") == CARDS);
    });

    app.quit();
}
