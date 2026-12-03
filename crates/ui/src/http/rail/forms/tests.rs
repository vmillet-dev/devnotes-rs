//! What a deletion says it takes.

use super::*;

/// « no folder » is noise in a sentence about loss.
#[test]
fn only_what_is_there_is_counted() {
    let said = |folders, requests| noun(HttpContents { folders, requests }, i18n::Language::En);
    let (folders, requests, both) = (said(2, 0), said(0, 3), said(2, 3));

    assert!(folders.contains('2') && !folders.contains('0'), "{folders}");
    assert!(
        requests.contains('3') && !requests.contains('0'),
        "{requests}"
    );
    assert!(both.contains('2') && both.contains('3'), "{both}");
}
