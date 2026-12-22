//! What an answer's bytes say: undone of the compressions its headers name, then read in the
//! charset they name. A request asks for no compression by itself; one copied from a browser does.

use std::io::Read;

use encoding_rs::{Encoding, UTF_8};
use flate2::read::{DeflateDecoder, MultiGzDecoder, ZlibDecoder};

/// `bytes` undone of each coding of `Content-Encoding`, the last applied first, and whether they
/// were cut at `at_most`: a few kilobytes can hold gigabytes. As they came from a coding on that
/// is not known, or that they are not written in.
pub(super) fn decompressed(mut bytes: Vec<u8>, codings: &str, at_most: usize) -> (Vec<u8>, bool) {
    let mut cut = false;
    for coding in codings.rsplit(',') {
        let Some((undone, longer)) = undo(&coding.trim().to_ascii_lowercase(), &bytes, at_most) else {
            break;
        };
        bytes = undone;
        cut |= longer;
    }
    (bytes, cut)
}

fn undo(coding: &str, bytes: &[u8], at_most: usize) -> Option<(Vec<u8>, bool)> {
    match coding {
        "gzip" | "x-gzip" => read(MultiGzDecoder::new(bytes), at_most),
        // In zlib's envelope by the standard, and bare from servers that read its name alone.
        "deflate" => {
            read(ZlibDecoder::new(bytes), at_most).or_else(|| read(DeflateDecoder::new(bytes), at_most))
        }
        "br" => read(brotli_decompressor::Decompressor::new(bytes, 4096), at_most),
        "zstd" => read(ruzstd::decoding::StreamingDecoder::new(bytes).ok()?, at_most),
        _ => None,
    }
}

/// What reads before it fails is kept, as the start of an answer cut on the way.
fn read(decoder: impl Read, at_most: usize) -> Option<(Vec<u8>, bool)> {
    let mut undone = Vec::new();
    let ended = decoder.take(at_most as u64 + 1).read_to_end(&mut undone);
    if ended.is_err() && undone.is_empty() {
        return None;
    }
    let cut = ended.is_err() || undone.len() > at_most;
    undone.truncate(at_most);
    Some((undone, cut))
}

/// `bytes` in the charset `content_type` names, UTF-8 when it names none; a byte order mark wins.
pub(super) fn text(bytes: &[u8], content_type: Option<&str>) -> String {
    let named = content_type
        .and_then(charset)
        .and_then(|name| Encoding::for_label(name.as_bytes()));
    named.unwrap_or(UTF_8).decode(bytes).0.into_owned()
}

fn charset(content_type: &str) -> Option<&str> {
    content_type.split(';').skip(1).find_map(|parameter| {
        let (name, value) = parameter.split_once('=')?;
        name.trim()
            .eq_ignore_ascii_case("charset")
            .then(|| value.trim().trim_matches('"'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAID: &str = r#"{"said":"déjà vu"}"#;
    const GZIP: &[u8] = &[
        0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0xab, 0x56, 0x2a, 0x4e, 0xcc, 0x4c, 0x51,
        0xb2, 0x52, 0x4a, 0x39, 0xbc, 0x32, 0xeb, 0xf0, 0x02, 0x85, 0xb2, 0x52, 0xa5, 0x5a, 0x00, 0xf7, 0x52,
        0x4f, 0x74, 0x14, 0x00, 0x00, 0x00,
    ];
    const ZLIB: &[u8] = &[
        0x78, 0x9c, 0xab, 0x56, 0x2a, 0x4e, 0xcc, 0x4c, 0x51, 0xb2, 0x52, 0x4a, 0x39, 0xbc, 0x32, 0xeb, 0xf0,
        0x02, 0x85, 0xb2, 0x52, 0xa5, 0x5a, 0x00, 0x50, 0x67, 0x08, 0x04,
    ];
    const BROTLI: &[u8] = &[
        0x8b, 0x09, 0x80, 0x7b, 0x22, 0x73, 0x61, 0x69, 0x64, 0x22, 0x3a, 0x22, 0x64, 0xc3, 0xa9, 0x6a, 0xc3,
        0xa0, 0x20, 0x76, 0x75, 0x22, 0x7d, 0x03,
    ];
    const ZSTD: &[u8] = &[
        0x28, 0xb5, 0x2f, 0xfd, 0x20, 0x14, 0xa1, 0x00, 0x00, 0x7b, 0x22, 0x73, 0x61, 0x69, 0x64, 0x22, 0x3a,
        0x22, 0x64, 0xc3, 0xa9, 0x6a, 0xc3, 0xa0, 0x20, 0x76, 0x75, 0x22, 0x7d,
    ];

    fn undone(bytes: &[u8], codings: &str) -> String {
        let (bytes, cut) = decompressed(bytes.to_vec(), codings, 1024);
        assert!(!cut);
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn a_body_is_undone_of_every_coding_a_browser_asks_for() {
        // Bare deflate is what its envelope holds: two bytes before, a checksum after.
        let bare = &ZLIB[2..ZLIB.len() - 4];
        for (bytes, coding) in [
            (GZIP, "gzip"),
            (GZIP, "X-GZip"),
            (ZLIB, "deflate"),
            (bare, "deflate"),
            (BROTLI, "br"),
            (ZSTD, "zstd"),
        ] {
            assert_eq!(undone(bytes, coding), SAID, "{coding}");
        }
    }

    /// `gzip, br`: compressed by the one, then by the other.
    #[test]
    fn the_last_coding_applied_is_undone_first() {
        let mut twice = Vec::new();
        flate2::read::GzEncoder::new(BROTLI, flate2::Compression::fast())
            .read_to_end(&mut twice)
            .unwrap();

        assert_eq!(undone(&twice, "br, gzip"), SAID);
    }

    #[test]
    fn what_is_not_compressed_as_it_says_is_left_as_it_came() {
        for coding in ["", "identity", "compress", "gzip", "zstd"] {
            assert_eq!(undone(SAID.as_bytes(), coding), SAID, "{coding}");
        }
    }

    /// Five kilobytes of it hold five megabytes.
    #[test]
    fn a_body_that_swells_past_the_most_kept_is_cut_there() {
        let zeros = vec![0; 5 * 1024 * 1024];
        let mut small = Vec::new();
        flate2::read::GzEncoder::new(zeros.as_slice(), flate2::Compression::best())
            .read_to_end(&mut small)
            .unwrap();

        let (bytes, cut) = decompressed(small, "gzip", 1024);

        assert_eq!((bytes.len(), cut), (1024, true));
    }

    #[test]
    fn a_text_is_read_in_the_charset_its_type_names() {
        let latin = b"d\xe9j\xe0 vu";
        for named in ["text/html; charset=iso-8859-1", "text/html;Charset=\"ISO-8859-1\"; q=1"] {
            assert_eq!(text(latin, Some(named)), "déjà vu", "{named}");
        }
        for unnamed in [None, Some("text/plain"), Some("text/plain; charset=nothing"), Some("a; charset")] {
            assert_eq!(text("déjà vu".as_bytes(), unnamed), "déjà vu", "{unnamed:?}");
        }
        assert_eq!(text(b"\xef\xbb\xbf{}", Some("application/json; charset=iso-8859-1")), "{}");
    }
}
