//! O campo de escrever (boards 01 e 07): o texto com as marcações, a dica de teclas, enviar e a
//! lista de `#` e `@` acima do cursor.

use std::ops::Range;

use ibid_core::mentions::Offer;
use ibid_core::tags::{TagKind, tag_name, tag_spans};
use ibid_core::usecases::{capture, create_person, create_project, valid_name};
use pollster::block_on;
use rune::{Cx, El, TextEdit, Tx, auto_grow, col, el, row, text, text_input};

use super::parts::{Tag, chip, kbd, strong, tag};
use super::popup;
use crate::compose_text::{note_text, offerable, trigger};
use crate::i18n::T;
use crate::load::{load_source, reload};
use crate::state::{Chat, PopupState, Screen, SendError, State};
use crate::theme::{Theme, radius, size, space, type_};

/// Muda o chat pelo campo, sem montar o fluxo de novo (ao contrário de `with_chat`).
pub(crate) fn with_field<R>(s: &mut State, f: impl FnOnce(&mut Chat) -> R) -> Option<R> {
    match &mut s.screen {
        Screen::Chat(c) => Some(f(c)),
        Screen::Fatal(_) => None,
    }
}

/// As marcações escolhidas no campo: onde ficam e o nome com o sinal (`#água viva`).
pub(crate) fn pills(field: &TextEdit) -> Vec<(Range<usize>, String)> {
    field.pills().map(|(r, id)| (r, id.to_owned())).collect()
}

/// O texto que vai para o `capture`.
pub(crate) fn note_of(chat: &Chat) -> String {
    note_text(&chat.field.text, &pills(&chat.field))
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
/// lê de novo o que oferecer, só dos repositórios dos projetos já marcados.
pub(crate) fn sync_popup(chat: &mut Chat) {
    let f = &chat.field;
    let ranges: Vec<Range<usize>> = f.pills().map(|(r, _)| r).collect();
    let Some(at) = (f.focused && f.anchor == f.focus)
        .then(|| trigger(&f.text, f.focus, &ranges))
        .flatten()
    else {
        chat.popup = None;
        return;
    };
    let same = chat
        .popup
        .take()
        .filter(|p| p.at.start == at.start && p.at.sigil == at.sigil);
    if same.is_none()
        && let Some(deps) = &chat.deps
    {
        // Uma leitura por `#` ou `@` escrito, não por tecla. Sem resposta, fica a lista de antes.
        let note = note_of(chat);
        if let Ok(src) = load_source(&*deps.store, &tagged_projects(&note)) {
            chat.source = src;
        }
    }
    let (selected, closed_at) = match same {
        Some(p) if p.at.query == at.query => (p.selected, p.closed_at),
        Some(p) => (0, p.closed_at),
        None => (0, None),
    };
    // Só nomes que uma marcação lê inteiros; "Criar" nunca para um nome que o core recusa.
    let mut offers = ibid_core::mentions::offers(at.sigil, &at.query, &offerable(&chat.source));
    if let Some(Offer::CreateProject(n) | Offer::CreatePerson(n)) = &offers.create
        && !valid_name(n)
    {
        offers.create = None;
    }
    chat.popup = Some(PopupState {
        offers,
        at,
        selected,
        closed_at,
    });
}

/// O que o campo grava. Roda aqui, na hora; com o trabalhador (etapa 6) passa para fora da
/// thread da janela.
pub(crate) enum Write {
    Note(String),
    Project(String),
    Person(String),
}

/// Grava e lê de novo o chat. A nota é gravada antes de qualquer outra coisa; se não deu, o
/// texto continua no campo e o erro diz o que não foi gravado.
pub(crate) fn write(chat: &mut Chat, w: Write) -> Result<(), SendError> {
    let failed = match &w {
        Write::Note(_) => SendError::Note,
        Write::Project(_) => SendError::Project,
        Write::Person(_) => SendError::Person,
    };
    let Some(deps) = &chat.deps else {
        return Err(failed);
    };
    let (store, clock) = (&*deps.store, &deps.clock);
    let done = match &w {
        Write::Note(text) => block_on(capture(store, clock, text, vec![])).is_ok(),
        Write::Project(name) => block_on(create_project(store, clock, name)).is_ok(),
        Write::Person(name) => block_on(create_person(store, clock, name)).is_ok(),
    };
    if !done {
        return Err(failed);
    }
    // Gravado: se a releitura falhar, a tela fica como estava até a próxima.
    let store = deps.store.clone();
    let _ = reload(&*store, chat);
    if let Ok(src) = load_source(&*store, &[]) {
        chat.source = src;
    }
    Ok(())
}

/// Enter ou "Enviar": guarda a nota e limpa o campo. Campo vazio não faz nada.
pub(crate) fn submit(s: &mut State, tx: &mut Tx) {
    let sent = with_field(s, |c| {
        let note = note_of(c);
        if note.trim().is_empty() {
            return false;
        }
        match write(c, Write::Note(note)) {
            Ok(()) => {
                c.field.clear();
                c.popup = None;
                c.send_error = None;
                true
            }
            Err(e) => {
                c.send_error = Some(e);
                false
            }
        }
    });
    if sent == Some(true) {
        tx.scroll_to_bottom("stream");
    }
}

pub(crate) fn view(chat: &Chat, t: &Theme, tr: &T, cx: &mut Cx<State>) -> El {
    let style = chip(t);
    let field = text_input(&chat.field, type_::BODY)
        .key("field")
        .label(tr.placeholder())
        .placeholder(tr.placeholder(), t.text_placeholder)
        .color(t.text)
        .w_full()
        .pill_style(move |_| style)
        .on_edit_opt(|s: &mut State| match &mut s.screen {
            Screen::Chat(c) => Some(&mut c.field),
            Screen::Fatal(_) => None,
        })
        .on_input_change(|s: &mut State, _: &mut Tx| {
            with_field(s, |c| {
                c.send_error = None;
                sync_popup(c);
            });
        })
        .on_input_key(popup::on_key)
        .on_submit(submit);
    let input = col()
        .key("field-box")
        .px(space::S16)
        .pt(space::S16)
        .pb(space::S4)
        .min_h(size::INPUT_MIN)
        .child(auto_grow(field, 1, size::FIELD_LINES));
    let left = match chat.send_error {
        Some(e) => error(t, tr, e),
        None => hint(t, tr),
    };
    let bar = row()
        .items_center()
        .gap(space::S8)
        .padding(space::S8)
        .child(left)
        .child(el().grow(1.0))
        .child(send(t, tr, !note_of(chat).trim().is_empty()));
    let focused = chat.field.focused;
    let mut composer = col()
        .key("composer")
        .w_full()
        .max_w(size::CONTENT)
        .border(size::STROKE, if focused { t.focus } else { t.border })
        .radius(radius::LG)
        .fill(t.surface)
        .child(input)
        .child(bar);
    if !focused {
        composer = composer.hover_border(t.border_hover);
    }
    if let (Some(p), Some(caret)) = (popup::shown(chat), cx.caret("field")) {
        composer = composer.child(popup::view(chat, p, t, tr, caret));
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

/// No lugar da dica, o que não foi gravado e por quê (como "Não anexado" do board 07).
fn error(t: &Theme, tr: &T, e: SendError) -> El {
    let what = match e {
        SendError::Note => tr.not_saved(),
        SendError::Project => tr.project_not_created(),
        SendError::Person => tr.person_not_created(),
    };
    row()
        .key("send-error")
        .shrink()
        .min_w(0.0)
        .clip_x()
        .items_center()
        .gap(space::S8)
        .child(tag(t, Tag::Danger, "send-error-tag", what.into()))
        .child(
            text(tr.store_no_answer())
                .key("send-error-why")
                .font(type_::HINT)
                .color(t.text_muted),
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

    use crate::compose::open;
    use crate::sample::{MARIA, SITE, mentions};
    use crate::state::{Chat, SendError, State};
    use crate::testing::{chat_mut, chat_of, chat_rt, el, text_of};

    /// O chat com o campo em foco: o clique foca, como a pessoa faz.
    fn focused(chat: Chat) -> Runtime<State> {
        let mut rt = chat_rt(chat);
        let (x, y) = rt.find("field").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        assert!(chat_of(&rt).field.focused, "o clique foca o campo");
        rt
    }

    /// Sem banco, com a lista de exemplo.
    fn offline() -> Runtime<State> {
        focused(Chat {
            source: mentions(),
            ..Chat::default()
        })
    }

    /// Com um banco numa pasta temporária, que vive enquanto a pasta viver.
    fn with_db() -> (tempfile::TempDir, Runtime<State>) {
        let dir = tempfile::tempdir().unwrap();
        let deps = open(&dir.path().join("ibid de teste.db")).unwrap();
        let rt = focused(Chat {
            deps: Some(deps),
            ..Chat::default()
        });
        (dir, rt)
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
        chat_of(rt).field.text.clone()
    }

    fn pills(rt: &Runtime<State>) -> Vec<String> {
        chat_of(rt)
            .field
            .pills()
            .map(|(r, _)| chat_of(rt).field.text[r].to_owned())
            .collect()
    }

    fn stored(rt: &Runtime<State>) -> Vec<String> {
        chat_of(rt)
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
        assert_eq!(stored(&rt), ["migração do banco\nnão é só trocar"]);
        assert_eq!(text(&rt), "", "o campo limpa");
        assert!(chat_of(&rt).field.focused, "e fica em foco");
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
        assert!(chat_of(&rt).send_error.is_none());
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
        assert_eq!(stored(&rt), ["água viva"]);
        assert_eq!(text(&rt), "");
    }

    #[test]
    fn a_note_that_could_not_be_stored_stays_in_the_field() {
        let mut rt = offline();
        typ(&mut rt, "ação importante");
        hit(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "ação importante", "o texto não se perde");
        assert_eq!(chat_of(&rt).send_error, Some(SendError::Note));
        assert_eq!(text_of(&rt, "send-error-tag"), "Não guardada");
        assert_eq!(
            text_of(&rt, "send-error-why"),
            "o arquivo de notas não respondeu"
        );
        assert!(
            rt.find("composer-hint").is_none(),
            "o erro fica no lugar da dica"
        );
        typ(&mut rt, "!");
        assert!(chat_of(&rt).send_error.is_none(), "escrever tira o aviso");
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
            "acme/site",
            "o nome como está"
        );
        assert_eq!(text_of(&rt, "popup-pulls"), "PRs em");
        assert_eq!(text_of(&rt, "popup-pulls-place"), "acme/site");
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
        assert_eq!(chat_of(&rt).popup.as_ref().unwrap().selected, 1);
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
        let (_dir, mut rt) = with_db();
        typ(&mut rt, "reunião com a ");
        // Com banco, a lista vem do banco: a pessoa precisa existir.
        super::write(chat_mut(&mut rt), super::Write::Person(MARIA.into())).unwrap();
        typ(&mut rt, "@mari");
        hit(&mut rt, Key::Tab);
        assert_eq!(pills(&rt), [format!("@{MARIA}")]);
        typ(&mut rt, "sobre a ação");
        hit(&mut rt, Key::Enter);
        assert_eq!(
            stored(&rt),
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
        assert!(chat_of(&rt).field.focused, "o campo continua em foco");
        assert!(rt.find("popup").is_none());
        typ(&mut rt, "ação");
        assert_eq!(text(&rt), "ver #notas-fiscais-importador-legado ação");
    }

    #[test]
    fn a_locked_database_keeps_the_note_and_its_pills_in_the_field() {
        let (dir, mut rt) = with_db();
        let db = dir.path().join("ibid de teste.db");
        super::write(chat_mut(&mut rt), super::Write::Project("notas".into())).unwrap();
        chat_of(&rt)
            .deps
            .as_ref()
            .unwrap()
            .store
            .set_busy_timeout(std::time::Duration::from_millis(50))
            .unwrap();
        typ(&mut rt, "migração #nota");
        hit(&mut rt, Key::Enter);
        typ(&mut rt, "não é só trocar");
        let before = text(&rt);
        assert_eq!(pills(&rt), ["#notas"]);

        let lock = rusqlite::Connection::open(&db).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        hit(&mut rt, Key::Enter);
        assert_eq!(text(&rt), before, "o texto fica");
        assert_eq!(pills(&rt), ["#notas"], "as marcações ficam");
        assert_eq!(chat_of(&rt).send_error, Some(SendError::Note));
        assert_eq!(text_of(&rt, "send-error-tag"), "Não guardada");
        assert!(stored(&rt).is_empty());

        lock.execute_batch("ROLLBACK").unwrap();
        hit(&mut rt, Key::Enter);
        assert_eq!(stored(&rt), ["migração #notas não é só trocar"]);
        assert_eq!(text(&rt), "");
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
        let create = chat_of(&rt).popup.as_ref().unwrap().offers.create.clone();
        assert_eq!(
            create,
            Some(ibid_core::mentions::Offer::CreateProject(
                "nova frente".into()
            ))
        );
        hit(&mut rt, Key::Escape);
        let mut rt = offline();
        typ(&mut rt, "#ab\"c");
        let p = chat_of(&rt).popup.as_ref().unwrap();
        assert_eq!(p.offers.create, None, "aspas no nome: sem Criar");
    }

    #[test]
    fn escape_closes_the_list_until_the_query_changes() {
        let mut rt = offline();
        typ(&mut rt, "#no");
        assert!(rt.find("popup").is_some());
        hit(&mut rt, Key::Escape);
        assert!(rt.find("popup").is_none(), "Escape fecha");
        assert_eq!(text(&rt), "#no", "e não mexe no texto");
        typ(&mut rt, "t");
        assert!(rt.find("popup").is_some(), "outra consulta abre de novo");
    }

    #[test]
    fn hash_relat_enter_creates_the_project_and_inserts_the_pill() {
        let (_dir, mut rt) = with_db();
        typ(&mut rt, "#relat");
        assert_eq!(
            text_of(&rt, "popup-note"),
            "Nenhum projeto, issue ou PR com \"relat\"."
        );
        assert_eq!(text_of(&rt, "opt-0"), "Criar o projeto \"relat\"");
        hit(&mut rt, Key::Enter);
        assert_eq!(pills(&rt), ["#relat"]);
        assert_eq!(text(&rt), "#relat ");
        let names: Vec<_> = chat_of(&rt)
            .projects
            .iter()
            .map(|p| p.name.clone())
            .collect();
        assert_eq!(names, ["relat"], "o projeto existe");
        assert!(stored(&rt).is_empty(), "criar não envia a nota");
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

        let (_dir, mut rt) = with_db();
        {
            let deps = chat_of(&rt).deps.as_ref().unwrap();
            let (store, clock) = (&*deps.store, &deps.clock);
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
        typ(&mut rt, "#");
        assert!(rt.find("popup-pulls").is_some(), "sem marca: todos");
        typ(&mut rt, "nota");
        hit(&mut rt, Key::Enter);
        assert_eq!(pills(&rt), ["#notas"]);
        typ(&mut rt, "#");
        assert_eq!(text_of(&rt, "popup-issues-place"), "notas");
        assert!(
            rt.find("popup-pulls").is_none(),
            "o PR é de outro repositório"
        );
        let issues: Vec<String> = chat_of(&rt)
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
