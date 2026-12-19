//! O painel do item (board `item/01`, opção A): o item, a nota de onde veio, o histórico e as
//! ações que o core diz que cabem nele. Abre de uma linha da página de projeto, do texto de uma
//! linha de um cartão aberto e da busca; `Esc` fecha e devolve o foco a quem o abriu.

use ibid_core::ids::{ClaimId, MessageId};
use ibid_core::item_page::{ItemAction, ItemPage, moved_from};
use ibid_core::ports::StoreError;
use ibid_core::usecases::ItemError;
use rune::{Key, KeyEvent, LiveRegion, Tx};

use crate::i18n::T;
use crate::screens::picker::{Moved, Took, UNDO_FOR};
use crate::screens::project::{self, RowKey};
use crate::state::{Screen, State};
use crate::worker::{Job, JobError, Seq};

/// A chave do painel: recebe o foco ao abrir.
pub const KEY: &str = "item-panel";

/// A chave do botão de uma ação no pé do painel.
pub fn action_key(a: ItemAction) -> String {
    let name = match a {
        ItemAction::Complete => "complete",
        ItemAction::Move => "move",
        ItemAction::Undo => "undo",
        ItemAction::Unreplace => "unreplace",
        ItemAction::Reopen => "reopen",
        ItemAction::Redo => "redo",
    };
    format!("item-act-{name}")
}

pub struct ItemPanel {
    pub id: ClaimId,
    /// O que o trabalhador leu; `None` antes de chegar.
    pub page: Option<ItemPage>,
    /// O pedido do painel ainda sem resposta.
    pub asked: Option<Seq>,
    /// A ação pedida e ainda sem resposta: as outras ficam desligadas.
    pub acting: Option<(Seq, ItemAction)>,
    /// A última ação que não deu, e por quê; o item continua como estava.
    pub error: Option<(ItemAction, JobError)>,
    /// A nota de onde veio mostrada inteira («Mostrar tudo»).
    pub origin_full: bool,
    /// A chave que recebe o foco ao fechar (a linha, o link ou o controle que abriu).
    pub back_to: String,
    /// A linha vizinha de `back_to` quando uma ação foi pedida: recebe o foco se a linha saiu
    /// da lista (concluída, desfeita, movida).
    pub after: Option<String>,
}

/// Abre o painel no item `id` sobre a tela atual, com o foco nele; ao fechar, o foco volta a
/// `back_to`. Da tela de erro do banco, nada.
pub fn open(s: &mut State, tx: &mut Tx, id: ClaimId, back_to: &str) {
    if !s.screen.live() {
        return;
    }
    s.picker = None;
    // Aberto de dentro do painel (um link, a busca): ao fechar, o foco volta a quem abriu o
    // primeiro.
    let back_to = match &s.panel {
        Some(p) if back_to.starts_with("item-") => p.back_to.clone(),
        _ => back_to.to_owned(),
    };
    s.panel = Some(ItemPanel {
        id,
        page: None,
        asked: None,
        acting: None,
        error: None,
        origin_full: false,
        back_to,
        after: None,
    });
    ask(s);
    tx.focus_when_shown(KEY, false);
}

/// Troca o item do painel aberto (as setas na página, um link do painel), sem mexer no foco.
pub fn follow(s: &mut State, id: ClaimId, back_to: Option<String>) {
    let Some(p) = &mut s.panel else {
        return;
    };
    if p.id != id {
        p.id = id;
        p.page = None;
        p.acting = None;
        p.error = None;
        p.origin_full = false;
    }
    if let Some(k) = back_to {
        p.back_to = k;
    }
    ask(s);
}

/// Fecha o painel; o foco volta a quem o abriu. Se foi uma linha da página que saiu da lista,
/// vai para a vizinha (ou a escolhida, ou a primeira); nunca para o campo de baixo.
pub fn close(s: &mut State, tx: &mut Tx) {
    let Some(p) = s.panel.take() else {
        return;
    };
    let to = match &s.screen {
        Screen::Project(pg) if p.back_to.starts_with("row-") => {
            let rows: Vec<String> = project::rows(pg).iter().map(RowKey::key).collect();
            let listed = |k: &String| rows.contains(k);
            Some(p.back_to)
                .filter(listed)
                .or(p.after.filter(listed))
                .or(pg.selected.as_ref().map(RowKey::key).filter(listed))
                .or(rows.first().cloned())
        }
        _ => Some(p.back_to),
    };
    if let Some(k) = to {
        tx.focus(k, true);
    }
}

/// A linha depois (ou, na última, antes) de `key` na página aberta.
fn neighbour(s: &State, key: &str) -> Option<String> {
    let Screen::Project(pg) = &s.screen else {
        return None;
    };
    let rows: Vec<String> = project::rows(pg).iter().map(RowKey::key).collect();
    let at = rows.iter().position(|k| k == key)?;
    rows.get(at + 1)
        .or_else(|| at.checked_sub(1).and_then(|i| rows.get(i)))
        .cloned()
}

/// Pede o painel de novo ao trabalhador (ao abrir, depois de cada ação, quando a barra lateral
/// muda); sem trabalhador (cenas), nada.
pub fn ask(s: &mut State) {
    let State {
        panel,
        worker,
        page_asks,
        ..
    } = s;
    let (Some(p), Some(w)) = (panel.as_mut(), worker.as_ref()) else {
        return;
    };
    if let Ok(seq) = w.send(Job::Item(p.id)) {
        p.asked = Some(seq);
        page_asks.insert(seq);
    }
}

/// A resposta do pedido `seq`: só entra se é o último pedido do painel. Sem item (a nota foi
/// apagada para sempre), o painel fecha.
pub fn landed(s: &mut State, tx: &mut Tx, seq: Seq, page: Option<ItemPage>) {
    let Some(p) = s.panel.as_mut().filter(|p| p.asked == Some(seq)) else {
        return;
    };
    p.asked = None;
    match page {
        Some(page) => p.page = Some(page),
        None => close(s, tx),
    }
}

/// O pedido de ler o painel não deu: ele fica com o que já mostrava.
pub fn not_read(s: &mut State, seq: Seq) {
    if let Some(p) = s.panel.as_mut().filter(|p| p.asked == Some(seq)) {
        p.asked = None;
    }
}

/// A ação `a` do pé: uma por vez, só as que o core ofereceu na última leitura. «Mover» abre a
/// lista de projetos sob o botão.
pub fn act(s: &mut State, tx: &mut Tx, a: ItemAction) {
    let completing = completion_window(s);
    let Some(p) = &mut s.panel else {
        return;
    };
    let Some(page) = &p.page else {
        return;
    };
    let offered = page.actions.contains(&a) || (a == ItemAction::Reopen && completing);
    if p.acting.is_some() || !offered || page.line.claim.id != p.id {
        return;
    }
    let back_to = p.back_to.clone();
    let after = neighbour(s, &back_to);
    let Some(p) = &mut s.panel else {
        return;
    };
    p.after = after;
    let Some(page) = &p.page else {
        return;
    };
    if a == ItemAction::Move {
        p.error = None;
        let line = page.line.clone();
        crate::screens::picker::open(s, tx, &line, &action_key(a));
        return;
    }
    let Some(w) = &s.worker else {
        return;
    };
    if let Ok(seq) = w.send(Job::ItemAct(p.id, a)) {
        p.acting = Some((seq, a));
        p.error = None;
    }
}

/// Os 8 s de «Desfazer» depois de concluir o item do painel.
pub fn completion_window(s: &State) -> bool {
    match (&s.moved, &s.panel) {
        (Some(m), Some(p)) => m.what == Took::Completion && m.now == p.id,
        _ => false,
    }
}

/// O pedido de ação `seq` terminou bem; diz se era do painel. Concluir abre os 8 s de
/// «Desfazer»; o painel lê o item de novo, e o leitor de tela ouve o resultado.
pub fn done(s: &mut State, tx: &mut Tx, seq: Seq) -> bool {
    let tr = T(s.lang);
    let clock = s.chat.shell.clock;
    let Some(p) = s
        .panel
        .as_mut()
        .filter(|p| p.acting.is_some_and(|(q, _)| q == seq))
    else {
        return false;
    };
    let (_, a) = p.acting.take().expect("a ação do pedido");
    let kind = p.page.as_ref().map(|pg| pg.line.claim.kind);
    let id = p.id;
    // «Desfazer» numa cópia movida desfez o movimento: o painel volta ao item, que vale de novo
    // onde estava.
    let back = p
        .page
        .as_ref()
        .filter(|_| a == ItemAction::Undo)
        .and_then(|pg| moved_from(&pg.line))
        .map(|c| c.id);
    if let Some(original) = back {
        s.moved.take_if(|m| m.what == Took::Move && m.now == id);
        s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
        tx.announce(tr.move_undone(), LiveRegion::Polite);
        follow(s, original, None);
        return true;
    }
    match a {
        // Os 8 s de um movimento ainda de pé ficam: concluir não os apaga.
        ItemAction::Complete if !s.moved.as_ref().is_some_and(|m| m.what == Took::Move) => {
            s.moved = Some(Moved {
                was: id,
                now: id,
                until: clock + UNDO_FOR,
                what: Took::Completion,
            });
            s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
            tx.focus_when_shown(action_key(ItemAction::Reopen), true);
        }
        ItemAction::Reopen => {
            s.moved
                .take_if(|m| m.what == Took::Completion && m.now == id);
        }
        _ => {}
    }
    if let Some(k) = kind {
        tx.announce(crate::view::item::said_done(&tr, a, k), LiveRegion::Polite);
    }
    ask(s);
    true
}

/// O pedido de ação `seq` não deu; diz se era do painel. O item fica como estava: o painel diz
/// por quê e lê o item de novo (ele pode ter mudado por outra nota).
pub fn failed(s: &mut State, tx: &mut Tx, seq: Seq, e: &JobError) -> bool {
    let Some(p) = s
        .panel
        .as_mut()
        .filter(|p| p.acting.is_some_and(|(q, _)| q == seq))
    else {
        return false;
    };
    let (_, a) = p.acting.take().expect("a ação do pedido");
    // Gravou, e só a leitura depois falhou: nada a dizer como falha; o painel lê de novo. O item
    // não existe mais (a nota foi apagada para sempre): a leitura de novo fecha o painel.
    let quiet = matches!(
        e,
        JobError::Store(_) | JobError::Item(ItemError::Store(StoreError::NotFound))
    );
    if !quiet {
        p.error = Some((a, e.clone()));
        tx.announce(
            crate::view::item::said_failed(s, a, e),
            LiveRegion::Assertive,
        );
    }
    ask(s);
    true
}

/// O pedido de mover do item do painel (pela lista de projetos) não deu: o painel diz.
pub fn move_failed(s: &mut State, tx: &mut Tx, claim: ClaimId, e: &JobError) {
    if let Some(p) = s.panel.as_mut().filter(|p| p.id == claim) {
        p.error = Some((ItemAction::Move, e.clone()));
        tx.announce(
            crate::view::item::said_failed(s, ItemAction::Move, e),
            LiveRegion::Assertive,
        );
    }
}

/// O item do painel foi movido: o painel segue a cópia no projeto novo, com o foco em «Mover».
pub fn moved(s: &mut State, tx: &mut Tx, was: ClaimId, now: ClaimId) {
    if s.panel.as_ref().is_some_and(|p| p.id == was) {
        follow(s, now, None);
        tx.focus_when_shown(action_key(ItemAction::Move), true);
    }
}

/// A mensagem `id` foi apagada para sempre: o painel de um item dela fecha.
pub fn removed(s: &mut State, tx: &mut Tx, id: MessageId) {
    let of_it = s.panel.as_ref().is_some_and(|p| {
        p.page
            .as_ref()
            .is_some_and(|pg| pg.origin.id == id || pg.line.claim.message == id)
    });
    if of_it {
        s.moved.take_if(|m| m.what == Took::Completion);
        close(s, tx);
    }
}

/// O foco está dentro do painel.
pub fn has_focus(s: &State, tx: &Tx) -> bool {
    s.panel.is_some() && tx.focused().is_some_and(|k| k.starts_with("item-"))
}

/// As teclas com o painel aberto (`nav::keys`, antes das da página): numa página de projeto,
/// ↑ ↓ andam pelos itens da lista e o painel acompanha; com o foco no painel, nenhuma tecla da
/// página age nela.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // `Ctrl Z` nos 8 s depois de concluir desfaz a conclusão.
    if ev.is_command('z') && !ev.mods.shift && !ev.mods.alt && completion_window(s) {
        if tx.text_focused() {
            return false;
        }
        act(s, tx, ItemAction::Reopen);
        return true;
    }
    if s.panel.is_none() || !ev.mods.is_empty() || tx.text_focused() {
        return false;
    }
    if !matches!(ev.key, Key::Up | Key::Down) {
        return false;
    }
    let id = s.panel.as_ref().map(|p| p.id);
    let Screen::Project(p) = &mut s.screen else {
        return false;
    };
    let items: Vec<RowKey> = project::rows(p)
        .into_iter()
        .filter(|r| matches!(r, RowKey::Item(_)))
        .collect();
    let from = id.map(RowKey::Item).filter(|r| items.contains(r));
    let Some(next) = project::step(
        &items,
        from.as_ref().or(p.selected.as_ref()),
        ev.key == Key::Down,
    ) else {
        return false;
    };
    let RowKey::Item(next_id) = next else {
        return false;
    };
    let key = next.key();
    let on_row = tx.focused().is_some_and(|k| k.starts_with("row-"));
    if on_row {
        project::choose(p, tx, next);
    } else {
        p.selected = Some(next);
        tx.scroll_into_view(key.clone());
    }
    follow(s, next_id, Some(key));
    true
}
