//! A stack overflow stops the whole test binary: this file is a binary of its own.

/// An imported Note can hold any depth of quotes and lists: it opens, and writes back, without a
/// crash. ⚠️ On the stack the main thread has under Windows, the smallest of the three systems'.
#[test]
fn a_note_nested_ten_thousand_deep_opens_and_writes_back() {
    let nested = ["> ", "- ", "1. ", "> - "].map(|marker| marker.repeat(10_000) + "deep");
    on_a_small_stack(move || {
        for text in &nested {
            let document = richtext::read(text);
            assert!(richtext::write(&document.clone()).contains("deep"));
        }
    });
}

#[test]
fn a_page_nested_ten_thousand_deep_is_pasted() {
    let pages = ["<blockquote>", "<ul><li>"].map(|tag| tag.repeat(10_000) + "deep");
    on_a_small_stack(move || {
        for page in &pages {
            assert!(richtext::write(&richtext::from_html(page)).contains("deep"));
        }
    });
}

fn on_a_small_stack(work: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().stack_size(1 << 20).spawn(work).unwrap();
    thread.join().unwrap();
}
