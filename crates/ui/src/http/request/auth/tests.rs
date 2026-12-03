//! A request's auth, and what « Inherited » says it takes.

use engine::http::model::{ContainerSettings, HttpItemKind};
use engine::http::settings::{HttpOrigin, inherit};
use i18n::Language;

use super::*;

fn above(kind: HttpItemKind, auth: RequestAuth) -> Inherited {
    let origin = HttpOrigin {
        kind,
        id: "id".to_owned(),
        name: "API".to_owned(),
    };
    let settings = ContainerSettings {
        auth,
        ..ContainerSettings::default()
    };
    inherit(&[(origin, settings)])
}

/// The secret masked, a variable named.
#[test]
fn what_is_inherited_is_said_with_where_from() {
    let bearer = |token: &str| RequestAuth::Bearer {
        token: token.to_owned(),
    };
    let key = RequestAuth::ApiKey {
        name: "X-Key".to_owned(),
        value: "s3cret".to_owned(),
        place: KeyPlace::Header,
    };
    let basic = RequestAuth::Basic {
        username: "ada".to_owned(),
        password: "s3cret".to_owned(),
    };
    for (kind, auth, words) in [
        (
            HttpItemKind::Collection,
            bearer("s3cret"),
            "Bearer •••••• inherited from the collection API",
        ),
        (
            HttpItemKind::Folder,
            bearer("{{token}}"),
            "Bearer {{token}} inherited from the folder API",
        ),
        (
            HttpItemKind::Folder,
            bearer("x{{token}}"),
            "Bearer •••••• inherited from the folder API",
        ),
        (
            HttpItemKind::Collection,
            key,
            "X-Key: •••••• inherited from the collection API",
        ),
        (
            HttpItemKind::Collection,
            basic,
            "Basic ada inherited from the collection API",
        ),
        (
            HttpItemKind::Folder,
            RequestAuth::None,
            "None inherited from the folder API",
        ),
    ] {
        assert_eq!(inherited_words(&above(kind, auth), Language::En), words);
    }
    let nothing = inherit(&[]);
    assert_eq!(
        inherited_words(&nothing, Language::En),
        "Nothing above sets an auth: none is sent."
    );
}

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

struct Screen {
    auth: RequestAuth,
    allow_inherit: bool,
    above: Option<Inherited>,
    revealed: bool,
}

fn screen(auth: RequestAuth) -> Harness<'static, Screen> {
    let state = Screen {
        auth,
        allow_inherit: true,
        above: None,
        revealed: false,
    };
    let mut harness = crate::testing::harness()
        .with_size(egui::vec2(700.0, 500.0))
        .build_ui_state(
            |ui, screen: &mut Screen| {
                let field = AuthField {
                    auth: &screen.auth,
                    above: screen.above.as_ref(),
                    allow_inherit: screen.allow_inherit,
                };
                if let Some(auth) = show(ui, &field, &mut screen.revealed, Language::En) {
                    screen.auth = auth;
                }
            },
            state,
        );
    harness.run();
    harness
}

fn click(harness: &mut Harness<'_, Screen>, author_id: &str) {
    harness
        .get_by(|node| node.author_id() == Some(author_id))
        .click();
    harness.run();
    harness.run();
}

fn type_in(harness: &mut Harness<'_, Screen>, author_id: &str, words: &str) {
    click(harness, author_id);
    harness
        .get_by(|node| node.author_id() == Some(author_id))
        .type_text(words);
    harness.run();
}

fn basic(username: &str, password: &str) -> RequestAuth {
    RequestAuth::Basic {
        username: username.to_owned(),
        password: password.to_owned(),
    }
}

fn key(name: &str, value: &str, place: KeyPlace) -> RequestAuth {
    RequestAuth::ApiKey {
        name: name.to_owned(),
        value: value.to_owned(),
        place,
    }
}

/// In the menu's order.
fn kinds() -> [RequestAuth; 5] {
    let bearer = RequestAuth::Bearer {
        token: String::new(),
    };
    [
        RequestAuth::Inherit,
        RequestAuth::None,
        basic("", ""),
        bearer,
        key("", "", KeyPlace::Header),
    ]
}

#[test]
fn a_kind_chosen_starts_empty() {
    for (rank, auth) in kinds().into_iter().enumerate() {
        let from = if rank == 0 {
            kinds()[1].clone()
        } else {
            RequestAuth::Inherit
        };
        let mut harness = screen(from);
        click(&mut harness, "http-auth-kind");
        click(&mut harness, &format!("http-auth-kind-{rank}"));
        assert_eq!(harness.state().auth, auth);
    }
}

/// A filled auth is not lost to its own name in the menu.
#[test]
fn the_kind_in_force_chosen_again_keeps_what_it_holds() {
    let mut harness = screen(basic("ada", "s3cret"));
    click(&mut harness, "http-auth-kind");
    click(&mut harness, "http-auth-kind-2");

    assert_eq!(harness.state().auth, basic("ada", "s3cret"));
}

#[test]
fn each_kind_s_fields_are_typed_into() {
    let mut harness = screen(basic("", ""));
    type_in(&mut harness, "http-auth-username", "ada");
    type_in(&mut harness, "http-auth-secret", "s3cret");
    assert_eq!(harness.state().auth, basic("ada", "s3cret"));

    let mut harness = screen(key("", "", KeyPlace::Header));
    type_in(&mut harness, "http-auth-key-name", "X-Key");
    type_in(&mut harness, "http-auth-secret", "v");
    click(&mut harness, "http-auth-place");
    click(&mut harness, "http-auth-place-1");
    assert_eq!(harness.state().auth, key("X-Key", "v", KeyPlace::Query));
}

#[test]
fn nothing_to_inherit_from_yet_is_said() {
    let harness = screen(RequestAuth::Inherit);
    let words = i18n::translate(Language::En, keys::http::auth::PLACE_FIRST, &[]);

    assert!(
        crate::testing::painted(&harness)
            .iter()
            .any(|text| words.starts_with(text.as_str()) || text.contains(&words))
    );
}

/// A collection's « inherited » is none at all, and is not offered.
#[test]
fn with_nothing_above_there_is_nothing_to_inherit() {
    let mut harness = screen(RequestAuth::Inherit);
    harness.state_mut().allow_inherit = false;
    harness.run();
    let kind = harness.get_by(|node| node.author_id() == Some("http-auth-kind"));
    let shown = kind.accesskit_node();
    let words = [shown.value(), shown.label()]
        .map(Option::unwrap_or_default)
        .join(" ");
    assert!(words.contains("None"), "{words}");
    click(&mut harness, "http-auth-kind");
    let offered = harness
        .query_all_by(|node| {
            node.author_id()
                .is_some_and(|id| id.starts_with("http-auth-kind-"))
        })
        .count();

    assert_eq!(offered, 4);
}
