//! The text of the image viewer (board `chat/12`). The counter «2 de 3» is `n_of`; «Fechar» is
//! `close_window` and the dialog's name is `image`.

use super::{Lang, T};

strings! {
    prev_image: "Imagem anterior", "Previous image";
    next_image: "Próxima imagem", "Next image";
    image_unreadable: "Não foi possível abrir esta imagem.", "This image could not be opened.";
}

impl T {
    /// The name of a sent image's thumbnail, for the screen reader and the tooltip.
    pub fn open_image(&self, n: usize, total: usize) -> String {
        match self.0 {
            Lang::Pt => format!("Abrir a imagem {n} de {total}"),
            Lang::En => format!("Open image {n} of {total}"),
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
