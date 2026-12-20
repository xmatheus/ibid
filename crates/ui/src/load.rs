//! What the chat reads from the database. Runs on the worker, off the window thread: each function
//! blocks until the `Store` answers.

use chrono::Local;
use ibid_core::card::Card;
use ibid_core::ids::MessageId;
use ibid_core::ports::{Clock, Repos, Store, StoreError};
use ibid_core::project_view::stale_notes;
use ibid_core::usecases::{collapsed_groups, sidebar, sidebar_hidden, timeline};
use pollster::block_on;

use crate::state::{Chat, Shell, Stream};

/// How many messages the chat reads at a time.
pub const PAGE: usize = 50;

/// The newest `limit` messages, whether there are older ones, the sidebar and the possibly overdue
/// notes (from the GitHub cache), the window's layout; `clock` says what day it is today ("Hoje", "Ontem").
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
        let stale = stale_notes(store).await?;
        let item_opening = ibid_core::usecases::item_opening(store).await?;
        let collapsed = collapsed_groups(store).await?.into_iter().collect();
        let sidebar_hidden = sidebar_hidden(store).await?;
        let page_order = ibid_core::usecases::page_order(store).await?;
        let last_custom = ibid_core::usecases::last_custom_color(store).await?;
        let content_width = ibid_core::usecases::content_width(store)
            .await?
            .map(|w| w as f32);
        let now = clock.now();
        Ok(Chat {
            shell: Shell {
                stale,
                item_opening,
                inbox_open,
                projects,
                now,
                tz: *now.with_timezone(&Local).offset(),
                loaded: true,
                collapsed,
                sidebar_hidden,
                page_order,
                last_custom,
                content_width,
                ..Default::default()
            },
            stream: Stream {
                cards,
                more_above,
                ..Default::default()
            },
            ..Default::default()
        })
    })
}

/// The layout the person chose (the sidebar, the closed groups, where an item opens, the last colour
/// of their own), into `shell`,
/// before the first frame. A choice that cannot be read stays the default: shown, open, beside.
pub fn layout<S: Store>(shell: &mut Shell, store: &S) {
    block_on(async {
        shell.sidebar_hidden = sidebar_hidden(store).await.unwrap_or_default();
        shell.page_order = ibid_core::usecases::page_order(store)
            .await
            .unwrap_or_default();
        shell.collapsed = collapsed_groups(store)
            .await
            .unwrap_or_default()
            .into_iter()
            .collect();
        shell.item_opening = ibid_core::usecases::item_opening(store)
            .await
            .unwrap_or_default();
        shell.last_custom = ibid_core::usecases::last_custom_color(store)
            .await
            .unwrap_or_default();
    });
}

/// The `limit` messages before `before`, from oldest to newest.
pub fn load_older<S: Store>(
    store: &S,
    before: MessageId,
    limit: usize,
) -> Result<Vec<Card>, StoreError> {
    block_on(timeline(store, Some(before), limit))
}

/// Puts the earlier messages at the top of the stream. Fewer than `limit` means they ran out.
pub fn add_older(chat: &mut Chat, older: Vec<Card>, limit: usize) {
    chat.stream.stream_rev = chat.stream.stream_rev.wrapping_add(1);
    chat.stream.more_above = older.len() == limit && limit > 0;
    chat.stream.loading_older = false;
    chat.stream.cards.splice(0..0, older);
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
        assert_eq!(chat.stream.cards.len(), 50);
        assert!(chat.stream.more_above);
        assert_eq!(chat.stream.cards[0].message.id, ids[1950]);
        assert_eq!(chat.stream.cards[49].message.id, ids[1999]);

        let mut chat = chat;
        let older = load_older(notes.store(), chat.stream.cards[0].message.id, PAGE).unwrap();
        add_older(&mut chat, older, PAGE);
        assert_eq!(chat.stream.cards.len(), 100);
        assert_eq!(chat.stream.cards[0].message.id, ids[1900]);
        assert!(chat.stream.more_above);
    }

    #[test]
    fn the_last_page_says_there_is_nothing_above() {
        let notes = Notes::new();
        let ids: Vec<_> = (0..60)
            .map(|i| notes.note(&format!("água viva {i}"), None))
            .collect();
        let mut chat = load_chat(notes.store(), notes.clock(), PAGE).unwrap();
        assert!(chat.stream.more_above);
        let older = load_older(notes.store(), chat.stream.cards[0].message.id, PAGE).unwrap();
        add_older(&mut chat, older, PAGE);
        assert_eq!(chat.stream.cards.len(), 60);
        assert_eq!(chat.stream.cards[0].message.id, ids[0]);
        assert!(!chat.stream.more_above);

        let few = Notes::new();
        few.note("só uma", None);
        assert!(
            !load_chat(few.store(), few.clock(), PAGE)
                .unwrap()
                .stream
                .more_above
        );
    }
}
