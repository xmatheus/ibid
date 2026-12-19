//! Imagens no campo de escrever: coladas, soltas na janela ou escolhidas em "Anexar". O core diz
//! se o arquivo é imagem; ler o arquivo e fazer a miniatura acontece fora da thread da janela,
//! uma tarefa por arquivo, e o resultado entra no campo na ordem em que a pessoa pediu.

use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;

use ibid_core::image::{ImageError, MAX_IMAGE, image_mime};
use rune::image::{ImageLimits, raster_rgba_contain};
use rune::{AppHandle, ClipboardContent, FileDialogOptions, Pixels, Tx};

use crate::i18n::T;
use crate::state::{Chat, Screen, State};

/// Quantas imagens se anexam a uma nota. Com 20 MB cada, o campo segura no máximo 200 MB.
/// A regra vale ao anexar: as de uma nota que não foi guardada sempre voltam ao campo, mesmo
/// passando de 10 (não perder a nota vale mais).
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

/// Uma imagem no campo, com a miniatura (`None`: não deu para desenhar, fica o ícone). `id` é a
/// ordem em que a pessoa pediu: o campo fica ordenado por ele.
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

/// O que não entrou da última vez que se colou, soltou ou escolheu, no lugar da dica, como "Não
/// anexado" do board 07: o primeiro recusado e quantos foram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// `None`: a imagem colada, ou nenhum arquivo (o seletor não abriu).
    pub name: Option<String>,
    pub why: Why,
    pub count: usize,
    /// De qual vez (`Chat::batch`) veio.
    pub batch: u64,
    /// Nessa vez houve motivos diferentes: a frase diz só quantos.
    pub mixed: bool,
}

/// O que se pediu para anexar: bytes colados ou um arquivo a ler.
enum Source {
    Pasted(Vec<u8>),
    File(PathBuf),
}

type Got = Result<(Pending, Option<Pixels>), (Option<String>, Why)>;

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
    if let (Screen::Chat, c) = (&s.screen, &mut s.chat) {
        c.composer.dropping = false;
    }
    load(s, paths.iter().cloned().map(Source::File).collect());
}

/// Um arquivo arrastado sobre a janela: o campo vira o lugar de soltar.
pub(crate) fn hover(s: &mut State, over: bool, _: &mut Tx) {
    if let (Screen::Chat, c) = (&s.screen, &mut s.chat) {
        c.composer.dropping = over;
    }
}

/// "Anexar": o seletor de arquivos do sistema, só com imagens à mostra. Com ele aberto, outro
/// clique não faz nada.
pub(crate) fn choose(s: &mut State, tx: &mut Tx) {
    let tr = T(s.lang);
    let (Screen::Chat, c) = (&s.screen, &mut s.chat) else {
        return;
    };
    if c.composer.choosing {
        return;
    }
    c.composer.choosing = true;
    let options = FileDialogOptions {
        title: tr.attach_title().into(),
        ..Default::default()
    }
    .filter(tr.images(), &["png", "jpg", "jpeg", "gif", "webp"]);
    tx.open_files(options, |s: &mut State, answer, _| {
        if let (Screen::Chat, c) = (&s.screen, &mut s.chat) {
            c.composer.choosing = false;
        }
        match answer {
            Ok(Some(paths)) => load(s, paths.into_iter().map(Source::File).collect()),
            Ok(None) => {}
            Err(_) => {
                if let (Screen::Chat, c) = (&s.screen, &mut s.chat) {
                    c.composer.batch += 1;
                    refuse(c, c.composer.batch, None, Why::NoDialog);
                }
            }
        }
    });
}

/// Tira uma imagem do campo.
pub(crate) fn remove(c: &mut Chat, id: u64) {
    c.composer.attached.retain(|a| a.id != id);
    c.composer.refused = None;
}

/// Põe a imagem no lugar da ordem dela (`id`): as que voltam de uma nota não guardada ficam antes
/// das anexadas depois.
pub(crate) fn insert(c: &mut Chat, a: Attached) {
    let at = c.composer.attached.partition_point(|b| b.id < a.id);
    c.composer.attached.insert(at, a);
}

/// Cada arquivo é lido e conferido na sua tarefa: um que trava não segura os outros. Enquanto
/// houver leitura, Enviar espera (`reading`).
fn load(s: &mut State, sources: Vec<Source>) {
    let Some(handle) = s.handle.clone() else {
        return;
    };
    let (Screen::Chat, c) = (&s.screen, &mut s.chat) else {
        return;
    };
    c.composer.batch += 1;
    c.composer.refused = None;
    for source in sources {
        c.composer.next_attached += 1;
        let landing = Landing {
            handle: handle.clone(),
            id: c.composer.next_attached,
            batch: c.composer.batch,
            got: None,
        };
        // Conta antes: a `Landing` desconta ao sair de cena, também se a tarefa nem começar.
        c.composer.reading += 1;
        c.composer.reading_since.get_or_insert(c.shell.clock);
        // shortcut: sem thread livre no sistema, esse arquivo não entra e nada é dito; um aviso
        // "Não anexado" pediria mais um motivo.
        let _ = rune::task::spawn("ibid-anexar", move || {
            let mut landing = landing;
            landing.got = Some(open(source));
        });
    }
}

/// O resultado de uma leitura, entregue à janela ao sair de cena: também se a leitura entrou em
/// pânico, a conta de `reading` desce.
struct Landing {
    handle: AppHandle<State>,
    id: u64,
    batch: u64,
    got: Option<Got>,
}

impl Drop for Landing {
    fn drop(&mut self) {
        let (id, batch, got) = (self.id, self.batch, self.got.take());
        self.handle.update(move |s, tx| {
            let tr = crate::i18n::T(s.lang);
            if let (Screen::Chat, c) = (&s.screen, &mut s.chat) {
                let before = crate::events::Heard::of(c);
                match got {
                    Some(got) => land(c, id, batch, got),
                    None => {
                        done_reading(c, id);
                    }
                }
                // «Não anexado» interrompe o leitor de tela, como no campo.
                if let Some((text, how)) = before.news(c, None, &tr) {
                    tx.announce(text, how);
                }
            }
        });
    }
}

/// Uma leitura acabou (sem resultado: quebrou ou nem começou). A cancelada já saiu da conta.
fn done_reading(c: &mut Chat, id: u64) -> bool {
    if id <= c.composer.dropped_reads {
        return false;
    }
    c.composer.reading = c.composer.reading.saturating_sub(1);
    if c.composer.reading == 0 {
        c.composer.reading_since = None;
    }
    true
}

/// O resultado de uma leitura chega à janela; o de uma cancelada não entra.
pub(crate) fn land(c: &mut Chat, id: u64, batch: u64, got: Got) {
    if done_reading(c, id) {
        landed(c, id, batch, got);
    }
}

/// "Cancelar leitura": as leituras em curso saem da conta e, se chegarem, não entram.
pub(crate) fn cancel_reading(c: &mut Chat) {
    c.composer.reading = 0;
    c.composer.reading_since = None;
    c.composer.dropped_reads = c.composer.next_attached;
}

/// Depois de tanto tempo lendo, a dica oferece cancelar.
pub const CANCEL_AFTER: f64 = 20.0;

/// Lê (se é arquivo), confere pelo core e faz a miniatura.
fn open(source: Source) -> Got {
    let (name, bytes) = match source {
        Source::Pasted(bytes) => (None, bytes),
        Source::File(path) => {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            let read = || -> Result<Vec<u8>, Why> {
                let meta = std::fs::metadata(&path).map_err(|_| Why::Unreadable)?;
                // Pasta, cano, dispositivo: só arquivo comum, que não trava a leitura.
                if !meta.is_file() {
                    return Err(Why::Image(ImageError::NotAnImage));
                }
                // Um arquivo grande demais nem é lido.
                if meta.len() > MAX_IMAGE as u64 {
                    return Err(Why::Image(ImageError::TooBig));
                }
                read_capped(std::fs::File::open(&path).map_err(|_| Why::Unreadable)?)
            };
            match read() {
                Ok(bytes) => (name, bytes),
                Err(why) => return Err((name, why)),
            }
        }
    };
    let mime = image_mime(name.as_deref(), &bytes).map_err(|e| (name.clone(), Why::Image(e)))?;
    let thumb = thumb(&bytes);
    let image = Pending {
        mime,
        bytes: Arc::new(bytes),
        name,
    };
    Ok((image, thumb))
}

/// Lê no máximo um byte além do limite: um arquivo que cresce enquanto é lido não passa dele.
fn read_capped(r: impl Read) -> Result<Vec<u8>, Why> {
    let mut bytes = Vec::new();
    r.take(MAX_IMAGE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Why::Unreadable)?;
    if bytes.len() > MAX_IMAGE {
        return Err(Why::Image(ImageError::TooBig));
    }
    Ok(bytes)
}

/// A miniatura, reduzida; `None` se o Rune não consegue desenhar a imagem (ou quebra tentando).
pub(crate) fn thumb(bytes: &[u8]) -> Option<Pixels> {
    let made = catch_unwind(AssertUnwindSafe(|| {
        raster_rgba_contain(bytes, THUMB_PX, THUMB_PX, ImageLimits::default())
    }));
    let (w, h, rgba) = made.ok()?.ok()?;
    Some(Pixels::from_rgba(w, h, rgba))
}

/// Uma leitura chegou: entra no lugar da ordem dela. Passando de `MAX_IMAGES`, sai a última
/// pedida, seja qual for a leitura que terminou antes: a recusa não depende de quem chega primeiro.
fn landed(c: &mut Chat, id: u64, batch: u64, got: Got) {
    match got {
        Ok((image, thumb)) => {
            insert(c, Attached { id, image, thumb });
            if c.composer.attached.len() > MAX_IMAGES {
                let last = c.composer.attached.pop().expect("mais de dez");
                refuse(c, batch, last.image.name, Why::TooMany);
            }
        }
        Err((name, why)) => refuse(c, batch, name, why),
    }
}

/// Da mesma vez, a primeira recusa dá o nome e o motivo, e as outras só contam.
fn refuse(c: &mut Chat, batch: u64, name: Option<String>, why: Why) {
    match &mut c.composer.refused {
        Some(r) if r.batch == batch => {
            r.count += 1;
            r.mixed |= r.why != why;
        }
        _ => {
            c.composer.refused = Some(Refused {
                name,
                why,
                count: 1,
                batch,
                mixed: false,
            })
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

    #[test]
    fn refusals_of_one_batch_with_different_reasons_are_mixed() {
        use super::{Why, refuse};
        use ibid_core::image::ImageError;
        let mut c = Chat::default();
        refuse(
            &mut c,
            1,
            Some("ação.pdf".into()),
            Why::Image(ImageError::NotAnImage),
        );
        refuse(
            &mut c,
            1,
            Some("vídeo.pdf".into()),
            Why::Image(ImageError::NotAnImage),
        );
        assert!(
            !c.composer.refused.as_ref().unwrap().mixed,
            "o mesmo motivo"
        );
        refuse(
            &mut c,
            1,
            Some("migração.png".into()),
            Why::Image(ImageError::TooBig),
        );
        let r = c.composer.refused.as_ref().unwrap();
        assert!(r.mixed && r.count == 3);
    }

    /// Uma leitura que trava: depois de 20 s a dica oferece cancelar; cancelada, Enviar volta a
    /// valer e o resultado que chegar depois não entra.
    #[test]
    fn a_read_that_hangs_can_be_cancelled_after_twenty_seconds() {
        let chat = Chat {
            composer: crate::state::Composer {
                reading: 1,
                reading_since: Some(0.0),
                next_attached: 1,
                batch: 1,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut rt = chat_rt(chat);
        frames(&mut rt);
        assert!(rt.find("cancel-read").is_none(), "antes de 20 s, só a dica");
        rt.frame(21.0);
        frames(&mut rt);
        assert_eq!(text_of(&rt, "cancel-read"), "Cancelar leitura");
        crate::testing::click(&mut rt, "cancel-read");
        assert_eq!(chat_of(&rt).composer.reading, 0, "Enviar volta a valer");
        rt.update(|s, _| {
            if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                let png = print_png(8, 8);
                let image = super::Pending {
                    mime: "image/png",
                    bytes: std::sync::Arc::new(png),
                    name: Some("print da migração.png".into()),
                };
                super::land(c, 1, 1, Ok((image, None)));
            }
        });
        assert_eq!(chat_of(&rt).composer.reading, 0);
        assert!(
            chat_of(&rt).composer.attached.is_empty(),
            "a cancelada não entra"
        );
    }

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
        chat_of(rt).composer.attached.len()
    }

    #[test]
    fn pasting_an_image_adds_one_thumbnail_and_the_hint_and_no_text() {
        let mut rt = chat_rt(Chat::default());
        let _board = paste_image(&mut rt);
        settle(&mut rt, "a imagem no campo", |rt| attached(rt) == 1);
        assert_eq!(
            chat_of(&rt).composer.field.text,
            "",
            "colar a imagem não escreve"
        );
        assert!(rt.find("thumb-1").is_some());
        assert!(
            chat_of(&rt).composer.attached[0].thumb.is_some(),
            "a miniatura feita"
        );
        assert_eq!(chat_of(&rt).composer.attached[0].image.mime, "image/png");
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
            attached(rt) == 1 && chat_of(rt).composer.refused.is_some()
        });
        let a = &chat_of(&rt).composer.attached[0];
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
        assert!(
            rt.take_announcements().contains(&(
                "Não anexado: relatório-trimestral.pdf: só imagens por enquanto".to_owned(),
                rune::LiveRegion::Assertive
            )),
            "o leitor de tela ouve"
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
        assert!(!chat_of(&rt).composer.dropping);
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
        settle(&mut rt, "a recusa", |rt| {
            chat_of(rt).composer.refused.is_some()
        });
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
        settle(&mut rt, "as onze lidas", |rt| {
            chat_of(rt).composer.reading == 0 && attached(rt) == MAX_IMAGES
        });
        assert_eq!(
            text_of(&rt, "attach-error-why"),
            "ação 11.png: no máximo 10 imagens por nota"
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

    fn typ(rt: &mut Runtime<State>, s: &str) {
        for c in s.chars() {
            rt.key(KeyEvent {
                key: Key::Text(c.to_string()),
                mods: Mods::default(),
            });
            rt.frame(0.016);
        }
    }

    fn enter(rt: &mut Runtime<State>) {
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
    }

    #[test]
    fn enter_waits_while_an_image_is_being_read_and_then_sends_it_with_the_note() {
        let dir = tempfile::tempdir().unwrap();
        let paths = files(
            &dir,
            &[("print do erro às 14h.png", &print_png(1600, 1000))],
        );
        let notes = Notes::new();
        let store = notes.shared();
        let (mut rt, _replies) = window(&notes);
        typ(&mut rt, "migração do banco");
        // Solta e aperta Enter no mesmo quadro: a leitura ainda não terminou.
        rt.drop_files(paths, MIDDLE);
        enter(&mut rt);
        rt.frame(0.016);
        assert_eq!(
            chat_of(&rt).composer.field.text,
            "migração do banco",
            "nada saiu do campo"
        );
        assert!(chat_of(&rt).composer.sending.is_empty(), "nada enviado");
        assert_eq!(text_of(&rt, "attach-hint"), "Lendo 1 imagem");
        assert!(el(&rt, "send").disabled, "Enviar espera a leitura");
        settle(&mut rt, "a imagem lida", |rt| attached(rt) == 1);
        assert!(
            pollster::block_on(store.messages_before(None, 10))
                .unwrap()
                .is_empty(),
            "nada guardado antes da leitura"
        );
        enter(&mut rt);
        settle(&mut rt, "a nota guardada", |rt| {
            chat_of(rt).stream.cards.len() == 1
        });
        let card = &chat_of(&rt).stream.cards[0];
        assert_eq!(card.message.text, "migração do banco");
        assert_eq!(card.message.attachments.len(), 1, "com a imagem");
    }

    #[test]
    fn a_fifo_beside_a_png_is_refused_at_once_and_the_png_attaches() {
        let dir = tempfile::tempdir().unwrap();
        let png = files(&dir, &[("print do erro às 14h.png", &print_png(8, 8))]);
        let fifo = dir.path().join("cano de migração");
        let made = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap();
        assert!(made.success(), "mkfifo");
        let mut rt = chat_rt(Chat::default());
        rt.drop_files(vec![fifo, png[0].clone()], MIDDLE);
        settle(&mut rt, "o PNG, sem esperar o cano", |rt| {
            attached(rt) == 1 && chat_of(rt).composer.refused.is_some()
        });
        assert_eq!(
            text_of(&rt, "attach-error-why"),
            "cano de migração: só imagens por enquanto"
        );
        assert_eq!(chat_of(&rt).composer.reading, 0);
    }

    #[test]
    fn reading_stops_one_byte_past_the_limit() {
        use std::io::Read;
        // Um leitor sem fim (como um arquivo que cresce): para logo depois dos 20 MB.
        let mut endless = std::io::repeat(7);
        assert_eq!(
            super::read_capped(Read::by_ref(&mut endless)),
            Err(super::Why::Image(ibid_core::image::ImageError::TooBig))
        );
        let exact = vec![1u8; ibid_core::image::MAX_IMAGE];
        assert_eq!(super::read_capped(&exact[..]).unwrap().len(), exact.len());
    }

    #[test]
    fn several_refused_at_once_are_counted_on_one_line() {
        let dir = tempfile::tempdir().unwrap();
        let paths = files(
            &dir,
            &[
                ("relatório.pdf", PDF),
                ("ata da reunião.pdf", PDF),
                ("print do erro.png", &print_png(8, 8)),
                ("notas de ação.txt", "não é imagem".as_bytes()),
            ],
        );
        let mut rt = chat_rt(Chat::default());
        rt.drop_files(paths, MIDDLE);
        settle(&mut rt, "as quatro lidas", |rt| {
            chat_of(rt).composer.reading == 0 && attached(rt) == 1
        });
        assert_eq!(
            text_of(&rt, "attach-error-why"),
            "3 arquivos: só imagens por enquanto"
        );
    }

    #[test]
    fn a_second_press_on_attach_while_the_chooser_is_open_does_nothing() {
        let mut rt = chat_rt(Chat::default());
        rt.click("attach");
        frames(&mut rt);
        rt.click("attach");
        frames(&mut rt);
        rt.resolve_file_dialog_files(None).unwrap();
        frames(&mut rt);
        assert_eq!(chat_of(&rt).composer.refused, None, "nenhum erro falso");
        assert!(!chat_of(&rt).composer.choosing);
        rt.click("attach");
        frames(&mut rt);
        assert!(
            rt.file_dialog_multiple(),
            "abre de novo depois de responder"
        );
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
            chat_of(rt).stream.cards.len() == 1
        });
        let card = chat_of(&rt).stream.cards[0].clone();
        let id = card.message.id;
        assert_eq!(card.message.text, "");
        assert_eq!(card.message.attachments.len(), 1);
        let sha = card.message.attachments[0].sha256.clone();
        let stored = pollster::block_on(store.attachment(&sha)).unwrap();
        let pasted = board.content().unwrap().image().unwrap().png().to_vec();
        assert_eq!(stored, pasted, "os bytes colados, guardados");
        assert!(rt.find(&format!("{}-0", key("msg-thumb", id))).is_some());
        settle(&mut rt, "a miniatura da mensagem", |rt| {
            chat_of(rt)
                .stream
                .thumbs
                .get(&sha)
                .is_some_and(Option::is_some)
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
    fn the_not_read_line_shows_only_under_an_organized_note_and_in_the_plural_for_several() {
        let notes = Notes::new();
        let png = || ("image/png".to_owned(), print_png(32, 32));
        let failed = notes.note_with(
            "print da falha",
            vec![png()],
            Some(Err(ibid_core::ports::StructurerError::Timeout)),
        );
        let two = notes.note_with(
            "dois prints da migração",
            vec![png(), png()],
            Some(Ok(crate::sample::reply(&[], &[], None))),
        );
        // Por último: a sample organiza a mais antiga que espera.
        let waiting = notes.note_with("print da fila", vec![png()], None);
        let mut chat = notes.chat();
        chat.stream.images_not_read.extend([waiting, failed, two]);
        let rt = chat_rt(chat);
        assert!(
            rt.find(&key("not-read", waiting)).is_none(),
            "ainda esperando"
        );
        assert!(
            rt.find(&key("not-read", failed)).is_none(),
            "não organizada"
        );
        assert_eq!(
            text_of(&rt, &key("not-read", two)),
            "As imagens ficaram guardadas; o modelo não as leu."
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
            chat_of(rt).stream.thumbs.values().any(Option::is_some)
        });
    }
}
