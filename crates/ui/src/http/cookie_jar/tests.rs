//! What a cookie of the jar is said to be.

use i18n::Language;

use super::*;

fn cookie() -> JarCookie {
    JarCookie {
        name: "session".to_owned(),
        value: "abc".to_owned(),
        domain: "a.fr".to_owned(),
        host_only: false,
        path: "/".to_owned(),
        expires: None,
        secure: false,
        http_only: false,
        same_site: None,
        created: None,
    }
}

#[test]
fn a_cookie_s_flags_are_those_it_was_set_with() {
    assert_eq!(flags(&cookie(), Language::En), "");
    let all = JarCookie {
        secure: true,
        http_only: true,
        same_site: Some("Lax".to_owned()),
        host_only: true,
        ..cookie()
    };
    let words = flags(&all, Language::En);

    assert!(
        words.starts_with("Secure · HttpOnly · SameSite=Lax · "),
        "{words}"
    );
}

#[test]
fn a_cookie_lasts_the_session_or_until_its_date() {
    let until = chrono::DateTime::from_timestamp(1_800_000_000, 0);
    let dated = JarCookie {
        expires: until,
        ..cookie()
    };

    assert_eq!(expiry(&dated, Language::En), "2027-01-15 08:00");
    assert_ne!(expiry(&cookie(), Language::En), "");
}
