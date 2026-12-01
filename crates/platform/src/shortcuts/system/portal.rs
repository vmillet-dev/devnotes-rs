//! The XDG global-shortcuts portal: the desktop binds the keys, asking the person first in a
//! dialog of its own, and tells us when one is pressed. Its calls answer through a request object
//! that sends one `Response`, subscribed to before the call or it could be missed.

use std::collections::HashMap;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use super::super::{Global, notation};
use super::Listener;

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";

pub(super) struct Session {
    connection: Connection,
    handle: Option<OwnedObjectPath>,
    requests: u32,
}

/// `Err` where no portal of the session offers global shortcuts.
pub(super) fn open(on_pressed: Listener) -> zbus::Result<Session> {
    let connection = Connection::session()?;
    register(&connection);
    let portal = Proxy::new(&connection, DESKTOP, PATH, SHORTCUTS)?;
    let version: u32 = portal.get_property("version")?;
    log::info!("Global shortcuts through the desktop's portal, version {version}");
    let activations = portal.receive_signal("Activated")?;
    std::thread::Builder::new()
        .name("shortcuts-heard".to_owned())
        .spawn(move || {
            for message in activations {
                let body = message.body();
                let Ok((_, id, _, _)) = body.deserialize::<(
                    OwnedObjectPath,
                    String,
                    u64,
                    HashMap<String, OwnedValue>,
                )>() else {
                    continue;
                };
                if let Some(global) = Global::named(&id) {
                    on_pressed(global);
                }
            }
        })
        .map_err(|error| zbus::Error::Failure(error.to_string()))?;
    Ok(Session {
        connection,
        handle: None,
        requests: 0,
    })
}

/// Names us `devnotes` (the menu entry's name) before any other call on this connection, so the
/// desktop remembers what the person accepted across launches, from a terminal too. Only recent
/// portals have it; the others find the name in the launch's systemd scope, or not at all.
fn register(connection: &Connection) {
    let registered = Proxy::new(
        connection,
        DESKTOP,
        PATH,
        "org.freedesktop.host.portal.Registry",
    )
    .and_then(|registry| {
        registry.call::<_, _, ()>("Register", &("devnotes", HashMap::<&str, Value<'_>>::new()))
    });
    if let Err(error) = registered {
        log::info!("The portal took no application name: {error}");
    }
}

impl Session {
    /// In a session of its own each time: a session binds its keys once.
    pub(super) fn bind(
        &mut self,
        wanted: &[(Global, String)],
        described: &[(Global, String)],
    ) -> zbus::Result<()> {
        self.close();
        let token = self.token();
        let created = self.request(&token, |portal| {
            portal.call(
                "CreateSession",
                &(HashMap::from([
                    ("handle_token", Value::from(token.as_str())),
                    ("session_handle_token", Value::from("devnotes")),
                ]),),
            )
        })?;
        let handle = created
            .get("session_handle")
            .and_then(|handle| handle.downcast_ref::<&str>().ok())
            .ok_or_else(|| zbus::Error::Failure("no session handle".to_owned()))?;
        let handle = OwnedObjectPath::try_from(handle)?;
        self.handle = Some(handle.clone());
        let shortcuts: Vec<(&str, HashMap<&str, Value<'_>>)> = wanted
            .iter()
            .filter_map(|(global, accelerator)| {
                let trigger = notation::portal(accelerator)?;
                let description = described
                    .iter()
                    .find(|(named, _)| named == global)
                    .map_or(global.name(), |(_, words)| words.as_str());
                Some((
                    global.name(),
                    HashMap::from([
                        ("description", Value::from(description)),
                        ("preferred_trigger", Value::from(trigger)),
                    ]),
                ))
            })
            .collect();
        let token = self.token();
        let bound = self.request(&token, |portal| {
            portal.call(
                "BindShortcuts",
                &(
                    &handle,
                    shortcuts,
                    "",
                    HashMap::from([("handle_token", Value::from(token.as_str()))]),
                ),
            )
        })?;
        log::info!(
            "The desktop bound the global shortcuts: {:?}",
            bound.get("shortcuts")
        );
        Ok(())
    }

    fn close(&mut self) {
        let Some(handle) = self.handle.take() else {
            return;
        };
        let closed = Proxy::new(
            &self.connection,
            DESKTOP,
            handle,
            "org.freedesktop.portal.Session",
        )
        .and_then(|session| session.call::<_, _, ()>("Close", &()));
        if let Err(error) = closed {
            log::warn!("The shortcuts' session was not closed: {error}");
        }
    }

    fn token(&mut self) -> String {
        self.requests += 1;
        format!("devnotes{}", self.requests)
    }

    /// Calls the portal, then waits for the request's one answer: 0 granted, 1 cancelled by the
    /// person, 2 refused.
    fn request(
        &self,
        token: &str,
        call: impl FnOnce(&Proxy<'_>) -> zbus::Result<OwnedObjectPath>,
    ) -> zbus::Result<HashMap<String, OwnedValue>> {
        let sender = self
            .connection
            .unique_name()
            .map(|name| name.trim_start_matches(':').replace('.', "_"))
            .unwrap_or_default();
        let path = format!("{PATH}/request/{sender}/{token}");
        let request = Proxy::new(
            &self.connection,
            DESKTOP,
            path,
            "org.freedesktop.portal.Request",
        )?;
        let mut responses = request.receive_signal("Response")?;
        call(&Proxy::new(&self.connection, DESKTOP, PATH, SHORTCUTS)?)?;
        let answer = responses
            .next()
            .ok_or_else(|| zbus::Error::Failure("the portal never answered".to_owned()))?;
        let (code, results): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
        if code == 0 {
            Ok(results)
        } else {
            Err(zbus::Error::Failure(format!("the desktop answered {code}")))
        }
    }
}
