//! Which image a file is, from its first bytes: the rule that the command line and the window
//! follow to attach.

use std::ops::Range;

/// The maximum size of an attached image: 20 MB.
pub const MAX_IMAGE: usize = 20 * 1024 * 1024;

/// Why a file cannot be attached. The text for the person lives with whoever shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageError {
    /// Not an image.
    NotAnImage,
    /// An image of a type that cannot be attached yet (heic, avif, bmp, tiff, svg).
    Unsupported,
    /// Larger than `MAX_IMAGE`.
    TooBig,
    Empty,
}

/// The words a marker may carry: the window's language when the image came in.
const MARKER_WORDS: [&str; 2] = ["imagem", "image"];

/// Every `[imagem N]` or `[image N]` in `text`: its bytes, its word and N.
pub fn markers(text: &str) -> Vec<(Range<usize>, &'static str, usize)> {
    let mut found = Vec::new();
    for (start, _) in text.match_indices('[') {
        let rest = &text[start + 1..];
        // "imagem" first: "image" is its prefix.
        let Some(word) = MARKER_WORDS
            .into_iter()
            .find(|w| rest.starts_with(w) && rest[w.len()..].starts_with(' '))
        else {
            continue;
        };
        let digits = &rest[word.len() + 1..];
        let len = digits.bytes().take_while(u8::is_ascii_digit).count();
        if len == 0 || len > 3 || !digits[len..].starts_with(']') {
            continue;
        }
        let n = digits[..len].parse().expect("1 to 3 ASCII digits");
        found.push((start..start + 1 + word.len() + 1 + len + 1, word, n));
    }
    found
}

/// The images `text` cites, by their place in a note with `total` of them, each once.
pub fn cited(text: &str, total: usize) -> Vec<usize> {
    let mut at = Vec::new();
    for (.., n) in markers(text) {
        if (1..=total).contains(&n) && !at.contains(&(n - 1)) {
            at.push(n - 1);
        }
    }
    at
}

/// `text` without the markers at its end, for who shows those images beside it. A marker the
/// sentence needs («o botão da [imagem 1]», after a short word) stays, and so does one that names
/// no image of the note, which has `total`.
pub fn without_trailing_markers(text: &str, total: usize) -> &str {
    let mut end = text.trim_end();
    for (r, _, n) in markers(text).into_iter().rev() {
        if r.end != end.len() || !(1..=total).contains(&n) {
            break;
        }
        end = text[..r.start].trim_end();
    }
    let last = end.split_whitespace().next_back().unwrap_or_default();
    let joins = last.chars().count() <= 3 && last.chars().all(char::is_lowercase);
    if joins { text } else { end }
}

/// The image type (`image/png`, `image/jpeg`, `image/gif`, `image/webp`) from the bytes. The
/// bytes decide: a `.png` that is a PDF is not an image, and a `.png` that is a jpeg is jpeg. The
/// name only matters when the bytes match none of the four: `foto.heic` is an image that cannot
/// be attached yet (`Unsupported`), not "not an image".
pub fn image_mime(name: Option<&str>, bytes: &[u8]) -> Result<&'static str, ImageError> {
    if bytes.is_empty() {
        return Err(ImageError::Empty);
    }
    if bytes.len() > MAX_IMAGE {
        return Err(ImageError::TooBig);
    }
    let b = bytes;
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok("image/png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Ok("image/jpeg")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Ok("image/gif")
    } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Ok("image/webp")
    } else if other_image(b) || name.is_some_and(other_image_name) {
        Err(ImageError::Unsupported)
    } else {
        Err(ImageError::NotAnImage)
    }
}

/// The bytes of a heic, avif, bmp, tiff or svg image.
fn other_image(b: &[u8]) -> bool {
    let iso = b.len() >= 12
        && &b[4..8] == b"ftyp"
        && [
            b"heic", b"heix", b"hevc", b"mif1", b"msf1", b"avif", b"avis",
        ]
        .iter()
        .any(|brand| &b[8..12] == *brand);
    let head = String::from_utf8_lossy(&b[..b.len().min(512)]);
    let svg = head.contains("<svg");
    iso || b.starts_with(b"BM") || b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") || svg
}

/// A heic, avif, bmp, tiff or svg image name.
fn other_image_name(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase());
    matches!(
        ext.as_deref(),
        Some("heic" | "heif" | "avif" | "bmp" | "tif" | "tiff" | "svg")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_images_a_text_cites_are_those_the_note_has() {
        assert_eq!(cited("ação [imagem 2] e [image 1], [imagem 2]", 2), [1, 0]);
        assert!(cited("ação [imagem 3] e [imagem 0]", 2).is_empty());
    }

    #[test]
    fn only_the_markers_the_sentence_does_not_need_leave_its_end() {
        for (text, shown) in [
            (
                "tirar as aulas da home [imagem 1]",
                "tirar as aulas da home",
            ),
            (
                "a migração quebrou [imagem 1] [imagem 2] ",
                "a migração quebrou",
            ),
            // Cut, these would stop halfway.
            ("o botão da [imagem 1]", "o botão da [imagem 1]"),
            ("ver [imagem 1] e [imagem 2]", "ver [imagem 1] e [imagem 2]"),
            ("na [imagem 1] a ação sumiu", "na [imagem 1] a ação sumiu"),
            // Names no image of the note.
            (
                "a migração quebrou [imagem 3]",
                "a migração quebrou [imagem 3]",
            ),
            ("[imagem 1]", "[imagem 1]"),
        ] {
            assert_eq!(without_trailing_markers(text, 2), shown);
        }
    }

    #[test]
    fn each_format_is_known_by_its_first_bytes() {
        let cases: [(&[u8], &str); 5] = [
            (b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR", "image/png"),
            (&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10], "image/jpeg"),
            (b"GIF87a\x01\0", "image/gif"),
            (b"GIF89a\x01\0", "image/gif"),
            (b"RIFF\x24\0\0\0WEBPVP8 ", "image/webp"),
        ];
        for (bytes, mime) in cases {
            assert_eq!(image_mime(Some("foto da ação"), bytes), Ok(mime), "{mime}");
            assert_eq!(image_mime(None, bytes), Ok(mime), "no name: {mime}");
        }
    }

    #[test]
    fn the_bytes_decide_not_the_name() {
        let pdf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3";
        assert_eq!(
            image_mime(Some("relatório-trimestral.png"), pdf),
            Err(ImageError::NotAnImage)
        );
        assert_eq!(
            image_mime(Some("print do erro às 14h.png"), &[0xFF, 0xD8, 0xFF, 0xDB]),
            Ok("image/jpeg")
        );
        // A RIFF that is not WEBP (a .wav) and a truncated WEBP.
        assert_eq!(
            image_mime(None, b"RIFF\x24\0\0\0WAVEfmt "),
            Err(ImageError::NotAnImage)
        );
        assert_eq!(
            image_mime(None, b"RIFF\0\0WEBP"),
            Err(ImageError::NotAnImage)
        );
    }

    #[test]
    fn other_image_types_are_known_by_bytes_or_name_and_not_accepted() {
        let unsupported = Err(ImageError::Unsupported);
        assert_eq!(image_mime(None, b"\0\0\0\x18ftypheic\0\0"), unsupported);
        assert_eq!(image_mime(None, b"\0\0\0\x1cftypavif\0\0"), unsupported);
        assert_eq!(image_mime(None, b"BM\x36\0\0\0"), unsupported);
        assert_eq!(image_mime(None, b"II*\0\x08\0"), unsupported);
        assert_eq!(
            image_mime(None, b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
            unsupported
        );
        assert_eq!(
            image_mime(Some("foto da obra.HEIC"), b"\x01\x02\x03"),
            unsupported
        );
        assert_eq!(
            image_mime(Some("relatório-trimestral.pdf"), b"%PDF-1.7"),
            Err(ImageError::NotAnImage)
        );
        // PNG bytes outweigh the name.
        assert_eq!(
            image_mime(Some("a.bmp"), b"\x89PNG\r\n\x1a\n\0"),
            Ok("image/png")
        );
    }

    #[test]
    fn empty_and_over_twenty_megabytes_are_refused() {
        assert_eq!(image_mime(Some("vazia.png"), b""), Err(ImageError::Empty));
        let mut big = b"\x89PNG\r\n\x1a\n".to_vec();
        big.resize(MAX_IMAGE, 0);
        assert_eq!(image_mime(None, &big), Ok("image/png"), "20 MB fits");
        big.push(0);
        assert_eq!(image_mime(None, &big), Err(ImageError::TooBig), "20 MB + 1");
    }
}
