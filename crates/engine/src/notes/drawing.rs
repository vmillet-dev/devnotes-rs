//! A Dessin: its body is the scene the front draws, its pictures sit in a table of their own
//! (`drawing_pictures`), two on each theme's paper. Rust reads the scene only for its words; a
//! list opens every body it searches, so the pictures, which are most of a drawing's bytes, are
//! kept out of it.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::Deserialize;

use crate::error::ValidationError;

/// The two pictures the front takes of a drawing on one paper, as PNG data URIs: a small one
/// for its card, a large one for a Note that embeds it. Both empty: the drawing was emptied, and
/// has no picture any more.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DrawingPictures {
    pub thumbnail: String,
    pub picture: String,
}

/// The paper a picture is taken on, the theme's: a card reads as the screen around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Paper {
    Dark,
    Light,
}

/// One for each theme's paper: a drawing's pictures are taken on both at once, so a theme
/// changed later has its own without drawing anything again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ByPaper<T> {
    pub dark: T,
    pub light: T,
}

impl<T> ByPaper<T> {
    pub fn on(&self, paper: Paper) -> &T {
        match paper {
            Paper::Dark => &self.dark,
            Paper::Light => &self.light,
        }
    }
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

impl ByPaper<DrawingPictures> {
    /// Each a PNG, read before anything is locked; `None` for the pictures taken away.
    pub fn decoded(&self) -> Result<Option<ByPaper<Pictures>>, ValidationError> {
        let all = [&self.dark.thumbnail, &self.dark.picture, &self.light.thumbnail, &self.light.picture];
        if all.iter().all(|uri| uri.is_empty()) {
            return Ok(None);
        }
        Ok(Some(ByPaper {
            dark: Pictures {
                thumbnail: png("pictures.dark.thumbnail", &self.dark.thumbnail)?,
                picture: png("pictures.dark.picture", &self.dark.picture)?,
            },
            light: Pictures {
                thumbnail: png("pictures.light.thumbnail", &self.light.thumbnail)?,
                picture: png("pictures.light.picture", &self.light.picture)?,
            },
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
    let bytes = BASE64.decode(payload).map_err(|_| ValidationError::new(field, "not base64"))?;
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

    /// The same two on both papers.
    fn pictures(thumbnail: &str, picture: &str) -> ByPaper<DrawingPictures> {
        let both = DrawingPictures { thumbnail: thumbnail.into(), picture: picture.into() };
        ByPaper { dark: both.clone(), light: both }
    }

    fn refused_field(pictures: &ByPaper<DrawingPictures>) -> &'static str {
        pictures.decoded().expect_err("refused").field
    }

    fn reference(id: &str, title: &str) -> DrawingRef {
        DrawingRef { id: id.into(), title: title.into() }
    }

    #[test]
    fn two_png_pictures_on_each_paper_are_decoded_to_their_bytes() {
        let small = png_of(16);
        let large = png_of(64);
        let mut taken = pictures(&uri_of(&small), &uri_of(&large));
        taken.light.thumbnail = uri_of(&png_of(17));

        let decoded = taken.decoded().unwrap().unwrap();

        assert_eq!(decoded.dark, Pictures { thumbnail: small, picture: large.clone() });
        assert_eq!(decoded.on(Paper::Light), &Pictures { thumbnail: png_of(17), picture: large });
    }

    #[test]
    fn no_picture_at_all_is_a_drawing_emptied() {
        assert_eq!(pictures("", "").decoded(), Ok(None));
    }

    #[test]
    fn one_picture_without_the_others_is_refused() {
        let uri = uri_of(&png_of(16));
        let mut light_missing = pictures(&uri, &uri);
        light_missing.light = DrawingPictures::default();

        assert_eq!(refused_field(&pictures(&uri, "")), "pictures.dark.picture");
        assert_eq!(refused_field(&pictures("", &uri)), "pictures.dark.thumbnail");
        assert_eq!(refused_field(&light_missing), "pictures.light.thumbnail");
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
            assert_eq!(refused_field(&pictures(&bad, &good)), "pictures.dark.thumbnail", "{bad}");
            assert_eq!(refused_field(&pictures(&good, &bad)), "pictures.dark.picture", "{bad}");
        }
    }

    #[test]
    fn a_picture_up_to_the_limit_is_kept() {
        for size in [PICTURE_MAX_BYTES - 2, PICTURE_MAX_BYTES - 1, PICTURE_MAX_BYTES] {
            let largest = png_of(size);

            let decoded = pictures(&uri_of(&png_of(16)), &uri_of(&largest)).decoded();

            assert_eq!(decoded.unwrap().unwrap().dark.picture.len(), size);
        }
    }

    #[test]
    fn a_picture_a_byte_past_the_limit_is_refused() {
        let past = uri_of(&png_of(PICTURE_MAX_BYTES + 1));

        let refused = pictures(&uri_of(&png_of(16)), &past).decoded().unwrap_err();

        assert_eq!(refused, ValidationError::new("pictures.dark.picture", "too large"));
    }

    #[test]
    fn a_picture_past_the_limit_is_refused_before_it_is_decoded() {
        let past = format!("{PNG}{}", "*".repeat(PICTURE_MAX_BYTES / 3 * 4 + 8));

        let refused = pictures(&past, &uri_of(&png_of(16))).decoded().unwrap_err();

        assert_eq!(refused, ValidationError::new("pictures.dark.thumbnail", "too large"));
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
