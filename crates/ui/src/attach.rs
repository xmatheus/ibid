//! Imagens no campo de escrever: coladas, soltas na janela ou escolhidas em "Anexar". O core diz
//! se o arquivo é imagem; ler o arquivo e fazer a miniatura acontece fora da thread da janela.

use std::path::PathBuf;
use std::sync::Arc;

use ibid_core::image::{ImageError, MAX_IMAGE, image_mime};
use rune::image::{ImageLimits, raster_rgba_contain};
use rune::{ClipboardContent, FileDialogOptions, Pixels, Tx};

use crate::i18n::T;
use crate::state::{Chat, Screen, State};

/// Quantas imagens uma nota leva. Com 20 MB cada, o campo segura no máximo 200 MB.
pub const MAX_IMAGES: usize = 10;
/// A miniatura cabe em 256×256: cobre os 96×64 do quadro com folga para a escala 2.
const THUMB_PX: u32 = 256;

/// Uma imagem pronta para ir com a nota.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub mime: &'static str,
    /// Os bytes do arquivo, uma vez só: o campo, o pedido e a nota que volta dividem os mesmos.
    pub bytes: Arc<Vec<u8>>,
    /// O nome do arquivo; `None` para a imagem colada.
    pub name: Option<String>,
}

/// Uma imagem no campo, com a miniatura (`None`: não deu para desenhar, fica o ícone).
#[derive(Clone)]
pub struct Attached {
    pub id: u64,
    pub image: Pending,
    pub thumb: Option<Pixels>,
}

/// Por que um arquivo não foi anexado. O texto fica em `i18n`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Image(ImageError),
    /// A nota já tem `MAX_IMAGES`.
    TooMany,
    /// O arquivo não pôde ser lido.
    Unreadable,
    /// O seletor de arquivos não abriu.
    NoDialog,
}

/// O último arquivo que não entrou, no lugar da dica, como "Não anexado" do board 07.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// `None`: a imagem colada, ou nenhum arquivo (o seletor não abriu).
    pub name: Option<String>,
    pub why: Why,
}

/// O que se pediu para anexar: bytes colados ou um arquivo a ler.
enum Source {
    Pasted(Vec<u8>),
    File(PathBuf),
}

type Got = Result<(Pending, Option<Pixels>), Refused>;

/// Colar no campo: uma imagem ou arquivos copiados viram anexos, e nada vai para o texto.
pub(crate) fn paste(s: &mut State, content: &ClipboardContent, _: &mut Tx) -> bool {
    let mut sources: Vec<Source> = Vec::new();
    if let Some(image) = content.image() {
        sources.push(Source::Pasted(image.png().to_vec()));
    }
    sources.extend(content.files().iter().cloned().map(Source::File));
    let took = !sources.is_empty();
    if took {
        load(s, sources);
    }
    took
}

/// Arquivos soltos na janela.
pub(crate) fn dropped(s: &mut State, paths: &[PathBuf], _: &mut Tx) {
    if let Screen::Chat(c) = &mut s.screen {
        c.dropping = false;
    }
    load(s, paths.iter().cloned().map(Source::File).collect());
}

/// Um arquivo arrastado sobre a janela: o campo vira o lugar de soltar.
pub(crate) fn hover(s: &mut State, over: bool, _: &mut Tx) {
    if let Screen::Chat(c) = &mut s.screen {
        c.dropping = over;
    }
}

/// "Anexar": o seletor de arquivos do sistema, só com imagens à mostra.
pub(crate) fn choose(s: &mut State, tx: &mut Tx) {
    let tr = T(s.lang);
    let options = FileDialogOptions {
        title: tr.attach_title().into(),
        ..Default::default()
    }
    .filter(tr.images(), &["png", "jpg", "jpeg", "gif", "webp"]);
    tx.open_files(options, |s: &mut State, answer, _| match answer {
        Ok(Some(paths)) => load(s, paths.into_iter().map(Source::File).collect()),
        Ok(None) => {}
        Err(_) => {
            if let Screen::Chat(c) = &mut s.screen {
                c.refused = Some(Refused {
                    name: None,
                    why: Why::NoDialog,
                });
            }
        }
    });
}

/// Tira uma imagem do campo.
pub(crate) fn remove(c: &mut Chat, id: u64) {
    c.attached.retain(|a| a.id != id);
    c.refused = None;
}

/// Lê e confere fora da thread da janela; o resultado volta ao campo na ordem pedida.
fn load(s: &mut State, sources: Vec<Source>) {
    let Some(handle) = s.handle.clone() else {
        return;
    };
    // shortcut: sem thread livre no sistema, o que foi colado ou solto não entra e nada é dito;
    // um aviso "Não anexado" pediria mais um motivo.
    let _ = rune::task::spawn("ibid-anexar", move || {
        let got: Vec<Got> = sources.into_iter().map(open).collect();
        handle.update(move |s, _| {
            if let Screen::Chat(c) = &mut s.screen {
                landed(c, got);
            }
        });
    });
}

/// Lê (se é arquivo), confere pelo core e faz a miniatura.
fn open(source: Source) -> Got {
    let (name, bytes) = match source {
        Source::Pasted(bytes) => (None, bytes),
        Source::File(path) => {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            let refuse = |why| Refused {
                name: name.clone(),
                why,
            };
            let meta = std::fs::metadata(&path).map_err(|_| refuse(Why::Unreadable))?;
            if meta.is_dir() {
                return Err(refuse(Why::Image(ImageError::NotAnImage)));
            }
            // Um arquivo grande demais nem é lido.
            if meta.len() > MAX_IMAGE as u64 {
                return Err(refuse(Why::Image(ImageError::TooBig)));
            }
            let bytes = std::fs::read(&path).map_err(|_| refuse(Why::Unreadable))?;
            (name, bytes)
        }
    };
    let mime = image_mime(name.as_deref(), &bytes).map_err(|e| Refused {
        name: name.clone(),
        why: Why::Image(e),
    })?;
    let thumb = thumb(&bytes);
    let image = Pending {
        mime,
        bytes: Arc::new(bytes),
        name,
    };
    Ok((image, thumb))
}

/// A miniatura, reduzida; `None` se o Rune não consegue desenhar a imagem.
pub(crate) fn thumb(bytes: &[u8]) -> Option<Pixels> {
    let (w, h, rgba) =
        raster_rgba_contain(bytes, THUMB_PX, THUMB_PX, ImageLimits::default()).ok()?;
    Some(Pixels::from_rgba(w, h, rgba))
}

/// O que chegou entra no campo, até `MAX_IMAGES`; o último recusado fica no lugar da dica.
fn landed(c: &mut Chat, got: Vec<Got>) {
    c.refused = None;
    for g in got {
        match g {
            Ok((image, _)) if c.attached.len() >= MAX_IMAGES => {
                c.refused = Some(Refused {
                    name: image.name,
                    why: Why::TooMany,
                });
            }
            Ok((image, thumb)) => {
                c.next_attached += 1;
                c.attached.push(Attached {
                    id: c.next_attached,
                    image,
                    thumb,
                });
            }
            Err(r) => c.refused = Some(r),
        }
    }
}

/// Os bytes das imagens do campo.
pub(crate) fn total_bytes(attached: &[Attached]) -> usize {
    attached.iter().map(|a| a.image.bytes.len()).sum()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ibid_core::ports::{Clock, Store};
    use ibid_core::testing::FixedClock;
    use rune::{ClipboardContent, ClipboardImage, Key, KeyEvent, Mods, Runtime, clipboard};

    use super::MAX_IMAGES;
    use crate::sample::{Notes, print_png};
    use crate::state::{Chat, State};
    use crate::testing::{
        Scripted, TestBackend, chat_of, chat_rt, el, key, settle, text_of, worker_rt,
    };

    const CTRL: Mods = Mods {
        ctrl: true,
        ..Mods::NONE
    };

    fn frames(rt: &mut Runtime<State>) {
        rt.frame(0.016);
        rt.frame(0.016);
    }

    /// Cola uma imagem de 2×2; o quadro de colar fica vivo enquanto o teste o segurar.
    fn paste_image(rt: &mut Runtime<State>) -> clipboard::MemoryClipboard {
        let board = clipboard::memory();
        rt.use_clipboard(&board);
        let image = ClipboardImage::from_rgba(2, 2, &[255; 16]).unwrap();
        board.set_content(ClipboardContent::new("").with_image(image));
        rt.key(KeyEvent {
            key: Key::Command('v'),
            mods: CTRL,
        });
        frames(rt);
        board
    }

    /// Arquivos numa pasta temporária, com estes nomes e bytes.
    fn files(dir: &tempfile::TempDir, list: &[(&str, &[u8])]) -> Vec<PathBuf> {
        list.iter()
            .map(|(name, bytes)| {
                let p = dir.path().join(name);
                std::fs::write(&p, bytes).unwrap();
                p
            })
            .collect()
    }

    const PDF: &[u8] = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3 relatorio";
    const MIDDLE: Option<(f32, f32)> = Some((640.0, 300.0));

    fn attached(rt: &Runtime<State>) -> usize {
        chat_of(rt).attached.len()
    }

    #[test]
    fn pasting_an_image_adds_one_thumbnail_and_the_hint_and_no_text() {
        let mut rt = chat_rt(Chat::default());
        let _board = paste_image(&mut rt);
        settle(&mut rt, "a imagem no campo", |rt| attached(rt) == 1);
        assert_eq!(chat_of(&rt).field.text, "", "colar a imagem não escreve");
        assert!(rt.find("thumb-1").is_some());
        assert!(
            chat_of(&rt).attached[0].thumb.is_some(),
            "a miniatura feita"
        );
        assert_eq!(chat_of(&rt).attached[0].image.mime, "image/png");
        assert_eq!(text_of(&rt, "attach-hint"), "1 imagem · 1 KB");
        assert!(
            rt.find("composer-hint").is_none(),
            "no lugar da dica de teclas"
        );
        assert!(!el(&rt, "send").disabled, "só a imagem já pode ir");
    }

    #[test]
    fn dropping_a_png_and_a_pdf_attaches_the_png_and_says_the_pdf_was_not() {
        let dir = tempfile::tempdir().unwrap();
        let png = print_png(480, 320);
        let paths = files(
            &dir,
            &[
                ("print do erro às 14h.png", &png),
                ("relatório-trimestral.pdf", PDF),
            ],
        );
        let mut rt = chat_rt(Chat::default());
        rt.drop_files(paths, MIDDLE);
        settle(&mut rt, "o que foi solto", |rt| {
            attached(rt) == 1 && chat_of(rt).refused.is_some()
        });
        let a = &chat_of(&rt).attached[0];
        assert_eq!(a.image.name.as_deref(), Some("print do erro às 14h.png"));
        assert_eq!(a.image.bytes.as_slice(), png.as_slice());
        let (w, h) = a.thumb.as_ref().expect("miniatura").size();
        assert!(w <= 256 && h <= 256 && w > h, "reduzida: {w}×{h}");
        assert!(rt.find("thumb-1").is_some());
        assert_eq!(text_of(&rt, "attach-error-tag"), "Não anexado");
        assert_eq!(
            text_of(&rt, "attach-error-why"),
            "relatório-trimestral.pdf: só imagens por enquanto"
        );
    }

    #[test]
    fn a_file_dragged_over_the_window_turns_the_field_into_the_drop_target() {
        let dir = tempfile::tempdir().unwrap();
        let paths = files(&dir, &[("print do erro às 14h.png", &print_png(8, 8))]);
        let mut rt = chat_rt(Chat::default());
        assert!(rt.find("drop-here").is_none());
        rt.drag_files(paths, MIDDLE);
        frames(&mut rt);
        assert_eq!(text_of(&rt, "drop-here"), "Solte para anexar à nota");
        let primary = crate::theme::theme(false).primary.hex();
        assert_eq!(el(&rt, "composer").border_color.unwrap().hex(), primary);
        rt.drag_files_leave();
        frames(&mut rt);
        assert!(
            rt.find("drop-here").is_none(),
            "fora da janela, volta o campo"
        );
        assert!(!chat_of(&rt).dropping);
    }

    #[test]
    fn the_remove_button_takes_the_image_out() {
        let mut rt = chat_rt(Chat::default());
        let _board = paste_image(&mut rt);
        settle(&mut rt, "a imagem no campo", |rt| attached(rt) == 1);
        rt.click("thumb-x-1");
        frames(&mut rt);
        assert_eq!(attached(&rt), 0);
        assert!(rt.find("thumb-1").is_none());
        assert!(rt.find("composer-hint").is_some(), "a dica de teclas volta");
        assert!(el(&rt, "send").disabled);
    }

    #[test]
    fn over_twenty_megabytes_and_the_eleventh_image_are_refused_and_say_why() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("foto grande da obra.png");
        std::fs::File::create(&big)
            .unwrap()
            .set_len(ibid_core::image::MAX_IMAGE as u64 + 1)
            .unwrap();
        let mut rt = chat_rt(Chat::default());
        rt.drop_files(vec![big], MIDDLE);
        settle(&mut rt, "a recusa", |rt| chat_of(rt).refused.is_some());
        assert_eq!(
            text_of(&rt, "attach-error-why"),
            "foto grande da obra.png: passa de 20 MB, o limite de cada imagem"
        );
        assert_eq!(attached(&rt), 0);

        let png = print_png(4, 4);
        let names: Vec<String> = (1..=MAX_IMAGES + 1)
            .map(|i| format!("ação {i:02}.png"))
            .collect();
        let list: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &png[..])).collect();
        rt.drop_files(files(&dir, &list), MIDDLE);
        settle(&mut rt, "as dez", |rt| attached(rt) == MAX_IMAGES);
        assert_eq!(
            text_of(&rt, "attach-error-why"),
            "ação 11.png: a nota já tem 10 imagens, o limite"
        );
    }

    #[test]
    fn attach_opens_the_file_chooser_and_the_chosen_image_comes_in() {
        let dir = tempfile::tempdir().unwrap();
        let paths = files(&dir, &[("print do erro às 14h.png", &print_png(8, 8))]);
        let mut rt = chat_rt(Chat::default());
        assert_eq!(text_of(&rt, "attach"), "Anexar");
        rt.click("attach");
        frames(&mut rt);
        assert!(
            rt.file_dialog_multiple(),
            "o seletor aberto, várias de uma vez"
        );
        rt.resolve_file_dialog_files(Some(paths)).unwrap();
        settle(&mut rt, "a escolhida no campo", |rt| attached(rt) == 1);
    }

    /// O chat das notas com um trabalhador e o modelo de mentira (que não lê imagens).
    fn window(
        notes: &Notes,
    ) -> (
        Runtime<State>,
        std::sync::mpsc::Sender<crate::testing::Reply>,
    ) {
        let (model, replies, _) = Scripted::new();
        let backend = TestBackend::new(
            notes.shared(),
            FixedClock::at(&notes.clock().now().to_rfc3339()),
            Some(model),
        );
        let mut rt = worker_rt(notes.chat(), backend);
        let (x, y) = rt.find("field").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frames(&mut rt);
        (rt, replies)
    }

    #[test]
    fn an_image_alone_is_sent_and_shows_in_the_message_with_the_not_read_line() {
        let notes = Notes::new();
        let store = notes.shared();
        let (mut rt, _replies) = window(&notes);
        let board = paste_image(&mut rt);
        settle(&mut rt, "a imagem no campo", |rt| attached(rt) == 1);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        frames(&mut rt);
        assert_eq!(attached(&rt), 0, "o campo limpa na hora");
        settle(&mut rt, "a nota guardada", |rt| {
            chat_of(rt).cards.len() == 1
        });
        let card = chat_of(&rt).cards[0].clone();
        let id = card.message.id;
        assert_eq!(card.message.text, "");
        assert_eq!(card.message.attachments.len(), 1);
        let sha = card.message.attachments[0].sha256.clone();
        let stored = pollster::block_on(store.attachment(&sha)).unwrap();
        let pasted = board.content().unwrap().image().unwrap().png().to_vec();
        assert_eq!(stored, pasted, "os bytes colados, guardados");
        assert!(rt.find(&format!("{}-0", key("msg-thumb", id))).is_some());
        settle(&mut rt, "a miniatura da mensagem", |rt| {
            chat_of(rt).thumbs.get(&sha).is_some_and(Option::is_some)
        });
        settle(&mut rt, "organizada", |rt| {
            rt.find(&key("not-read", id)).is_some()
        });
        assert_eq!(
            text_of(&rt, &key("not-read", id)),
            "A imagem ficou guardada; o modelo não a leu."
        );
    }

    #[test]
    fn an_image_stored_before_shows_its_thumbnail_in_the_message() {
        let notes = Notes::new();
        let id = notes.note_with(
            "print do erro do deploy na Fly",
            vec![("image/png".into(), print_png(480, 320))],
            Some(Ok(crate::sample::reply(&[], &[], None))),
        );
        let (mut rt, _replies) = window(&notes);
        let thumb = format!("{}-0", key("msg-thumb", id));
        assert!(rt.find(&thumb).is_some(), "o lugar da miniatura");
        settle(&mut rt, "a miniatura lida do banco", |rt| {
            chat_of(rt).thumbs.values().any(Option::is_some)
        });
    }
}
