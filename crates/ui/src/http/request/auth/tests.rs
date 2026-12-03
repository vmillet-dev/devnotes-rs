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
