//! O campo de escrever (boards 01 e 07): o texto com as marcações, a dica de teclas, enviar e a
//! lista de `#` e `@` acima do cursor.

use std::ops::Range;

use ibid_core::mentions::Offer;
use ibid_core::tags::{TagKind, tag_name, tag_spans};
use ibid_core::usecases::{NameError, valid_name};
use rune::{Cx, El, TextEdit, Tx, auto_grow, col, el, row, text, text_input};

use super::attach;
use super::parts::{Tag, chip, kbd, strong, tag};
use super::popup;
use crate::compose_text::{note_text, offerable, trigger};
use crate::i18n::T;
use crate::state::{Chat, PopupState, Screen, SendError, State};
use crate::theme::{Theme, radius, size, space, type_};
use crate::worker::{Job, Worker};

/// Muda o chat pelo campo, sem montar o fluxo de novo (ao contrário de `with_chat`), com o
/// trabalhador para pedir o que grava ou lê.
pub(crate) fn with_field<R>(
    s: &mut State,
    f: impl FnOnce(&mut Chat, Option<&Worker>) -> R,
) -> Option<R> {
    match (&s.screen, &mut s.chat) {
        (Screen::Chat, c) => Some(f(c, s.worker.as_ref())),
        (Screen::Fatal(_), _) => None,
    }
}

/// As marcações escolhidas no campo: onde ficam e o nome com o sinal (`#água viva`).
pub(crate) fn pills(field: &TextEdit) -> Vec<(Range<usize>, String)> {
    field.pills().map(|(r, id)| (r, id.to_owned())).collect()
}

/// O texto que vai para o `capture`.
pub(crate) fn note_of(chat: &Chat) -> String {
    note_text(&chat.composer.field.text, &pills(&chat.composer.field))
}

/// Os projetos que a nota já marca, pelo nome.
pub(crate) fn tagged_projects(note: &str) -> Vec<String> {
    tag_spans(note)
        .into_iter()
        .filter(|(_, k)| *k == TagKind::Project)
        .map(|(r, _)| tag_name(&note[r]).to_owned())
        .collect()
}

/// Abre, muda ou fecha a lista conforme o `#` ou `@` que o cursor está escrevendo. Um `#` novo
/// pede ao trabalhador o que oferecer, só dos repositórios dos projetos já marcados; até chegar,
/// a lista oferece o que já tinha.
pub(crate) fn sync_popup(chat: &mut Chat, worker: Option<&Worker>) {
    let f = &chat.composer.field;
    let ranges: Vec<Range<usize>> = f.pills().map(|(r, _)| r).collect();
    let Some(at) = (f.focused && f.anchor == f.focus)
        .then(|| trigger(&f.text, f.focus, &ranges))
        .flatten()
    else {
        chat.composer.popup = None;
        return;
    };
    let same = chat
        .composer
        .popup
        .take()
        .filter(|p| p.at.start == at.start && p.at.sigil == at.sigil);
    if same.is_none()
        && let Some(w) = worker
    {
        // Uma leitura por `#` ou `@` escrito, não por tecla.
        let _ = w.send(Job::LoadSource(tagged_projects(&note_of(chat))));
    }
    let (selected, closed_at) = match same {
        Some(p) if p.at.query == at.query => (p.selected, p.closed_at),
        Some(p) => (0, p.closed_at),
        None => (0, None),
    };
    // Só nomes que uma marcação lê inteiros; "Criar" nunca para um nome que o core recusa.
    let mut offers =
        ibid_core::mentions::offers(at.sigil, &at.query, &offerable(&chat.composer.source));
    if let Some(Offer::CreateProject(n) | Offer::CreatePerson(n)) = &offers.create
        && !valid_name(n)
    {
        offers.create = None;
    }
    chat.composer.popup = Some(PopupState {
        offers,
        at,
        selected,
        closed_at,
    });
}

/// Uma nota que não foi guardada volta ao campo, com as marcações: depois das que já voltaram e
/// antes do que se escreveu desde então em outra linha, numa linha só dela (começa uma linha e,
/// se vem texto depois, termina com uma quebra). Nunca no meio de uma linha.
// shortcut: `restored` é um tamanho em bytes; se a pessoa edita as notas que voltaram antes de a
// próxima voltar, ela entra no ponto antigo (ajustado ao texto). Marcar o trecho no campo resolveria.
pub(crate) fn put_back(c: &mut Chat, note: &TextEdit) {
    let f = &mut c.composer.field;
    let caret = f.focus;
    let mut at = c.composer.restored.min(f.text.len());
    while !f.text.is_char_boundary(at) {
        at -= 1;
    }
    // Um ponto no meio de uma linha (a pessoa editou ou escreveu colado) vai para depois dela: a
    // frase da pessoa não se parte, e a nota continua depois das que voltaram antes.
    if at > 0 && !f.text[..at].ends_with('\n') {
        at = f.text[at..].find('\n').map_or(f.text.len(), |n| at + n + 1);
    }
    let after = f.text.len() - at;
    f.set_caret(at);
    if at > 0 && !f.text[..at].ends_with('\n') {
        f.insert("\n");
    }
    let mut from = 0;
    for (r, id) in note.pills() {
        f.insert(&note.text[from..r.start]);
        f.insert_pill(id, &note.text[r.clone()]);
        from = r.end;
    }
    f.insert(&note.text[from..]);
    if after > 0 {
        f.insert("\n");
    }
    // A próxima que voltar começa aqui: no começo da linha do que se escreveu.
    c.composer.restored = f.focus;
    let grew = f.text.len() - at - after;
    f.set_caret(if caret >= at { caret + grew } else { caret });
}

/// Enter ou "Enviar": a nota e as imagens vão para o trabalhador e o campo limpa na hora; se ela
/// não for guardada, o texto e as imagens voltam ao campo. Campo vazio e sem imagem, ou imagem
/// ainda sendo lida, não faz nada; sem banco ou sem trabalhador, tudo fica.
pub(crate) fn submit(s: &mut State, tx: &mut Tx) {
    let sent = with_field(s, |c, w| {
        let note = note_of(c);
        // Com uma imagem ainda sendo lida, Enter espera: ela iria faltar na nota.
        if c.composer.reading > 0 || (note.trim().is_empty() && c.composer.attached.is_empty()) {
            return false;
        }
        let images = c
            .composer
            .attached
            .iter()
            .map(|a| a.image.clone())
            .collect();
        let sent = w.and_then(|w| w.send(Job::Send { text: note, images }).ok());
        let Some(seq) = sent else {
            c.composer.send_error = Some(SendError::Note);
            return false;
        };
        c.composer.sending.push((
            seq,
            c.composer.field.clone(),
            std::mem::take(&mut c.composer.attached),
        ));
        c.composer.field.clear();
        c.composer.restored = 0;
        c.composer.popup = None;
        c.composer.send_error = None;
        c.composer.refused = None;
        true
    });
    if sent == Some(true) {
        tx.scroll_to_bottom("stream");
    }
}

pub(crate) fn view(chat: &Chat, t: &Theme, tr: &T, cx: &mut Cx<State>) -> El {
    let style = chip(t);
    let field = text_input(&chat.composer.field, type_::BODY)
        .key("field")
        .label(tr.placeholder())
        .placeholder(tr.placeholder(), t.text_placeholder)
        .color(t.text)
        .w_full()
        .pill_style(move |_| style)
        .on_edit_opt(|s: &mut State| match (&s.screen, &mut s.chat) {
            (Screen::Chat, c) => Some(&mut c.composer.field),
            (Screen::Fatal(_), _) => None,
        })
        .on_input_change(|s: &mut State, _: &mut Tx| {
            with_field(s, |c, w| {
                c.composer.send_error = None;
                c.composer.refused = None;
                sync_popup(c, w);
            });
        })
        .on_input_key(popup::on_key)
        .on_input_paste(crate::attach::paste)
        .on_submit(submit);
    let mut input = col()
        .key("field-box")
        .px(space::S16)
        .pt(space::S16)
        .pb(space::S4)
        .min_h(size::INPUT_MIN);
    // `.composer.is-drop`: no lugar do texto, onde soltar; o texto fica, escondido, para voltar.
    input = if chat.composer.dropping {
        input
            .child(auto_grow(field, 1, size::FIELD_LINES).opacity(0.0).inert())
            .child(attach::drop_here(t, tr))
    } else {
        input.child(auto_grow(field, 1, size::FIELD_LINES))
    };
    let left = match &chat.composer.send_error {
        Some(e) => error(t, tr, e),
        None if chat.shell.closing => text(tr.closing())
            .key("closing")
            .font(type_::HINT)
            .color(t.text_muted)
            .min_w(0.0)
            .shrink()
            .wrap(),
        None => attach::status(chat, t, tr).unwrap_or_else(|| hint(t, tr)),
    };
    let ready = chat.composer.reading == 0
        && (!note_of(chat).trim().is_empty() || !chat.composer.attached.is_empty());
    let mut bar = row()
        .items_center()
        .gap(space::S8)
        .padding(space::S8)
        .child(attach::button(t, tr))
        .child(left)
        .child(el().grow(1.0))
        .child(send(t, tr, ready));
    if chat.composer.dropping {
        bar = bar.opacity(0.4);
    }
    let focused = chat.composer.field.focused;
    let edge = match (chat.composer.dropping, focused) {
        (true, _) => t.primary,
        (false, true) => t.focus,
        (false, false) => t.border,
    };
    let mut composer = col()
        .key("composer")
        .w_full()
        .max_w(size::CONTENT)
        .border(size::STROKE, edge)
        .radius(radius::LG)
        .fill(t.surface)
        .child(input);
    if chat.composer.dropping {
        composer = composer.border_dash(space::S4, space::S4);
    }
    if !chat.composer.attached.is_empty() {
        composer = composer.child(attach::thumbs(chat, t, tr));
    }
    composer = composer.child(bar);
    if !focused && !chat.composer.dropping {
        composer = composer.hover_border(t.border_hover);
    }
    // A lista fica no x do cursor, acima da borda de cima do campo: não cobre o que se escreve.
    if let (Some(p), Some(caret), Some(edge)) =
        (popup::shown(chat), cx.caret("field"), cx.layout("composer"))
    {
        let at = [caret[0], edge[1], caret[2].max(1.0), 0.0];
        composer = composer.child(popup::view(chat, p, t, tr, at));
    }
    composer
}

/// `.hint`: as teclas de marcar e de nova linha. Numa janela estreita é ela que encolhe.
fn hint(t: &Theme, tr: &T) -> El {
    let hint_text = |s: &'static str| text(s).font(type_::HINT).color(t.text_muted);
    row()
        .key("composer-hint")
        .shrink()
        .min_w(0.0)
        .clip_x()
        .items_center()
        .gap(space::S8)
        .child(kbd(t, tr.hash()))
        .child(hint_text(tr.hint_project()))
        .child(kbd(t, tr.at()))
        .child(hint_text(tr.hint_person()))
        .child(kbd(t, tr.shift_enter()))
        .child(hint_text(tr.hint_newline()))
}

/// A etiqueta e o porquê de `e`: os da janela e os que o leitor de tela ouve.
pub(crate) fn error_parts<'a>(tr: &'a T, e: &SendError) -> (&'a str, &'a str) {
    let why = |n: &NameError, taken| match n {
        NameError::Empty => tr.name_empty(),
        NameError::Reserved => tr.name_reserved(),
        NameError::Taken => taken,
        NameError::Invalid => tr.name_invalid(),
        NameError::Store(_) => tr.create_no_answer(),
    };
    match e {
        SendError::Note => (tr.not_saved(), tr.store_no_answer()),
        SendError::NotShown => (tr.not_shown(), tr.reload_no_answer()),
        SendError::Project(n) => (tr.project_not_created(), why(n, tr.project_taken())),
        SendError::Person(n) => (tr.person_not_created(), why(n, tr.person_taken())),
        SendError::Store => (tr.not_done(), tr.create_no_answer()),
        SendError::Internal => (tr.not_done(), tr.internal_error()),
    }
}

/// No lugar da dica, o que não foi gravado e por quê (como "Não anexado" do board 07).
fn error(t: &Theme, tr: &T, e: &SendError) -> El {
    let (what, why) = error_parts(tr, e);
    row()
        .key("send-error")
        .shrink()
        .min_w(0.0)
        .clip_x()
        .items_center()
        .gap(space::S8)
        .child(tag(t, Tag::Danger, "send-error-tag", what.into()))
        .child(
            text(why)
                .key("send-error-why")
                .font(type_::HINT)
                .color(t.text_muted)
                .min_w(0.0)
                .shrink()
                .wrap(),
        )
}

/// `.btn.sm.primary`: o único botão principal da tela; desabilitado com o campo vazio.
fn send(t: &Theme, tr: &T, ready: bool) -> El {
    let base = row()
        .key("send")
        .role("button")
        .label(tr.send())
        .h(size::CONTROL)
        .px(space::S16)
        .radius(radius::MD)
        .items_center()
        .gap(space::S8);
    if !ready {
        return base
            .disabled(true)
            .fill(t.fill_2)
            .child(
                text(tr.send())
                    .font(strong(type_::SMALL))
                    .color(t.text_disabled),
            )
            .child(text(tr.enter()).font(type_::SMALL).color(t.text_disabled));
    }
    // `.btn.primary .kbd`: a cor do texto, sem borda, a 75 %.
    base.focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .fill(t.primary)
        .hover_fill(t.primary_hover)
        .press_fill(t.primary_pressed)
        .child(
            text(tr.send())
                .font(strong(type_::SMALL))
                .color(t.on_primary),
        )
        .child(
            text(tr.enter())
                .font(type_::SMALL)
                .color(t.on_primary)
                .opacity(0.75),
        )
        .on_press(submit)
}

#[cfg(test)]
mod tests {
    use rune::{ClipboardContent, Ime, Key, KeyEvent, Mods, Runtime, clipboard};

    use std::sync::Arc;

    use ibid_core::ports::Clock;
    use ibid_core::testing::FixedClock;
    use ibid_store_sqlite::SqliteStore;
    use pollster::block_on;

    use crate::sample::{MARIA, SITE, mentions};
    use crate::state::{Chat, SendError, State};
    use crate::testing::{TestBackend, chat_of, chat_rt, el, settle, text_of, worker_rt};

    /// O chat com o campo em foco: o clique foca, como a pessoa faz.
    fn focused(chat: Chat) -> Runtime<State> {
        let mut rt = chat_rt(chat);
        let (x, y) = rt.find("field").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        assert!(chat_of(&rt).composer.field.focused, "o clique foca o campo");
        rt
    }

    /// Sem banco, com a lista de exemplo.
    fn offline() -> Runtime<State> {
        focused(Chat {
            composer: crate::state::Composer {
                source: mentions(),
                ..Default::default()
            },
            ..Default::default()
        })
    }

    /// Um banco numa pasta temporária, que vive enquanto a pasta viver.
    struct Db {
        dir: tempfile::TempDir,
        store: Arc<SqliteStore>,
        clock: FixedClock,
    }

    fn db() -> Db {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(SqliteStore::open(&dir.path().join("ibid de teste.db")).unwrap());
        let clock = FixedClock::at("2026-12-18T14:02:00Z");
        Db { dir, store, clock }
    }

    /// O chat com um trabalhador sobre `db`, sem modelo, e o campo em foco.
    fn on(db: &Db) -> Runtime<State> {
        let backend = TestBackend::new(
            db.store.clone(),
            FixedClock::at(&db.clock.now().to_rfc3339()),
            None,
        );
        let chat = crate::load::load_chat(&*db.store, &db.clock, crate::load::PAGE).unwrap();
        let mut rt = worker_rt(chat, backend);
        let (x, y) = rt.find("field").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        rt
    }

    /// Com um banco numa pasta temporária e o trabalhador.
    fn with_db() -> (Db, Runtime<State>) {
        let db = db();
        let rt = on(&db);
        (db, rt)
    }

    /// Espera as notas guardadas aparecerem no fluxo.
    fn stored_soon(rt: &mut Runtime<State>, n: usize) -> Vec<String> {
        settle(rt, "a nota guardada no fluxo", |rt| {
            chat_of(rt).stream.cards.len() >= n
        });
        stored(rt)
    }

    fn press(rt: &mut Runtime<State>, key: Key, mods: Mods) {
        rt.key(KeyEvent { key, mods });
        rt.frame(0.016);
        rt.frame(0.016);
    }

    fn hit(rt: &mut Runtime<State>, key: Key) {
        press(rt, key, Mods::default());
    }

    fn typ(rt: &mut Runtime<State>, s: &str) {
        for c in s.chars() {
            hit(rt, Key::Text(c.to_string()));
        }
    }

    fn text(rt: &Runtime<State>) -> String {
        chat_of(rt).composer.field.text.clone()
    }

    fn pills(rt: &Runtime<State>) -> Vec<String> {
        chat_of(rt)
            .composer
            .field
            .pills()
            .map(|(r, _)| chat_of(rt).composer.field.text[r].to_owned())
            .collect()
    }

    fn stored(rt: &Runtime<State>) -> Vec<String> {
        chat_of(rt)
            .stream
            .cards
            .iter()
            .map(|c| c.message.text.clone())
            .collect()
    }

    const SHIFT: Mods = Mods {
        shift: true,
        ..Mods::NONE
    };

    #[test]
    fn the_field_is_focused_when_the_chat_opens() {
        let mut rt = chat_rt(Chat::default());
        typ(&mut rt, "água");
        assert_eq!(text(&rt), "água", "escreve sem clicar antes");
        let focus = crate::theme::theme(false).focus.hex();
        assert_eq!(el(&rt, "composer").border_color.unwrap().hex(), focus);
    }

    #[test]
    fn accents_arrive_by_key_and_by_the_input_method() {
        let mut rt = offline();
        typ(&mut rt, "ação não");
        rt.ime(Ime::Preedit("´".into(), Some((0, 2)), Vec::new()));
        rt.frame(0.016);
        rt.ime(Ime::Commit(" é só".into()));
        rt.frame(0.016);
        assert_eq!(text(&rt), "ação não é só");
    }

    #[test]
    fn enter_sends_and_clears_and_shift_enter_is_a_new_line() {
        let (_dir, mut rt) = with_db();
        typ(&mut rt, "migração do banco");
        press(&mut rt, Key::Enter, SHIFT);
        assert_eq!(
            text(&rt),
            "migração do banco\n",
            "Shift+Enter só quebra a linha"
        );
        assert!(stored(&rt).is_empty());
        typ(&mut rt, "não é só trocar");
        hit(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "", "o campo limpa na hora");
        assert_eq!(
            stored_soon(&mut rt, 1),
            ["migração do banco\nnão é só trocar"]
        );
        assert!(chat_of(&rt).composer.field.focused, "e fica em foco");
        assert!(el(&rt, "send").disabled);
    }

    #[test]
    fn enter_on_an_empty_or_blank_field_does_nothing() {
        let (_dir, mut rt) = with_db();
        assert!(el(&rt, "send").disabled, "vazio: Enviar desabilitado");
        hit(&mut rt, Key::Enter);
        typ(&mut rt, "   ");
        assert!(el(&rt, "send").disabled, "só espaços: desabilitado");
        hit(&mut rt, Key::Enter);
        assert!(stored(&rt).is_empty());
        assert!(chat_of(&rt).composer.send_error.is_none());
    }

    #[test]
    fn the_send_button_sends_and_is_the_only_primary_one() {
        let (_dir, mut rt) = with_db();
        typ(&mut rt, "água viva");
        for _ in 0..30 {
            rt.frame(0.05);
        }
        let send = el(&rt, "send");
        assert!(!send.disabled);
        let primary = crate::theme::theme(false).primary.hex();
        assert_eq!(send.fill.hex(), primary);
        let primaries = rt
            .elements()
            .into_iter()
            .filter(|e| e.fill.hex() == primary)
            .count();
        assert_eq!(primaries, 1, "um só botão principal");
        rt.click("send");
        rt.frame(0.016);
        assert_eq!(text(&rt), "");
        assert_eq!(stored_soon(&mut rt, 1), ["água viva"]);
    }

    #[test]
    fn a_note_that_could_not_be_stored_stays_in_the_field() {
        let mut rt = offline();
        typ(&mut rt, "ação importante");
        hit(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "ação importante", "o texto não se perde");
        assert_eq!(chat_of(&rt).composer.send_error, Some(SendError::Note));
        assert_eq!(text_of(&rt, "send-error-tag"), "Não guardada");
        assert_eq!(
            text_of(&rt, "send-error-why"),
            "o banco de notas não respondeu. O texto continua no campo; Enter tenta de novo."
        );
        assert!(
            rt.find("composer-hint").is_none(),
            "o erro fica no lugar da dica"
        );
        typ(&mut rt, "!");
        assert!(
            chat_of(&rt).composer.send_error.is_none(),
            "escrever tira o aviso"
        );
    }

    #[test]
    fn hash_lists_projects_issues_and_pulls_above_the_caret() {
        let mut rt = offline();
        typ(&mut rt, "reunião do ");
        assert!(rt.find("popup").is_none());
        typ(&mut rt, "#");
        assert_eq!(text_of(&rt, "popup-projects"), "Projetos");
        assert_eq!(text_of(&rt, "popup-issues"), "Issues em");
        assert_eq!(
            text_of(&rt, "popup-issues-place"),
            "notas",
            "o projeto do repositório, como no board"
        );
        assert_eq!(text_of(&rt, "popup-pulls"), "PRs em");
        assert_eq!(text_of(&rt, "popup-pulls-place"), "notas");
        // Um repositório de dois projetos: o nome dele, como está gravado.
        let mut two = mentions();
        two.linked
            .push(("acme/site".parse().unwrap(), "site da cooperativa".into()));
        let mut rt = focused(Chat {
            composer: crate::state::Composer {
                source: two,
                ..Default::default()
            },
            ..Default::default()
        });
        typ(&mut rt, "reunião do #");
        assert_eq!(text_of(&rt, "popup-issues-place"), "acme/site");
        let popup = rt.presented("popup").unwrap().0;
        let caret = rt.presented("field").unwrap().0;
        assert!(
            popup[1] + popup[3] <= caret[1],
            "acima do campo: {popup:?} {caret:?}"
        );
        assert!(
            popup[0] > caret[0] + 40.0,
            "junto do cursor, não da borda: {popup:?}"
        );
        assert_eq!(popup[2], 320.0);
        assert!(
            rt.presented("popup-list").unwrap().0[3] <= 272.0 + 0.5,
            "a lista longa rola"
        );
    }

    #[test]
    fn arrows_and_enter_insert_a_pill_and_backspace_removes_it_whole() {
        let mut rt = offline();
        typ(&mut rt, "ver #");
        hit(&mut rt, Key::Down);
        hit(&mut rt, Key::Down);
        hit(&mut rt, Key::Up);
        assert_eq!(chat_of(&rt).composer.popup.as_ref().unwrap().selected, 1);
        hit(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "ver #notas-fiscais-importador-legado ");
        assert_eq!(pills(&rt), ["#notas-fiscais-importador-legado"]);
        assert!(rt.find("popup").is_none(), "a lista fecha");
        assert!(stored(&rt).is_empty(), "Enter marcou, não enviou");
        hit(&mut rt, Key::Backspace);
        hit(&mut rt, Key::Backspace);
        assert_eq!(text(&rt), "ver ", "a marcação sai inteira");
    }

    #[test]
    fn tab_picks_too_and_a_long_name_goes_quoted_to_the_note() {
        let db = db();
        // Com banco, a lista vem do banco: a pessoa precisa existir.
        block_on(ibid_core::usecases::create_person(
            &*db.store, &db.clock, MARIA,
        ))
        .unwrap();
        let mut rt = on(&db);
        typ(&mut rt, "reunião com a ");
        typ(&mut rt, "@mari");
        settle(&mut rt, "a lista lida do banco", |rt| {
            !chat_of(rt).composer.source.people.is_empty()
        });
        hit(&mut rt, Key::Tab);
        assert_eq!(pills(&rt), [format!("@{MARIA}")]);
        typ(&mut rt, "sobre a ação");
        hit(&mut rt, Key::Enter);
        assert_eq!(
            stored_soon(&mut rt, 1),
            [format!("reunião com a @\"{MARIA}\" sobre a ação")]
        );
    }

    /// Aperta e solta com o mouse onde `key` está desenhada, um quadro entre os dois.
    fn mouse(rt: &mut Runtime<State>, key: &str) {
        let [x, y, w, h] = rt.presented(key).unwrap().0;
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        rt.pointer_down(x, y);
        rt.frame(0.016);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        rt.frame(0.016);
    }

    #[test]
    fn a_mouse_click_on_an_offer_picks_it_and_the_field_keeps_focus() {
        let mut rt = offline();
        typ(&mut rt, "ver #");
        mouse(&mut rt, "opt-1");
        assert_eq!(pills(&rt), ["#notas-fiscais-importador-legado"]);
        assert!(
            chat_of(&rt).composer.field.focused,
            "o campo continua em foco"
        );
        assert!(rt.find("popup").is_none());
        typ(&mut rt, "ação");
        assert_eq!(text(&rt), "ver #notas-fiscais-importador-legado ação");
    }

    #[test]
    fn a_press_on_a_section_title_or_the_list_padding_keeps_the_field_and_the_list() {
        let mut rt = offline();
        typ(&mut rt, "ver #");
        mouse(&mut rt, "popup-projects");
        assert!(
            chat_of(&rt).composer.field.focused,
            "o título não tira o foco do campo"
        );
        assert!(rt.find("popup").is_some(), "nem fecha a lista");
        let [x, y, ..] = rt.presented("popup").unwrap().0;
        rt.pointer_down(x + 2.0, y + 2.0);
        rt.frame(0.016);
        rt.pointer_up(x + 2.0, y + 2.0);
        rt.frame(0.016);
        rt.frame(0.016);
        assert!(
            chat_of(&rt).composer.field.focused,
            "a borda da lista não tira o foco"
        );
        assert!(rt.find("popup").is_some(), "nem fecha a lista");
        typ(&mut rt, "no");
        assert_eq!(text(&rt), "ver #no", "a escrita continua");
    }

    #[test]
    fn a_locked_database_keeps_the_note_and_its_pills_in_the_field() {
        let db = db();
        block_on(ibid_core::usecases::create_project(
            &*db.store, &db.clock, "notas",
        ))
        .unwrap();
        db.store
            .set_busy_timeout(std::time::Duration::from_millis(50))
            .unwrap();
        let mut rt = on(&db);
        let file = db.dir.path().join("ibid de teste.db");
        typ(&mut rt, "migração #nota");
        settle(&mut rt, "a lista lida do banco", |rt| {
            !chat_of(rt).composer.source.projects.is_empty()
        });
        hit(&mut rt, Key::Enter);
        typ(&mut rt, "não é só trocar");
        let before = text(&rt);
        assert_eq!(pills(&rt), ["#notas"]);

        let lock = rusqlite::Connection::open(&file).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        hit(&mut rt, Key::Enter);
        settle(&mut rt, "o aviso de não guardada", |rt| {
            chat_of(rt).composer.send_error.is_some()
        });
        assert_eq!(text(&rt), before, "o texto volta ao campo");
        assert_eq!(pills(&rt), ["#notas"], "as marcações ficam");
        assert_eq!(chat_of(&rt).composer.send_error, Some(SendError::Note));
        assert_eq!(text_of(&rt, "send-error-tag"), "Não guardada");
        assert!(stored(&rt).is_empty());

        lock.execute_batch("ROLLBACK").unwrap();
        hit(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "");
        assert_eq!(stored_soon(&mut rt, 1), ["migração #notas não é só trocar"]);
    }

    /// Fechar com uma nota sendo guardada: a janela espera, diz por quê e fecha depois.
    #[test]
    fn quitting_while_a_note_is_being_stored_waits_for_it_then_quits() {
        let db = db();
        db.store
            .set_busy_timeout(std::time::Duration::from_secs(3))
            .unwrap();
        let mut rt = on(&db);
        let file = db.dir.path().join("ibid de teste.db");
        let lock = rusqlite::Connection::open(&file).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        typ(&mut rt, "enviada ao fechar: migração");
        hit(&mut rt, Key::Enter);
        assert_eq!(
            rt.request_quit(rune::QuitReason::User),
            rune::QuitResponse::Defer,
            "a nota ainda não foi guardada"
        );
        rt.frame(0.016);
        assert!(!rt.quitted());
        assert_eq!(
            text_of(&rt, "closing"),
            "Guardando a nota; a janela fecha em seguida."
        );
        lock.execute_batch("ROLLBACK").unwrap();
        // Guardada, a janela fecha. (O runtime sem janela guarda o pedido feito de dentro de um
        // evento sem atendê-lo: o teste o lê.)
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut asked = None;
        while asked.is_none() {
            assert!(std::time::Instant::now() < limit, "não pediu para fechar");
            rt.frame(0.016);
            asked = rt.take_shell_request();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(asked, Some(rune::Shell::Quit));
        let saved: Vec<String> = block_on(ibid_core::ports::Store::messages_before(
            &*db.store, None, 10,
        ))
        .unwrap()
        .into_iter()
        .map(|m| m.text)
        .collect();
        assert_eq!(saved, ["enviada ao fechar: migração"]);
    }

    /// A nota não foi guardada: a janela fica aberta, com o texto de volta e «Não guardada».
    #[test]
    fn quitting_while_a_note_fails_to_be_stored_keeps_the_window_open_with_the_text() {
        let db = db();
        db.store
            .set_busy_timeout(std::time::Duration::from_millis(500))
            .unwrap();
        let mut rt = on(&db);
        let file = db.dir.path().join("ibid de teste.db");
        let lock = rusqlite::Connection::open(&file).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        typ(&mut rt, "não é só trocar o banco");
        hit(&mut rt, Key::Enter);
        assert_eq!(
            rt.request_quit(rune::QuitReason::User),
            rune::QuitResponse::Defer
        );
        settle(&mut rt, "o aviso de não guardada", |rt| {
            chat_of(rt).composer.send_error.is_some()
        });
        for _ in 0..5 {
            rt.frame(0.016);
        }
        assert_eq!(rt.take_shell_request(), None, "a janela fica");
        assert!(!rt.quitted());
        assert_eq!(text(&rt), "não é só trocar o banco");
        assert_eq!(text_of(&rt, "send-error-tag"), "Não guardada");
        assert!(rt.find("closing").is_none());
        lock.execute_batch("ROLLBACK").unwrap();
    }

    #[test]
    fn a_locked_database_brings_the_text_and_both_images_back_and_the_retry_stores_them_once() {
        let db = db();
        db.store
            .set_busy_timeout(std::time::Duration::from_millis(50))
            .unwrap();
        let mut rt = on(&db);
        let file = db.dir.path().join("ibid de teste.db");
        let pics = tempfile::tempdir().unwrap();
        let bytes = [
            crate::sample::print_png(64, 40),
            crate::sample::print_png(40, 64),
        ];
        let paths: Vec<_> = ["print do erro às 14h.png", "lousa da reunião.png"]
            .iter()
            .zip(&bytes)
            .map(|(name, b)| {
                let p = pics.path().join(name);
                std::fs::write(&p, b).unwrap();
                p
            })
            .collect();
        typ(&mut rt, "prints da migração");
        rt.drop_files(paths, Some((640.0, 300.0)));
        settle(&mut rt, "as duas no campo", |rt| {
            chat_of(rt).composer.attached.len() == 2
        });

        let lock = rusqlite::Connection::open(&file).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        hit(&mut rt, Key::Enter);
        settle(&mut rt, "o aviso de não guardada", |rt| {
            chat_of(rt).composer.send_error.is_some()
        });
        assert_eq!(text(&rt), "prints da migração");
        let back: Vec<Vec<u8>> = chat_of(&rt)
            .composer
            .attached
            .iter()
            .map(|a| a.image.bytes.to_vec())
            .collect();
        assert_eq!(
            back, bytes,
            "as duas de volta, com os mesmos bytes, na ordem"
        );
        assert!(stored(&rt).is_empty());

        lock.execute_batch("ROLLBACK").unwrap();
        hit(&mut rt, Key::Enter);
        stored_soon(&mut rt, 1);
        let cards = &chat_of(&rt).stream.cards;
        assert_eq!(cards.len(), 1, "uma mensagem só");
        assert_eq!(cards[0].message.attachments.len(), 2);
        assert!(chat_of(&rt).composer.attached.is_empty());
    }

    #[test]
    fn a_quoted_query_finds_a_name_with_spaces_and_the_pick_replaces_the_quote() {
        let mut rt = offline();
        typ(&mut rt, "no #\"água vi");
        assert!(rt.find("popup").is_some(), "a lista abre com aspas");
        assert_eq!(text_of(&rt, "opt-0"), "água viva");
        hit(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "no #água viva ");
        assert_eq!(pills(&rt), ["#água viva"]);
    }

    #[test]
    fn create_is_offered_for_the_unquoted_text_and_never_for_a_name_the_core_refuses() {
        let mut rt = offline();
        typ(&mut rt, "#\"nova frente");
        let create = chat_of(&rt)
            .composer
            .popup
            .as_ref()
            .unwrap()
            .offers
            .create
            .clone();
        assert_eq!(
            create,
            Some(ibid_core::mentions::Offer::CreateProject(
                "nova frente".into()
            ))
        );
        hit(&mut rt, Key::Escape);
        let mut rt = offline();
        typ(&mut rt, "#ab\"c");
        let p = chat_of(&rt).composer.popup.as_ref().unwrap();
        assert_eq!(p.offers.create, None, "aspas no nome: sem Criar");
    }

    /// A lista inteira dentro da janela e acima da borda de cima do campo.
    fn above_the_field(rt: &Runtime<State>, size: (f32, f32)) {
        let popup = rt.presented("popup").expect("a lista abre").0;
        let composer = rt.presented("composer").unwrap().0;
        assert!(popup[1] >= -0.5, "dentro da janela: {popup:?}");
        assert!(
            popup[0] + popup[2] <= size.0 + 0.5,
            "dentro da janela: {popup:?}"
        );
        assert!(
            popup[1] + popup[3] <= composer[1] + 0.5,
            "não cobre o campo: {popup:?} {composer:?}"
        );
        assert!(popup[3] >= 40.0, "alguma opção à mostra: {popup:?}");
    }

    #[test]
    fn the_list_sits_above_the_field_border_and_inside_small_windows() {
        let mut rt = chat_rt(Chat {
            composer: crate::state::Composer {
                source: mentions(),
                ..Default::default()
            },
            ..Default::default()
        });
        typ(&mut rt, "ver #");
        above_the_field(&rt, crate::app::SIZE);
        let caret = rt.presented("popup").unwrap().0;
        assert!(
            caret[0] > rt.presented("composer").unwrap().0[0] + 20.0,
            "no x do cursor"
        );

        let size = (720.0, 480.0);
        let mut rt = crate::testing::rt_sized(
            crate::testing::chat_state(Chat {
                composer: crate::state::Composer {
                    source: mentions(),
                    ..Default::default()
                },
                ..Default::default()
            }),
            size,
            false,
        );
        for i in 0..7 {
            typ(&mut rt, &format!("linha {i} da migração"));
            press(&mut rt, Key::Enter, SHIFT);
        }
        typ(&mut rt, "fim #");
        above_the_field(&rt, size);

        let size = (1280.0, 220.0);
        let mut rt = crate::testing::rt_sized(
            crate::testing::chat_state(Chat {
                composer: crate::state::Composer {
                    source: mentions(),
                    ..Default::default()
                },
                ..Default::default()
            }),
            size,
            false,
        );
        typ(&mut rt, "#");
        above_the_field(&rt, size);
    }

    #[test]
    fn a_pill_in_the_field_takes_no_extra_space_after_it() {
        let mut rt = chat_rt(Chat::default());
        rt.update(|s, _| {
            if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                c.composer.field.insert("ver ");
                c.composer.field.insert_pill("@João", "@João");
                c.composer.field.insert("x");
            }
        });
        rt.frame(0.016);
        let field = rt.presented("field").unwrap().0;
        let fill = crate::theme::theme(false).fill_2;
        let line = |r: [f32; 4]| r[1] >= field[1] && r[1] < field[1] + 30.0;
        let pill = rt
            .instances()
            .iter()
            .find(|i| {
                line(i.rect) && i.rect[2] > 30.0 && i.rect[2] < 100.0 && {
                    let f = fill.hex();
                    let ch = |k: usize| {
                        f32::from(u8::from_str_radix(&f[1 + 2 * k..3 + 2 * k], 16).unwrap()) / 255.0
                    };
                    (0..3).all(|k| (i.fill[k] - ch(k)).abs() < 0.02)
                }
            })
            .map(|i| i.rect)
            .expect("o fundo da marcação");
        let end = pill[0] + pill[2];
        let next = rt
            .instances()
            .iter()
            .filter(|i| {
                line(i.rect) && i.rect[0] >= end - 2.0 && i.rect[2] > 4.0 && i.rect[3] < 16.0
            })
            .map(|i| i.rect[0])
            .fold(f32::MAX, f32::min);
        assert!(
            next - end <= 1.5,
            "a letra depois da marcação: {next} vs {end}"
        );
    }

    #[test]
    fn escape_closes_the_list_until_the_query_changes() {
        let mut rt = offline();
        typ(&mut rt, "#no");
        assert!(rt.find("popup").is_some());
        hit(&mut rt, Key::Escape);
        assert!(rt.find("popup").is_none(), "Escape fecha");
        assert_eq!(text(&rt), "#no", "e não mexe no texto");
        rt.frame(0.016);
        assert!(rt.find("popup").is_none(), "fica fechada");
        typ(&mut rt, "t");
        assert!(rt.find("popup").is_some(), "outra consulta abre de novo");
        hit(&mut rt, Key::Backspace);
        assert_eq!(text(&rt), "#no");
        assert!(
            rt.find("popup").is_none(),
            "a consulta fechada continua fechada"
        );
    }

    #[test]
    fn shift_enter_with_the_list_open_adds_a_line_and_picks_nothing() {
        let mut rt = offline();
        typ(&mut rt, "#no");
        press(&mut rt, Key::Enter, SHIFT);
        assert_eq!(text(&rt), "#no\n");
        assert!(pills(&rt).is_empty());
        assert!(stored(&rt).is_empty());
    }

    #[test]
    fn arrows_wrap_both_ways() {
        let mut rt = offline();
        typ(&mut rt, "@jo");
        let n = super::popup::rows(&chat_of(&rt).composer.popup.as_ref().unwrap().offers).len();
        assert!(n >= 2);
        let sel = |rt: &Runtime<State>| chat_of(rt).composer.popup.as_ref().unwrap().selected;
        hit(&mut rt, Key::Up);
        assert_eq!(sel(&rt), n - 1, "de cima para a última");
        hit(&mut rt, Key::Down);
        assert_eq!(sel(&rt), 0, "da última para a primeira");
    }

    #[test]
    fn the_list_hides_when_the_field_loses_focus_or_has_a_selection() {
        let mut rt = offline();
        typ(&mut rt, "ver #no");
        assert!(rt.find("popup").is_some());
        // Seleção que termina no cursor: a consulta é a mesma, só a seleção fecha a lista.
        rt.update(|s, _| {
            if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                c.composer.field.anchor = 0;
            }
        });
        rt.frame(0.016);
        let f = &chat_of(&rt).composer.field;
        assert_ne!(f.anchor, f.focus, "seleção");
        assert!(rt.find("popup").is_none(), "com seleção, fechada");
        hit(&mut rt, Key::End);
        assert!(rt.find("popup").is_some(), "sem seleção, abre de novo");
        // Apertar fora do campo tira o foco dele.
        let [x, y, ..] = rt.presented("stream").unwrap().0;
        rt.pointer_down(x + 10.0, y + 10.0);
        rt.pointer_up(x + 10.0, y + 10.0);
        rt.frame(0.016);
        rt.frame(0.016);
        assert!(!chat_of(&rt).composer.field.focused, "sem foco");
        assert!(rt.find("popup").is_none(), "sem foco, fechada");
    }

    #[test]
    fn the_stream_goes_to_the_bottom_after_sending() {
        let db = db();
        for i in 0..30 {
            db.clock.advance(1);
            let text = format!("nota {i}: a migração não é só ação");
            block_on(ibid_core::usecases::capture(
                &*db.store,
                &db.clock,
                &text,
                vec![],
            ))
            .unwrap();
        }
        let mut rt = on(&db);
        rt.frame(0.016);
        rt.update(|_, tx| tx.scroll_to_instant("stream", 0.0, 0.0));
        rt.frame(0.016);
        typ(&mut rt, "água viva no fim");
        hit(&mut rt, Key::Enter);
        stored_soon(&mut rt, 31);
        for _ in 0..60 {
            rt.frame(0.05);
        }
        let last = chat_of(&rt).stream.cards.last().unwrap().message.id;
        let stream = rt.presented("stream").unwrap().0;
        let msg = rt
            .presented(&crate::testing::key("msg", last))
            .expect("a nova desenhada")
            .0;
        assert!(
            msg[1] + msg[3] <= stream[1] + stream[3] + 1.0 && msg[1] >= stream[1] - 1.0,
            "a nova à vista: {msg:?} {stream:?}"
        );
    }

    #[test]
    fn hash_relat_enter_creates_the_project_and_inserts_the_pill() {
        let (_db, mut rt) = with_db();
        typ(&mut rt, "#relat");
        assert_eq!(
            text_of(&rt, "popup-note"),
            "Nenhum projeto, issue ou PR com \"relat\"."
        );
        assert_eq!(text_of(&rt, "opt-0"), "Criar o projeto \"relat\"");
        hit(&mut rt, Key::Enter);
        settle(&mut rt, "o projeto criado", |rt| {
            !chat_of(rt).shell.projects.is_empty() && !pills(rt).is_empty()
        });
        assert_eq!(pills(&rt), ["#relat"]);
        assert_eq!(text(&rt), "#relat ");
        let names: Vec<_> = chat_of(&rt)
            .shell
            .projects
            .iter()
            .map(|p| p.name.clone())
            .collect();
        assert_eq!(names, ["relat"], "o projeto existe");
        assert!(stored(&rt).is_empty(), "criar não envia a nota");
    }

    #[test]
    fn a_stored_note_whose_re_read_fails_leaves_the_field_and_says_so() {
        let (files, mut rt) = with_db();
        // Outro programa estragou uma tabela que só a leitura do chat usa.
        let db = rusqlite::Connection::open(files.dir.path().join("ibid de teste.db")).unwrap();
        db.execute_batch("DROP TABLE question_followups").unwrap();
        typ(&mut rt, "migração não é só trocar");
        hit(&mut rt, Key::Enter);
        settle(&mut rt, "o aviso", |rt| {
            chat_of(rt).composer.send_error.is_some()
        });
        let n: i64 = db
            .query_row("SELECT count(*) FROM messages", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1, "guardada");
        assert_eq!(text(&rt), "", "guardada: o campo limpa");
        assert_eq!(chat_of(&rt).composer.send_error, Some(SendError::NotShown));
        assert_eq!(text_of(&rt, "send-error-tag"), "Guardada, não mostrada");
    }

    #[test]
    fn a_create_that_fails_says_why() {
        let db = db();
        block_on(ibid_core::usecases::create_project(
            &*db.store, &db.clock, "notas",
        ))
        .unwrap();
        let mut rt = on(&db);
        typ(&mut rt, "#relat");
        // A lista lida do banco (com "notas") já chegou: a criação abaixo vem depois dela.
        settle(&mut rt, "a lista lida do banco", |rt| {
            !chat_of(rt).composer.source.projects.is_empty()
        });
        assert_eq!(text_of(&rt, "opt-0"), "Criar o projeto \"relat\"");
        // Outra janela criou o mesmo nome enquanto a lista estava aberta.
        block_on(ibid_core::usecases::create_project(
            &*db.store, &db.clock, "relat",
        ))
        .unwrap();
        hit(&mut rt, Key::Enter);
        settle(&mut rt, "o aviso", |rt| {
            chat_of(rt).composer.send_error.is_some()
        });
        assert!(pills(&rt).is_empty(), "nada marcado");
        assert_eq!(text(&rt), "#relat");
        assert_eq!(
            chat_of(&rt).composer.send_error,
            Some(SendError::Project(ibid_core::usecases::NameError::Taken))
        );
        assert_eq!(text_of(&rt, "send-error-tag"), "Projeto não criado");
        assert_eq!(
            text_of(&rt, "send-error-why"),
            "Já existe um projeto com esse nome."
        );
    }

    #[test]
    fn pasted_text_stays_plain_text() {
        let board = clipboard::memory();
        let mut rt = offline();
        rt.use_clipboard(&board);
        board.set_content(ClipboardContent::new("reunião #notas com @João"));
        let ctrl = Mods {
            ctrl: true,
            ..Mods::NONE
        };
        press(&mut rt, Key::Command('v'), ctrl);
        assert_eq!(text(&rt), "reunião #notas com @João");
        assert!(pills(&rt).is_empty(), "colar não vira marcação");
    }

    #[test]
    fn a_400_line_paste_keeps_the_field_at_eight_lines() {
        let board = clipboard::memory();
        let mut rt = offline();
        rt.use_clipboard(&board);
        let pasted: Vec<String> = (0..400).map(|i| format!("linha {i}: migração")).collect();
        board.set_content(ClipboardContent::new(pasted.join("\n")));
        press(
            &mut rt,
            Key::Command('v'),
            Mods {
                ctrl: true,
                ..Mods::NONE
            },
        );
        for _ in 0..30 {
            rt.frame(0.05);
        }
        assert_eq!(text(&rt).lines().count(), 400);
        let field = rt.presented("field-box").unwrap().0;
        assert!(
            field[3] <= 8.0 * 24.0 + 20.0 + 0.5,
            "8 linhas e o espaço do campo: {field:?}"
        );
        assert!(
            rt.presented("composer").unwrap().0[1] > 400.0,
            "o campo não cobre o fluxo"
        );
    }

    #[test]
    fn a_tagged_project_narrows_issues_and_pulls_to_its_repositories() {
        use ibid_core::host::HostItemKind::{Issue, PullRequest};
        use ibid_core::ports::Repos;
        use ibid_core::usecases::{create_project, link_repo};
        use pollster::block_on;

        let db = db();
        {
            let (store, clock) = (&*db.store, &db.clock);
            for (project, repo) in [("notas", "acme/notas"), (SITE, "acme/site")] {
                let id = block_on(create_project(store, clock, project)).unwrap();
                block_on(link_repo(store, clock, id, &repo.parse().unwrap())).unwrap();
            }
            block_on(store.put_host_items(&[
                crate::sample::host_item("acme/notas#14", Issue, "Busca não acha acento"),
                crate::sample::host_item("acme/site#22", Issue, "Formulário de adesão"),
                crate::sample::host_item("acme/site#19", PullRequest, "Troca a migração"),
            ]))
            .unwrap();
        }
        let mut rt = on(&db);
        typ(&mut rt, "#");
        settle(&mut rt, "sem marca: todos", |rt| {
            rt.find("popup-pulls").is_some()
        });
        typ(&mut rt, "nota");
        hit(&mut rt, Key::Enter);
        assert_eq!(pills(&rt), ["#notas"]);
        typ(&mut rt, "#");
        settle(&mut rt, "só os do projeto marcado", |rt| {
            rt.find("popup-pulls").is_none()
        });
        assert_eq!(text_of(&rt, "popup-issues-place"), "notas");
        assert!(
            rt.find("popup-pulls").is_none(),
            "o PR é de outro repositório"
        );
        let issues: Vec<String> = chat_of(&rt)
            .composer
            .popup
            .as_ref()
            .unwrap()
            .offers
            .issues
            .iter()
            .map(|o| match o {
                ibid_core::mentions::Offer::Item(i) => i.at.to_string(),
                _ => String::new(),
            })
            .collect();
        assert_eq!(issues, ["acme/notas#14"]);
    }
}
