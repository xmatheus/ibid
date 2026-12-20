//! The text of the image viewer (board `chat/12`). The counter «2 de 3» is `n_of`; «Fechar» is
//! `close_window` and the dialog's name is `image`.

use super::{Lang, T};

strings! {
    prev_image: "Imagem anterior", "Previous image";
    next_image: "Próxima imagem", "Next image";
    image_unreadable: "Não foi possível abrir esta imagem.", "This image could not be opened.";
}

impl T {
    /// The name of a sent image's thumbnail, for the screen reader and the tooltip: with a count
    /// only when the note has more than one image.
    pub fn open_image(&self, n: usize, total: usize) -> String {
        match (self.0, total) {
            (Lang::Pt, 1) => "Abrir a imagem".into(),
            (Lang::En, 1) => "Open image".into(),
            (Lang::Pt, _) => format!("Abrir a imagem {n} de {total}"),
            (Lang::En, _) => format!("Open image {n} of {total}"),
        }
    }

    /// The name of the image the viewer shows, for the screen reader: «Imagem 2 de 3», or just
    /// «Imagem» when the note has one.
    pub fn image_n(&self, n: usize, total: usize) -> String {
        match (self.0, total) {
            (_, 1) => self.image().into(),
            (Lang::Pt, _) => format!("Imagem {n} de {total}"),
            (Lang::En, _) => format!("Image {n} of {total}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Lang, T};

    #[test]
    fn the_viewer_sentences_in_both_languages() {
        assert_eq!(T(Lang::Pt).open_image(2, 3), "Abrir a imagem 2 de 3");
        assert_eq!(T(Lang::En).open_image(2, 3), "Open image 2 of 3");
        assert_eq!(T(Lang::Pt).open_image(1, 1), "Abrir a imagem");
        assert_eq!(T(Lang::En).open_image(1, 1), "Open image");
        assert_eq!(T(Lang::Pt).image_n(2, 3), "Imagem 2 de 3");
        assert_eq!(T(Lang::En).image_n(2, 3), "Image 2 of 3");
        assert_eq!(T(Lang::Pt).image_n(1, 1), "Imagem");
        assert_eq!(
            T(Lang::Pt).image_unreadable(),
            "Não foi possível abrir esta imagem."
        );
        assert_eq!(
            T(Lang::En).image_unreadable(),
            "This image could not be opened."
        );
    }
}
