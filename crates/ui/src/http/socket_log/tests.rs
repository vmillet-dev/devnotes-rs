//! What a line of a socket's log says.

use super::*;

fn entry(event: SocketEvent) -> SocketEntry {
    SocketEntry {
        event,
        at: chrono::Utc::now(),
    }
}

#[test]
fn each_event_says_what_happened() {
    let got = |text: &str, binary| SocketEvent::Received {
        text: text.to_owned(),
        binary,
        cut: false,
        size: 4,
    };
    let closed = |code, reason: &str| SocketEvent::Closed {
        code,
        reason: reason.to_owned(),
    };
    let words = |event| words_of(&entry(event), i18n::Language::En);
    assert_eq!(words(got("hello", false)), "hello");
    assert_ne!(words(got("hello", true)), "hello");
    assert!(words(closed(Some(1_000), "bye")).ends_with("1000 bye"));
    let bare = words(closed(None, ""));
    assert_eq!(bare, bare.trim_end());
}
