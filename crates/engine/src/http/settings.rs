//! What a request takes from the folders and the collection above it, and what its body implies.

use super::transport::{self, Limits, SetBy, Transport, TransportSettings};

use super::model::{
    ContainerSettings, HttpItemKind, KeyValue, RequestAuth, RequestBody, RequestScripts,
};
use super::variables::{VariableLayer, VariableScope};

/// Where an inherited value was set: what the request says it comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpOrigin {
    pub kind: HttpItemKind,
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InheritedHeader {
    pub header: KeyValue,
    pub from: HttpOrigin,
}

/// A folder's or the collection's scripts, and whose they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InheritedScripts {
    pub from: HttpOrigin,
    pub scripts: RequestScripts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inherited {
    /// Never `Inherit`: what a request inheriting gets, `None` when nothing above sets one.
    pub auth: RequestAuth,
    pub auth_from: Option<HttpOrigin>,
    /// Enabled and named, one a name: a folder's overrides its collection's.
    pub headers: Vec<InheritedHeader>,
    /// Resolved from the collection down; a request's own settings go over it.
    pub transport: Transport,
    /// Which level set the timeout and the redirects: Rust's, for the failure that names it.
    pub limits: Limits,
    /// A level holds a `User-Agent` row switched off: the application's own is not sent in
    /// its place.
    pub user_agent_off: bool,
    /// The folders' variables, the nearest first, then the collection's: the front asks for
    /// them resolved, never as layers.
    pub variables: Vec<VariableLayer>,
    /// The collection's, then each folder's down to the request's: the order they run in
    /// before the send, the other way after it.
    pub scripts: Vec<InheritedScripts>,
}

/// `levels` from the collection down to the request's own folder: the nearest auth set wins.
pub fn inherit(levels: &[(HttpOrigin, ContainerSettings)]) -> Inherited {
    let (auth, auth_from) = levels
        .iter()
        .rev()
        .find(|(_, settings)| settings.auth != RequestAuth::Inherit)
        .map_or((RequestAuth::None, None), |(origin, settings)| {
            (settings.auth.clone(), Some(origin.clone()))
        });

    let mut headers: Vec<InheritedHeader> = Vec::new();
    for (origin, settings) in levels {
        for header in settings
            .headers
            .iter()
            .filter(|header| header.enabled && !header.key.trim().is_empty())
        {
            let inherited = InheritedHeader {
                header: header.clone(),
                from: origin.clone(),
            };
            match headers
                .iter_mut()
                .find(|known| known.header.key.eq_ignore_ascii_case(&header.key))
            {
                Some(known) => *known = inherited,
                None => headers.push(inherited),
            }
        }
    }

    let set_by = |sets: fn(&TransportSettings) -> bool| {
        levels
            .iter()
            .rev()
            .find(|(_, settings)| sets(&settings.transport))
            .map_or(SetBy::Default, |(origin, _)| SetBy::Above(origin.clone()))
    };

    Inherited {
        auth,
        auth_from,
        headers,
        transport: transport::resolve(levels.iter().map(|(_, settings)| &settings.transport)),
        limits: Limits {
            timeout: set_by(|transport| transport.timeout_ms.is_some()),
            redirects: set_by(|transport| transport.max_redirects.is_some()),
        },
        user_agent_off: levels
            .iter()
            .any(|(_, settings)| switches_off(&settings.headers, "user-agent")),
        variables: levels
            .iter()
            .rev()
            .map(|(origin, settings)| VariableLayer {
                scope: match origin.kind {
                    HttpItemKind::Collection => VariableScope::Collection,
                    HttpItemKind::Folder | HttpItemKind::Request => VariableScope::Folder,
                },
                from: origin.name.clone(),
                variables: settings.variables.clone(),
            })
            .collect(),
        scripts: levels
            .iter()
            .map(|(origin, settings)| InheritedScripts {
                from: origin.clone(),
                scripts: settings.scripts.clone(),
            })
            .collect(),
    }
}

/// Whether a row of that name is written and switched off.
pub fn switches_off(rows: &[KeyValue], name: &str) -> bool {
    rows.iter()
        .any(|row| !row.enabled && row.key.trim().eq_ignore_ascii_case(name))
}

/// The `Content-Type` a body implies, sent unless the request sets one by hand. A multipart one
/// gets its boundary when it is sent.
pub fn implied_content_type(body: &RequestBody) -> Option<&'static str> {
    match body {
        RequestBody::None => None,
        RequestBody::Json { .. } => Some("application/json"),
        RequestBody::Text { .. } => Some("text/plain"),
        RequestBody::Form { .. } => Some("application/x-www-form-urlencoded"),
        RequestBody::Multipart { .. } => Some("multipart/form-data"),
        RequestBody::Binary { .. } => Some("application/octet-stream"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::environments::Variable;

    fn origin(kind: HttpItemKind, name: &str) -> HttpOrigin {
        HttpOrigin {
            kind,
            id: name.to_lowercase(),
            name: name.to_string(),
        }
    }

    fn collection() -> HttpOrigin {
        origin(HttpItemKind::Collection, "Shop")
    }

    fn folder() -> HttpOrigin {
        origin(HttpItemKind::Folder, "Orders")
    }

    fn row(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.to_string(),
            value: value.to_string(),
            ..KeyValue::default()
        }
    }

    fn off(key: &str) -> KeyValue {
        KeyValue {
            enabled: false,
            ..row(key, "")
        }
    }

    fn bearer(token: &str) -> RequestAuth {
        RequestAuth::Bearer {
            token: token.to_string(),
        }
    }

    fn with_auth(auth: RequestAuth) -> ContainerSettings {
        ContainerSettings {
            auth,
            ..ContainerSettings::default()
        }
    }

    /// The nearest level that sets one wins, and is named; `Inherit` all the way up is none.
    #[test]
    fn the_nearest_auth_set_is_inherited_and_named() {
        let both = inherit(&[
            (collection(), with_auth(bearer("c"))),
            (folder(), with_auth(bearer("f"))),
        ]);
        let up = inherit(&[
            (collection(), with_auth(bearer("c"))),
            (folder(), with_auth(RequestAuth::Inherit)),
        ]);
        let nothing = inherit(&[(collection(), with_auth(RequestAuth::Inherit))]);

        assert_eq!((both.auth, both.auth_from), (bearer("f"), Some(folder())));
        assert_eq!((up.auth, up.auth_from), (bearer("c"), Some(collection())));
        assert_eq!((nothing.auth, nothing.auth_from), (RequestAuth::None, None));
    }

    /// Enabled and named, one a name, case aside: a folder's overrides its collection's in its
    /// place, and says it comes from the folder.
    #[test]
    fn a_folder_s_header_overrides_its_collection_s_of_the_same_name() {
        let above = ContainerSettings {
            headers: vec![
                row("Accept", "text/plain"),
                row("X-Shop", "1"),
                off("X-Off"),
                row(" ", "unnamed"),
            ],
            ..ContainerSettings::default()
        };
        let near = ContainerSettings {
            headers: vec![row("accept", "application/json"), row("X-Orders", "2")],
            ..ContainerSettings::default()
        };

        let inherited = inherit(&[(collection(), above), (folder(), near)]);

        let shown: Vec<(&str, &str, &str)> = inherited
            .headers
            .iter()
            .map(|known| {
                (
                    known.header.key.as_str(),
                    known.header.value.as_str(),
                    known.from.name.as_str(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("accept", "application/json", "Orders"),
                ("X-Shop", "1", "Shop"),
                ("X-Orders", "2", "Orders"),
            ]
        );
    }

    /// Field by field, the nearest set wins; a failure names who set the timeout or the
    /// redirects it ran into.
    #[test]
    fn the_transport_is_resolved_field_by_field_and_its_limits_named() {
        let above = ContainerSettings {
            transport: TransportSettings {
                timeout_ms: Some(5_000),
                max_redirects: Some(3),
                ..TransportSettings::default()
            },
            ..ContainerSettings::default()
        };
        let near = ContainerSettings {
            transport: TransportSettings {
                timeout_ms: Some(2_000),
                verify_tls: Some(false),
                ..TransportSettings::default()
            },
            ..ContainerSettings::default()
        };

        let inherited = inherit(&[(collection(), above), (folder(), near)]);
        let bare = inherit(&[(collection(), ContainerSettings::default())]);

        assert_eq!(
            (
                inherited.transport.timeout_ms,
                inherited.transport.max_redirects
            ),
            (2_000, 3)
        );
        assert!(!inherited.transport.verify_tls);
        assert_eq!(inherited.limits.timeout, SetBy::Above(folder()));
        assert_eq!(inherited.limits.redirects, SetBy::Above(collection()));
        assert_eq!(bare.limits, Limits::default());
    }

    /// A level holding a `User-Agent` row switched off: the application's own is not sent.
    #[test]
    fn a_user_agent_switched_off_above_keeps_the_application_s_off() {
        let above = ContainerSettings {
            headers: vec![off(" user-agent ")],
            ..ContainerSettings::default()
        };

        assert!(
            inherit(&[
                (collection(), above),
                (folder(), ContainerSettings::default())
            ])
            .user_agent_off
        );
        assert!(!inherit(&[(collection(), ContainerSettings::default())]).user_agent_off);
    }

    /// The variables the nearest first, as layers named after who holds them; the scripts from
    /// the collection down, the order they run in before the send.
    #[test]
    fn variables_come_nearest_first_and_scripts_from_the_collection_down() {
        let settings = |name: &str| ContainerSettings {
            variables: vec![Variable {
                name: name.to_string(),
                ..Variable::default()
            }],
            scripts: RequestScripts {
                before: name.to_string(),
                ..RequestScripts::default()
            },
            ..ContainerSettings::default()
        };

        let inherited = inherit(&[(collection(), settings("c")), (folder(), settings("f"))]);

        let layers: Vec<(VariableScope, &str, &str)> = inherited
            .variables
            .iter()
            .map(|layer| {
                (
                    layer.scope,
                    layer.from.as_str(),
                    layer.variables[0].name.as_str(),
                )
            })
            .collect();
        assert_eq!(
            layers,
            [
                (VariableScope::Folder, "Orders", "f"),
                (VariableScope::Collection, "Shop", "c")
            ]
        );
        let scripts: Vec<(&str, &str)> = inherited
            .scripts
            .iter()
            .map(|level| (level.from.name.as_str(), level.scripts.before.as_str()))
            .collect();
        assert_eq!(scripts, [("Shop", "c"), ("Orders", "f")]);
    }

    /// Unless the request sets one by hand.
    #[test]
    fn a_body_implies_its_content_type() {
        for (body, implied) in [
            (RequestBody::None, None),
            (
                RequestBody::Json {
                    text: String::new(),
                },
                Some("application/json"),
            ),
            (
                RequestBody::Text {
                    text: String::new(),
                },
                Some("text/plain"),
            ),
            (
                RequestBody::Form { fields: Vec::new() },
                Some("application/x-www-form-urlencoded"),
            ),
            (
                RequestBody::Multipart { parts: Vec::new() },
                Some("multipart/form-data"),
            ),
            (
                RequestBody::Binary {
                    path: String::new(),
                },
                Some("application/octet-stream"),
            ),
        ] {
            assert_eq!(implied_content_type(&body), implied, "{body:?}");
        }
    }

    #[test]
    fn a_row_switches_a_header_off_only_when_written_and_off() {
        assert!(switches_off(&[off(" Accept ")], "accept"));
        assert!(!switches_off(&[row("Accept", "x")], "accept"));
        assert!(!switches_off(&[off("Other")], "accept"));
    }
}
