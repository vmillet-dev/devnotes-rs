use chrono::Utc;
use engine::error::ErrorCode;
use engine::http::cookies::{Change, JarCookie, store};
use engine::http::{
    clear_http_cookies, count_http_cookies, delete_http_cookie, delete_http_cookie_domain,
    http_cookies,
};

use super::{Session, code};

fn cookie(name: &str, domain: &str) -> JarCookie {
    JarCookie {
        name: name.to_string(),
        value: "v".to_string(),
        domain: domain.to_string(),
        host_only: true,
        path: "/".to_string(),
        expires: None,
        secure: false,
        http_only: false,
        same_site: None,
        created: None,
    }
}

/// A jar as answers leave it.
fn with_jar(cookies: &[JarCookie]) -> Session {
    let session = Session::open();
    let changes: Vec<Change> = cookies.iter().cloned().map(Change::Set).collect();
    let mut db = session.engine.db().lock().unwrap();
    store::apply(db.as_mut().unwrap(), &changes, Utc::now()).unwrap();
    drop(db);

    session
}

#[test]
fn the_jar_answers_locked_before_a_library_is_open() {
    let session = Session::locked();

    assert_eq!(code(session.call(http_cookies)), ErrorCode::Locked);
    assert_eq!(code(session.call(count_http_cookies)), ErrorCode::Locked);
    assert_eq!(code(session.call(clear_http_cookies)), ErrorCode::Locked);
}

/// The manager lists the jar by domain, and empties it a cookie, a domain or all at once,
/// each answering how many went.
#[test]
fn the_manager_lists_the_jar_and_empties_it() {
    let session = with_jar(&[
        cookie("a", "a.test"),
        cookie("b", "a.test"),
        cookie("c", "b.test"),
        cookie("d", "c.test"),
    ]);
    let domains = session.call(http_cookies).unwrap();
    let listed: Vec<&str> = domains
        .iter()
        .map(|domain| domain.domain.as_str())
        .collect();
    assert_eq!(listed, ["a.test", "b.test", "c.test"]);
    let one = domains[1].cookies[0].id.clone();

    assert_eq!(session.call(|e| delete_http_cookie(e, &one)).unwrap(), 1);
    assert_eq!(
        session
            .call(|e| delete_http_cookie_domain(e, "a.test"))
            .unwrap(),
        2
    );
    assert_eq!(session.call(count_http_cookies).unwrap(), 1);
    assert_eq!(session.call(clear_http_cookies).unwrap(), 1);
    assert!(session.call(http_cookies).unwrap().is_empty());
}
