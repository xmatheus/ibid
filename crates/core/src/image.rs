//! Que imagem é um arquivo, pelos primeiros bytes: a regra que a linha de comando e a janela
//! seguem para anexar.

/// O tamanho máximo de uma imagem anexada: 20 MB.
pub const MAX_IMAGE: usize = 20 * 1024 * 1024;

/// Por que um arquivo não pode ser anexado. O texto para a pessoa fica em quem mostra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageError {
    /// Não é png, jpeg, gif nem webp.
    NotAnImage,
    /// Maior que `MAX_IMAGE`.
    TooBig,
    Empty,
}

/// O tipo da imagem (`image/png`, `image/jpeg`, `image/gif`, `image/webp`) pelos bytes. Os
/// bytes decidem: um `.png` que é um PDF não é imagem, e um `.png` que é um jpeg é jpeg. O nome
/// só desempataria bytes que servissem a dois tipos, e os quatro não se confundem.
pub fn image_mime(name: Option<&str>, bytes: &[u8]) -> Result<&'static str, ImageError> {
    let _ = name;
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
    } else {
        Err(ImageError::NotAnImage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!(image_mime(None, bytes), Ok(mime), "sem nome: {mime}");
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
        // Um RIFF que não é WEBP (um .wav) e um WEBP cortado.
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
    fn empty_and_over_twenty_megabytes_are_refused() {
        assert_eq!(image_mime(Some("vazia.png"), b""), Err(ImageError::Empty));
        let mut big = b"\x89PNG\r\n\x1a\n".to_vec();
        big.resize(MAX_IMAGE, 0);
        assert_eq!(image_mime(None, &big), Ok("image/png"), "20 MB cabe");
        big.push(0);
        assert_eq!(image_mime(None, &big), Err(ImageError::TooBig), "20 MB + 1");
    }
}
