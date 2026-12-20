//! Images in the compose field: pasted, dropped on the window or picked with "Anexar". The core
//! says whether the file is an image; reading the file and making the thumbnail happen off the
//! window thread, one task per file, and the result enters the field in the order the person asked.

use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;

use ibid_core::image::{ImageError, MAX_IMAGE, image_mime};
use rune::image::{ImageLimits, raster_rgba_contain};
use rune::{AppHandle, ClipboardContent, FileDialogOptions, Pixels, Tx};

use crate::i18n::T;
use crate::state::{Chat, State};

/// How many images can be attached to one note. At 20 MB each, the field holds 200 MB at most. The
/// rule applies when attaching: the images of a note that was not saved always come back to the
/// field, even beyond 10 (not losing the note matters more).
pub const MAX_IMAGES: usize = 10;
/// The thumbnail fits in 256×256: it covers the board's 96×64 with room for scale 2.
pub(crate) const THUMB_PX: u32 = 256;
/// The viewer decodes at most this long a side: wider than any window, so the fit never has to
/// upscale the pixels it has.
const FULL_PX: u32 = 2560;

/// What may be decoded of one image, to be scaled down to the thumbnail or to `FULL_PX`: a long
/// screenshot (a side over Rune's 8192) opens, an image of more than 50 million pixels is refused.
/// Only the scaled picture is kept; the source is read row by row where the format allows.
fn limits() -> ImageLimits {
    ImageLimits::default()
        .with_max_source_side(32_768)
        .with_max_source_pixels(50_000_000)
        .with_max_source_alloc(256 * 1024 * 1024)
}

/// An image ready to go with the note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub mime: &'static str,
    /// The file's bytes, once only: the field, the request and the note that comes back share them.
    pub bytes: Arc<Vec<u8>>,
    /// The file name; `None` for the pasted image.
    pub name: Option<String>,
}

/// An image in the field, with its thumbnail (`None`: it could not be drawn, the icon stays). `id`
/// is the order the person asked for: the field is sorted by it.
#[derive(Clone)]
pub struct Attached {
    pub id: u64,
    pub image: Pending,
    pub thumb: Option<Pixels>,
}

/// Why a file was not attached. The text lives in `i18n`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Image(ImageError),
    /// The note already has `MAX_IMAGES`.
    TooMany,
    /// The file could not be read.
    Unreadable,
    /// The file picker did not open.
    NoDialog,
}

/// What was left out the last time something was pasted, dropped or picked, shown in place of the
/// hint, like "Não anexado" in board 07: the first one refused and how many there were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// `None`: the pasted image, or no file (the picker did not open).
    pub name: Option<String>,
    pub why: Why,
    pub count: usize,
    /// Which round (`Chat::batch`) it came from.
    pub batch: u64,
    /// In that round there were different reasons: the sentence says only how many.
    pub mixed: bool,
}

/// What was asked to attach: pasted bytes or a file to read.
enum Source {
    Pasted(Vec<u8>),
    File(PathBuf),
}

type Got = Result<(Pending, Option<Pixels>), (Option<String>, Why)>;

/// Pasting into the field: an image or copied files become attachments, and nothing goes to the
/// text.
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

/// Files dropped on the window.
pub(crate) fn dropped(s: &mut State, paths: &[PathBuf], _: &mut Tx) {
    if let (true, c) = (s.screen.live(), &mut s.chat) {
        c.composer.dropping = false;
    }
    load(s, paths.iter().cloned().map(Source::File).collect());
}

/// A file dragged over the window: the field becomes the drop target.
pub(crate) fn hover(s: &mut State, over: bool, _: &mut Tx) {
    if let (true, c) = (s.screen.live(), &mut s.chat) {
        c.composer.dropping = over;
    }
}

/// "Anexar": the system file picker, showing only images. While it is open, another click does
/// nothing.
pub(crate) fn choose(s: &mut State, tx: &mut Tx) {
    let tr = T(s.lang);
    let (true, c) = (s.screen.live(), &mut s.chat) else {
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
        if let (true, c) = (s.screen.live(), &mut s.chat) {
            c.composer.choosing = false;
        }
        match answer {
            Ok(Some(paths)) => load(s, paths.into_iter().map(Source::File).collect()),
            Ok(None) => {}
            Err(_) => {
                if let (true, c) = (s.screen.live(), &mut s.chat) {
                    c.composer.batch += 1;
                    refuse(c, c.composer.batch, None, Why::NoDialog);
                }
            }
        }
    });
}

/// Takes an image out of the field.
pub(crate) fn remove(c: &mut Chat, id: u64) {
    c.composer.attached.retain(|a| a.id != id);
    c.composer.refused = None;
}

/// Puts the image at the place of its order (`id`): the ones that come back from an unsaved note go
/// before the ones attached later.
pub(crate) fn insert(c: &mut Chat, a: Attached) {
    let at = c.composer.attached.partition_point(|b| b.id < a.id);
    c.composer.attached.insert(at, a);
}

/// Each file is read and checked in its own task: one that hangs does not hold up the others. While
/// any read is running, Enviar waits (`reading`).
fn load(s: &mut State, sources: Vec<Source>) {
    let Some(handle) = s.handle.clone() else {
        return;
    };
    let (true, c) = (s.screen.live(), &mut s.chat) else {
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
        // Count first: `Landing` takes it off when it leaves scope, even if the task never starts.
        c.composer.reading += 1;
        c.composer.reading_since.get_or_insert(c.shell.clock);
        // shortcut: with no free system thread, this file is not added and nothing is said; a "Não
        // anexado" notice would need one more reason.
        let _ = rune::task::spawn("ibid-anexar", move || {
            let mut landing = landing;
            landing.got = Some(open(source));
        });
    }
}

/// The result of a read, handed to the window when it leaves scope: even if the read panicked, the
/// `reading` count goes down.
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
            if let (true, c) = (s.screen.live(), &mut s.chat) {
                let before = crate::events::Heard::of(c);
                match got {
                    Some(got) => land(c, id, batch, got),
                    None => {
                        done_reading(c, id);
                    }
                }
                // «Não anexado» interrupts the screen reader, as in the field.
                if let Some((text, how)) = before.news(c, None, &tr) {
                    tx.announce(text, how);
                }
            }
        });
    }
}

/// A read finished (without a result: it broke or never started). A cancelled one already left the
/// count.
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

/// A read's result reaches the window; that of a cancelled one is not added.
pub(crate) fn land(c: &mut Chat, id: u64, batch: u64, got: Got) {
    if done_reading(c, id) {
        landed(c, id, batch, got);
    }
}

/// "Cancelar leitura": the reads in progress leave the count and, if they arrive, are not added.
pub(crate) fn cancel_reading(c: &mut Chat) {
    c.composer.reading = 0;
    c.composer.reading_since = None;
    c.composer.dropped_reads = c.composer.next_attached;
}

/// After this long reading, the hint offers to cancel.
pub const CANCEL_AFTER: f64 = 20.0;

/// Reads (if it is a file), checks with the core and makes the thumbnail.
fn open(source: Source) -> Got {
    let (name, bytes) = match source {
        Source::Pasted(bytes) => (None, bytes),
        Source::File(path) => {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            let read = || -> Result<Vec<u8>, Why> {
                let meta = std::fs::metadata(&path).map_err(|_| Why::Unreadable)?;
                // Folder, pipe, device: only a regular file, which does not hang the read.
                if !meta.is_file() {
                    return Err(Why::Image(ImageError::NotAnImage));
                }
                // A file that is too big is not even read.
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

/// Reads at most one byte past the limit: a file that grows while being read does not exceed it.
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

/// The thumbnail, scaled down; `None` if Rune cannot draw the image (or breaks trying).
pub(crate) fn thumb(bytes: &[u8]) -> Option<Pixels> {
    let made = catch_unwind(AssertUnwindSafe(|| {
        raster_rgba_contain(bytes, THUMB_PX, THUMB_PX, limits())
    }));
    let (w, h, rgba) = made.ok()?.ok()?;
    Some(Pixels::from_rgba(w, h, rgba))
}

/// The image for the viewer, scaled down to `FULL_PX` if larger; `None` if Rune cannot draw it.
pub(crate) fn full(bytes: &[u8]) -> Option<Pixels> {
    let made = catch_unwind(AssertUnwindSafe(|| {
        raster_rgba_contain(bytes, FULL_PX, FULL_PX, limits())
    }));
    let (w, h, rgba) = made.ok()?.ok()?;
    Some(Pixels::from_rgba(w, h, rgba))
}

/// A read arrived: it enters at the place of its order. Past `MAX_IMAGES`, the last one asked for
/// leaves, whichever read finished earlier: the refusal does not depend on who arrives first.
fn landed(c: &mut Chat, id: u64, batch: u64, got: Got) {
    match got {
        Ok((image, thumb)) => {
            insert(c, Attached { id, image, thumb });
            if c.composer.attached.len() > MAX_IMAGES {
                let last = c.composer.attached.pop().expect("more than ten");
                refuse(c, batch, last.image.name, Why::TooMany);
            }
        }
        Err((name, why)) => refuse(c, batch, name, why),
    }
}

/// In the same round, the first refusal gives the name and the reason, and the others only count.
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

/// The bytes of the field's images.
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

    /// A long screenshot (a side over 8192 px) opens, scaled to the cap, and has its thumbnail.
    #[test]
    fn a_long_screenshot_opens_and_gets_a_thumbnail() {
        let png = crate::sample::print_png(1000, 9000);
        let (w, h) = super::full(&png).expect("a 1000×9000 image opens").size();
        assert_eq!(h, super::FULL_PX, "scaled down to the cap");
        assert!(
            (w as f32 - 1000.0 * super::FULL_PX as f32 / 9000.0).abs() <= 1.0,
            "aspect kept: {w}"
        );
        let (tw, th) = super::thumb(&png).expect("and has a thumbnail").size();
        assert_eq!(th, super::THUMB_PX);
        assert!(tw < super::THUMB_PX);
    }

    /// Beyond the pixel budget the image is refused: a header that claims 60000×60000.
    #[test]
    fn an_image_beyond_the_pixel_budget_is_refused() {
        let crc = |bytes: &[u8]| {
            let mut c = !0u32;
            for b in bytes {
                c ^= u32::from(*b);
                for _ in 0..8 {
                    c = if c & 1 == 1 {
                        (c >> 1) ^ 0xEDB8_8320
                    } else {
                        c >> 1
                    };
                }
            }
            !c
        };
        let mut ihdr = b"IHDR".to_vec();
        ihdr.extend_from_slice(&60_000u32.to_be_bytes());
        ihdr.extend_from_slice(&60_000u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(&ihdr);
        png.extend_from_slice(&crc(&ihdr).to_be_bytes());
        assert!(super::full(&png).is_none());
        assert!(super::thumb(&png).is_none());
    }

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
            "the same reason"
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

    /// A read that hangs: after 20 s the hint offers to cancel; once cancelled, Enviar works again
    /// and the result that arrives afterwards is not added.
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
        assert!(
            rt.find("cancel-read").is_none(),
            "before 20 s, only the hint"
        );
        rt.frame(21.0);
        frames(&mut rt);
        assert_eq!(text_of(&rt, "cancel-read"), "Cancelar leitura");
        crate::testing::click(&mut rt, "cancel-read");
        assert_eq!(chat_of(&rt).composer.reading, 0, "Enviar works again");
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
            "the cancelled one is not added"
        );
    }

    fn frames(rt: &mut Runtime<State>) {
        rt.frame(0.016);
        rt.frame(0.016);
    }

    /// Pastes a 2×2 image; the paste frame stays alive as long as the test holds it.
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

    /// Files in a temporary folder, with these names and bytes.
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
        settle(&mut rt, "the image in the field", |rt| attached(rt) == 1);
        assert_eq!(
            chat_of(&rt).composer.field.text,
            "",
            "pasting the image writes nothing"
        );
        assert!(rt.find("thumb-1").is_some());
        assert!(
            chat_of(&rt).composer.attached[0].thumb.is_some(),
            "the thumbnail was made"
        );
        assert_eq!(chat_of(&rt).composer.attached[0].image.mime, "image/png");
        assert_eq!(text_of(&rt, "attach-hint"), "1 imagem · 1 KB");
        assert!(
            rt.find("composer-hint").is_none(),
            "in place of the key hint"
        );
        assert!(!el(&rt, "send").disabled, "the image alone can already go");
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
        settle(&mut rt, "what was dropped", |rt| {
            attached(rt) == 1 && chat_of(rt).composer.refused.is_some()
        });
        let a = &chat_of(&rt).composer.attached[0];
        assert_eq!(a.image.name.as_deref(), Some("print do erro às 14h.png"));
        assert_eq!(a.image.bytes.as_slice(), png.as_slice());
        let (w, h) = a.thumb.as_ref().expect("miniatura").size();
        assert!(w <= 256 && h <= 256 && w > h, "scaled down: {w}×{h}");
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
            "the screen reader hears it"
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
            "outside the window, the field comes back"
        );
        assert!(!chat_of(&rt).composer.dropping);
    }

    #[test]
    fn the_remove_button_takes_the_image_out() {
        let mut rt = chat_rt(Chat::default());
        let _board = paste_image(&mut rt);
        settle(&mut rt, "the image in the field", |rt| attached(rt) == 1);
        rt.click("thumb-x-1");
        frames(&mut rt);
        assert_eq!(attached(&rt), 0);
        assert!(rt.find("thumb-1").is_none());
        assert!(
            rt.find("composer-hint").is_some(),
            "the key hint comes back"
        );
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
        settle(&mut rt, "the refusal", |rt| {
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
        settle(&mut rt, "the eleven read", |rt| {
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
            "the picker is open, several at once"
        );
        rt.resolve_file_dialog_files(Some(paths)).unwrap();
        settle(&mut rt, "the picked one in the field", |rt| {
            attached(rt) == 1
        });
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
        // Drops and presses Enter in the same frame: the read has not finished yet.
        rt.drop_files(paths, MIDDLE);
        enter(&mut rt);
        rt.frame(0.016);
        assert_eq!(
            chat_of(&rt).composer.field.text,
            "migração do banco",
            "nothing left the field"
        );
        assert!(chat_of(&rt).composer.sending.is_empty(), "nothing sent");
        assert_eq!(text_of(&rt, "attach-hint"), "Lendo 1 imagem");
        assert!(el(&rt, "send").disabled, "Enviar waits for the read");
        settle(&mut rt, "the image read", |rt| attached(rt) == 1);
        assert!(
            pollster::block_on(store.messages_before(None, 10))
                .unwrap()
                .is_empty(),
            "nothing saved before the read"
        );
        enter(&mut rt);
        settle(&mut rt, "the note saved", |rt| {
            chat_of(rt).stream.cards.len() == 1
        });
        let card = &chat_of(&rt).stream.cards[0];
        assert_eq!(card.message.text, "migração do banco");
        assert_eq!(card.message.attachments.len(), 1, "with the image");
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
        settle(&mut rt, "the PNG, without waiting for the pipe", |rt| {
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
        // An endless reader (like a file that grows): stops right after 20 MB.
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
        settle(&mut rt, "the four read", |rt| {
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
        assert_eq!(chat_of(&rt).composer.refused, None, "no false error");
        assert!(!chat_of(&rt).composer.choosing);
        rt.click("attach");
        frames(&mut rt);
        assert!(rt.file_dialog_multiple(), "opens again after answering");
    }

    /// The notes chat with a worker and the fake model (which does not read images).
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
        settle(&mut rt, "the image in the field", |rt| attached(rt) == 1);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        frames(&mut rt);
        assert_eq!(attached(&rt), 0, "the field clears at once");
        settle(&mut rt, "the note saved", |rt| {
            chat_of(rt).stream.cards.len() == 1
        });
        let card = chat_of(&rt).stream.cards[0].clone();
        let id = card.message.id;
        assert_eq!(card.message.text, "");
        assert_eq!(card.message.attachments.len(), 1);
        let sha = card.message.attachments[0].sha256.clone();
        let stored = pollster::block_on(store.attachment(&sha)).unwrap();
        let pasted = board.content().unwrap().image().unwrap().png().to_vec();
        assert_eq!(stored, pasted, "the pasted bytes, saved");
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
        // Last: the sample organizes the oldest one that is waiting.
        let waiting = notes.note_with("print da fila", vec![png()], None);
        let mut chat = notes.chat();
        chat.stream.images_not_read.extend([waiting, failed, two]);
        let rt = chat_rt(chat);
        assert!(
            rt.find(&key("not-read", waiting)).is_none(),
            "still waiting"
        );
        assert!(rt.find(&key("not-read", failed)).is_none(), "not organized");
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
        assert!(rt.find(&thumb).is_some(), "the thumbnail's place");
        settle(&mut rt, "a miniatura lida do banco", |rt| {
            chat_of(rt).stream.thumbs.values().any(Option::is_some)
        });
    }
}
