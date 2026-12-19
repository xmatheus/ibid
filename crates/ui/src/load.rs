//! O que o chat lê do banco. Roda fora da thread da janela (no trabalhador, etapa 6): cada
//! função bloqueia até a `Store` responder.

use chrono::Local;
use ibid_core::card::Card;
use ibid_core::ids::MessageId;
use ibid_core::mentions::MentionSource;
use ibid_core::ports::{Clock, Repos, Store, StoreError};
use ibid_core::usecases::{mention_source, sidebar, timeline};
use pollster::block_on;

use crate::state::Chat;

/// Quantas mensagens o chat lê de cada vez.
pub const PAGE: usize = 50;

/// As `limit` mensagens mais novas, se há mais antigas, e a barra lateral; `clock` diz que dia é
/// hoje ("Hoje", "Ontem").
pub fn load_chat<S: Store + Repos>(
    store: &S,
    clock: &impl Clock,
    limit: usize,
) -> Result<Chat, StoreError> {
    block_on(async {
        let cards = timeline(store, None, limit).await?;
        let more_above = match cards.first() {
            Some(first) => !store
                .messages_before(Some(first.message.id), 1)
                .await?
                .is_empty(),
            None => false,
        };
        let (inbox_open, projects) = sidebar(store).await?;
        let now = clock.now();
        Ok(Chat {
            cards,
            more_above,
            inbox_open,
            projects,
            now,
            tz: *now.with_timezone(&Local).offset(),
            ..Chat::default()
        })
    })
}

/// Lê de novo o fluxo e a barra lateral, com ao menos as mensagens que já estavam carregadas;
/// o que a pessoa abriu e o campo de escrever ficam como estavam.
pub fn reload<S: Store + Repos>(
    store: &S,
    clock: &impl Clock,
    chat: &mut Chat,
) -> Result<(), StoreError> {
    let fresh = load_chat(store, clock, chat.cards.len().max(PAGE))?;
    chat.cards = fresh.cards;
    chat.more_above = fresh.more_above;
    chat.inbox_open = fresh.inbox_open;
    chat.projects = fresh.projects;
    chat.now = fresh.now;
    chat.tz = fresh.tz;
    chat.stream_rev = chat.stream_rev.wrapping_add(1);
    Ok(())
}

/// O que a lista de `#` e `@` oferece; `tagged` são os projetos já marcados no campo.
pub fn load_source<S: Store + Repos>(
    store: &S,
    tagged: &[String],
) -> Result<MentionSource, StoreError> {
    block_on(mention_source(store, tagged))
}

/// As `limit` mensagens anteriores a `before`, da mais antiga para a mais nova.
pub fn load_older<S: Store>(
    store: &S,
    before: MessageId,
    limit: usize,
) -> Result<Vec<Card>, StoreError> {
    block_on(timeline(store, Some(before), limit))
}

/// Põe as mensagens anteriores no topo do fluxo. Menos que `limit` quer dizer que acabaram.
pub fn add_older(chat: &mut Chat, older: Vec<Card>, limit: usize) {
    chat.stream_rev = chat.stream_rev.wrapping_add(1);
    chat.more_above = older.len() == limit && limit > 0;
    chat.loading_older = false;
    chat.cards.splice(0..0, older);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::Notes;

    #[test]
    fn load_chat_over_2000_messages_returns_the_newest_50_and_says_there_are_more() {
        let notes = Notes::new();
        let ids: Vec<_> = (0..2000)
            .map(|i| notes.note(&format!("nota {i}: migração não é só ação"), None))
            .collect();
        let chat = load_chat(notes.store(), notes.clock(), PAGE).unwrap();
        assert_eq!(chat.cards.len(), 50);
        assert!(chat.more_above);
        assert_eq!(chat.cards[0].message.id, ids[1950]);
        assert_eq!(chat.cards[49].message.id, ids[1999]);

        let mut chat = chat;
        let older = load_older(notes.store(), chat.cards[0].message.id, PAGE).unwrap();
        add_older(&mut chat, older, PAGE);
        assert_eq!(chat.cards.len(), 100);
        assert_eq!(chat.cards[0].message.id, ids[1900]);
        assert!(chat.more_above);
    }

    #[test]
    fn the_last_page_says_there_is_nothing_above() {
        let notes = Notes::new();
        let ids: Vec<_> = (0..60)
            .map(|i| notes.note(&format!("água viva {i}"), None))
            .collect();
        let mut chat = load_chat(notes.store(), notes.clock(), PAGE).unwrap();
        assert!(chat.more_above);
        let older = load_older(notes.store(), chat.cards[0].message.id, PAGE).unwrap();
        add_older(&mut chat, older, PAGE);
        assert_eq!(chat.cards.len(), 60);
        assert_eq!(chat.cards[0].message.id, ids[0]);
        assert!(!chat.more_above);

        let few = Notes::new();
        few.note("só uma", None);
        assert!(
            !load_chat(few.store(), few.clock(), PAGE)
                .unwrap()
                .more_above
        );
    }
}
