//! A Dessin: its body is the scene the front draws, its two pictures sit in a table of their
//! own (`drawing_pictures`). Rust reads the scene only for its words; a list opens every body
//! it searches, so the pictures, which are most of a drawing's bytes, are kept out of it.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::Deserialize;

use crate::error::ValidationError;

/// The two pictures the front takes of a drawing when it saves it, as PNG data URIs: a small
/// one for its card, a large one for a Note that embeds it. Both empty: the drawing was emptied,
/// and has no picture any more.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DrawingPictures {
    pub thumbnail: String,
    pub picture: String,
}

/// A drawing a Note can embed: what its menu names it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawingRef {
    pub id: String,
    pub title: String,
}

/// By title, then by id for two of the same name, folded as a search folds them.
pub(crate) fn sort_drawings(drawings: &mut [DrawingRef]) {
    drawings.sort_by(|a, b| {
        crate::notes::view::fold(&a.title)
            .cmp(&crate::notes::view::fold(&b.title))
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// The same, decoded: what is sealed and stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pictures {
    pub thumbnail: Vec<u8>,
    pub picture: Vec<u8>,
}

/// No bigger once decoded: the large picture's side is capped by the front, this is the guard.
pub(crate) const PICTURE_MAX_BYTES: usize = 4 * 1024 * 1024;
const PNG: &str = "data:image/png;base64,";
const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

impl DrawingPictures {
    /// Each a PNG, read before anything is locked; `None` for the pictures taken away.
    pub fn decoded(&self) -> Result<Option<Pictures>, ValidationError> {
        if self.thumbnail.is_empty() && self.picture.is_empty() {
            return Ok(None);
        }
        Ok(Some(Pictures {
            thumbnail: png("pictures.thumbnail", &self.thumbnail)?,
            picture: png("pictures.picture", &self.picture)?,
        }))
    }
}

fn png(field: &'static str, uri: &str) -> Result<Vec<u8>, ValidationError> {
    let payload = uri
        .strip_prefix(PNG)
        .ok_or_else(|| ValidationError::new(field, "not a PNG data URI"))?;
    // Measured before decoding: base64 is four characters for three bytes, less its padding.
    let padding = payload.len() - payload.trim_end_matches('=').len();
    if (payload.len() / 4 * 3).saturating_sub(padding) > PICTURE_MAX_BYTES {
        return Err(ValidationError::new(field, "too large"));
    }
    let bytes = BASE64
        .decode(payload)
        .map_err(|_| ValidationError::new(field, "not base64"))?;
    if !bytes.starts_with(SIGNATURE) {
        return Err(ValidationError::new(field, "not a PNG"));
    }
    Ok(bytes)
}

/// What an `<img>` is given back.
pub fn uri_of(png: &[u8]) -> String {
    format!("{PNG}{}", BASE64.encode(png))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Body {
    scene: Group,
}

/// Fabric's canvas and its groups hold their objects alike.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Group {
    objects: Vec<Shape>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Shape {
    text: Option<String>,
    objects: Vec<Shape>,
}

/// The words written on the drawing, one text a line: what a search reads and quotes. A body
/// that does not parse is a drawing with nothing on it.
pub(crate) fn words(content: &str) -> String {
    let body: Body = serde_json::from_str(content).unwrap_or_default();
    let mut lines = Vec::new();
    gather(&body.scene.objects, &mut lines);
    lines.join("\n")
}

fn gather(shapes: &[Shape], lines: &mut Vec<String>) {
    for shape in shapes {
        if let Some(text) = shape.text.as_deref().map(str::trim)
            && !text.is_empty()
        {
            lines.push(text.replace('\n', " "));
        }
        gather(&shape.objects, lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_of(length: usize) -> Vec<u8> {
        let mut bytes = SIGNATURE.to_vec();
        bytes.resize(length.max(SIGNATURE.len()), 0);
        bytes
    }

    fn pictures(thumbnail: &str, picture: &str) -> DrawingPictures {
        DrawingPictures {
            thumbnail: thumbnail.into(),
            picture: picture.into(),
        }
    }

    fn refused_field(pictures: &DrawingPictures) -> &'static str {
        pictures.decoded().expect_err("refused").field
    }

    fn reference(id: &str, title: &str) -> DrawingRef {
        DrawingRef {
            id: id.into(),
            title: title.into(),
        }
    }

    #[test]
    fn two_png_pictures_are_decoded_to_their_bytes() {
        let small = png_of(16);
        let large = png_of(64);

        let decoded = pictures(&uri_of(&small), &uri_of(&large)).decoded();

        assert_eq!(
            decoded,
            Ok(Some(Pictures {
                thumbnail: small,
                picture: large
            }))
        );
    }

    #[test]
    fn no_picture_at_all_is_a_drawing_emptied() {
        assert_eq!(pictures("", "").decoded(), Ok(None));
    }

    #[test]
    fn one_picture_without_the_other_is_refused() {
        let uri = uri_of(&png_of(16));

        assert_eq!(refused_field(&pictures(&uri, "")), "pictures.picture");
        assert_eq!(refused_field(&pictures("", &uri)), "pictures.thumbnail");
    }

    #[test]
    fn a_picture_that_is_not_a_png_data_uri_is_refused() {
        let good = uri_of(&png_of(16));
        for bad in [
            "data:image/jpeg;base64,/9j/4AAQ".to_string(),
            "data:image/svg+xml;base64,PHN2Zz4=".to_string(),
            "javascript:alert(1)".to_string(),
            "iVBORw0KGgo=".to_string(),
            "data:image/png;base64,***".to_string(),
            uri_of(b"GIF89a, not a PNG"),
        ] {
            assert_eq!(
                refused_field(&pictures(&bad, &good)),
                "pictures.thumbnail",
                "{bad}"
            );
            assert_eq!(
                refused_field(&pictures(&good, &bad)),
                "pictures.picture",
                "{bad}"
            );
        }
    }

    #[test]
    fn a_picture_up_to_the_limit_is_kept() {
        for size in [
            PICTURE_MAX_BYTES - 2,
            PICTURE_MAX_BYTES - 1,
            PICTURE_MAX_BYTES,
        ] {
            let largest = png_of(size);

            let decoded = pictures(&uri_of(&png_of(16)), &uri_of(&largest)).decoded();

            assert_eq!(decoded.unwrap().unwrap().picture.len(), size);
        }
    }

    #[test]
    fn a_picture_a_byte_past_the_limit_is_refused() {
        let past = uri_of(&png_of(PICTURE_MAX_BYTES + 1));

        let refused = pictures(&uri_of(&png_of(16)), &past).decoded().unwrap_err();

        assert_eq!(
            refused,
            ValidationError::new("pictures.picture", "too large")
        );
    }

    #[test]
    fn a_picture_past_the_limit_is_refused_before_it_is_decoded() {
        let past = format!("{PNG}{}", "*".repeat(PICTURE_MAX_BYTES / 3 * 4 + 8));

        let refused = pictures(&past, &uri_of(&png_of(16))).decoded().unwrap_err();

        assert_eq!(
            refused,
            ValidationError::new("pictures.thumbnail", "too large")
        );
    }

    #[test]
    fn the_words_of_a_drawing_are_its_texts_one_a_line_groups_included() {
        let body = serde_json::json!({
            "scene": { "objects": [
                { "type": "rect" },
                { "type": "textbox", "text": "  Login  " },
                { "type": "group", "objects": [
                    { "type": "i-text", "text": "two\nlines" },
                    { "type": "group", "objects": [{ "type": "text", "text": "deep" }] },
                ]},
                { "type": "textbox", "text": "   " },
            ]}
        });

        assert_eq!(words(&body.to_string()), "Login\ntwo lines\ndeep");
    }

    #[test]
    fn a_body_that_does_not_read_as_a_scene_has_no_words() {
        for content in ["", "not json", "[]", "{}", r#"{"scene": 3}"#] {
            assert_eq!(words(content), "", "{content}");
        }
    }

    #[test]
    fn drawings_sort_by_title_as_a_search_folds_it_then_by_id() {
        let mut drawings = [
            reference("3", "zèbre"),
            reference("2", "Écran"),
            reference("9", "ecran"),
            reference("1", "ecran"),
        ];

        sort_drawings(&mut drawings);

        let ids: Vec<_> = drawings.iter().map(|drawing| drawing.id.as_str()).collect();
        assert_eq!(ids, ["1", "2", "9", "3"]);
    }
}
