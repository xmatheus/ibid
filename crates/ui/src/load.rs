//! What the chat reads from the database. Runs on the worker, off the window thread: each function
//! blocks until the `Store` answers.

use chrono::{DateTime, FixedOffset, Local, Utc};
use ibid_core::card::Card;
use ibid_core::history::{self, DayCount};
use ibid_core::ids::MessageId;
use ibid_core::ports::{Clock, Repos, Since, Store, StoreError};
use ibid_core::project_view::stale_notes;
use ibid_core::usecases::{collapsed_groups, sidebar, sidebar_hidden, timeline, timeline_from};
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
        let now = clock.now();
        let tz = *now.with_timezone(&Local).offset();
        let page = jump_page(store, None, tz, limit).await?;
        let (inbox_open, projects) = sidebar(store).await?;
        let questions = store.open_questions().await?;
        let stale = stale_notes(store).await?;
        let item_opening = ibid_core::usecases::item_opening(store).await?;
        let collapsed = collapsed_groups(store).await?.into_iter().collect();
        let sidebar_hidden = sidebar_hidden(store).await?;
        let page_order = ibid_core::usecases::page_order(store).await?;
        let theme = ibid_core::usecases::theme_choice(store).await?;
        let last_custom = ibid_core::usecases::last_custom_color(store).await?;
        let content_width = ibid_core::usecases::content_width(store)
            .await?
            .map(|w| w as f32);
        Ok(Chat {
            shell: Shell {
                questions,
                stale,
                item_opening,
                inbox_open,
                projects,
                now,
                tz,
                loaded: true,
                collapsed,
                sidebar_hidden,
                page_order,
                theme,
                last_custom,
                content_width,
                ..Default::default()
            },
            stream: Stream {
                cards: page.cards,
                more_above: page.more_above,
                older: page.older,
                days: page.days,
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
        shell.theme = ibid_core::usecases::theme_choice(store)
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

/// A page of the chat away from where it was: the newest one, or the one from an instant on.
#[derive(Debug, Default)]
pub struct Page {
    /// From oldest to newest.
    pub cards: Vec<Card>,
    pub more_above: bool,
    pub more_below: bool,
    /// How many messages are older than the first card.
    pub older: usize,
    /// Notes per day over the whole history (the scroll bar), read with the page.
    pub days: Vec<DayCount>,
    /// The instant asked for; `None` for the newest page.
    pub at: Option<DateTime<Utc>>,
}

/// The page from `at` on (the scroll bar was let go there), or the newest one (`None`, or an
/// instant past the newest message), with notes per day in the time zone `tz`.
pub fn jump<S: Store>(
    store: &S,
    at: Option<DateTime<Utc>>,
    tz: FixedOffset,
    limit: usize,
) -> Result<Page, StoreError> {
    block_on(jump_page(store, at, tz, limit))
}

async fn jump_page<S: Store>(
    store: &S,
    at: Option<DateTime<Utc>>,
    tz: FixedOffset,
    limit: usize,
) -> Result<Page, StoreError> {
    let days = store.notes_per_day(tz).await?;
    let from = match at {
        Some(at) => timeline_from(store, Since::At(at), limit).await?,
        None => vec![],
    };
    let landed = at.filter(|_| !from.is_empty());
    let (cards, more_below) = match from.last() {
        Some(last) => {
            let below = !store
                .messages_from(Since::After(last.message.id), 1)
                .await?
                .is_empty();
            (from, below)
        }
        None => (timeline(store, None, limit).await?, false),
    };
    let more_above = match cards.first() {
        Some(first) => !store
            .messages_before(Some(first.message.id), 1)
            .await?
            .is_empty(),
        None => false,
    };
    // The newest page ends the history; a page from an instant starts at a day's first note.
    let older = match (more_below, cards.first()) {
        (false, _) => history::total(&days).saturating_sub(cards.len()),
        (true, Some(first)) => {
            history::before(&days, first.message.sent_at.with_timezone(&tz).date_naive())
        }
        (true, None) => 0,
    };
    Ok(Page {
        cards,
        more_above,
        more_below,
        older,
        days,
        at: landed,
    })
}

/// The `limit` messages after `after`, from oldest to newest.
pub fn load_newer<S: Store>(
    store: &S,
    after: MessageId,
    limit: usize,
) -> Result<Vec<Card>, StoreError> {
    block_on(timeline_from(store, Since::After(after), limit))
}

/// Notes per day over the whole history, in the person's time zone now.
pub fn days<S: Store>(store: &S, clock: &impl Clock) -> Result<Vec<DayCount>, StoreError> {
    let tz = *clock.now().with_timezone(&Local).offset();
    block_on(store.notes_per_day(tz))
}

/// Puts the later messages at the end of the stream. Fewer than `limit` means they ran out.
pub fn add_newer(chat: &mut Chat, newer: Vec<Card>, limit: usize) {
    chat.stream.stream_rev = chat.stream.stream_rev.wrapping_add(1);
    chat.stream.more_below = newer.len() == limit && limit > 0;
    chat.stream.loading_newer = false;
    chat.stream.cards.extend(newer);
}

/// Puts the earlier messages at the top of the stream. Fewer than `limit` means they ran out.
pub fn add_older(chat: &mut Chat, older: Vec<Card>, limit: usize) {
    chat.stream.stream_rev = chat.stream.stream_rev.wrapping_add(1);
    chat.stream.more_above = older.len() == limit && limit > 0;
    chat.stream.loading_older = false;
    chat.stream.older = chat.stream.older.saturating_sub(older.len());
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

    /// Three days of 100 notes each, at 09h local (São Paulo).
    fn three_days() -> (Notes, Vec<MessageId>) {
        let notes = Notes::new();
        let mut ids = Vec::new();
        for day in 0..3 {
            for i in 0..100 {
                ids.push(notes.note(&format!("dia {day}, nota {i}: migração"), None));
            }
            notes.clock().advance(86_400);
        }
        (notes, ids)
    }

    fn brt() -> FixedOffset {
        FixedOffset::west_opt(3 * 3600).unwrap()
    }

    #[test]
    fn a_jump_loads_the_page_from_a_day_and_says_what_is_above_and_below() {
        let (notes, ids) = three_days();
        let second = notes.store().message(ids[100]);
        let second = block_on(second).unwrap().sent_at;
        let start = second
            .with_timezone(&brt())
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_local_timezone(brt())
            .unwrap()
            .to_utc();
        let page = jump(notes.store(), Some(start), brt(), PAGE).unwrap();
        assert_eq!(page.cards.len(), PAGE);
        assert_eq!(page.cards[0].message.id, ids[100]);
        assert!(page.more_above && page.more_below);
        assert_eq!(page.older, 100);
        assert_eq!(page.at, Some(start));
        assert_eq!(history::total(&page.days), 300);
        assert_eq!(page.days.len(), 3);

        // Newer pages below it, until the end.
        let mut chat = Chat::default();
        chat.stream.cards = page.cards;
        chat.stream.more_below = page.more_below;
        chat.stream.older = page.older;
        let mut asked = 0;
        while chat.stream.more_below {
            let last = chat.stream.cards.last().unwrap().message.id;
            let newer = load_newer(notes.store(), last, PAGE).unwrap();
            add_newer(&mut chat, newer, PAGE);
            asked += 1;
        }
        // A full last page cannot know it is the last: one more read finds nothing.
        assert_eq!(asked, 4);
        assert_eq!(chat.stream.cards.len(), 200);
        assert_eq!(chat.stream.cards.last().unwrap().message.id, ids[299]);
        assert!(!chat.stream.more_below);
        // And the older one above, which moves where the page starts.
        let older = load_older(notes.store(), ids[100], PAGE).unwrap();
        add_older(&mut chat, older, PAGE);
        assert_eq!(chat.stream.older, 50);
        assert_eq!(chat.stream.cards[0].message.id, ids[50]);
    }

    #[test]
    fn a_jump_past_the_end_or_to_none_is_the_newest_page() {
        let (notes, ids) = three_days();
        let late = notes.clock().now() + chrono::Duration::days(30);
        for at in [None, Some(late)] {
            let page = jump(notes.store(), at, brt(), PAGE).unwrap();
            assert_eq!(page.cards.last().unwrap().message.id, ids[299]);
            assert_eq!(page.cards.len(), PAGE);
            assert!(page.more_above && !page.more_below);
            assert_eq!(page.older, 250);
            assert_eq!(page.at, None);
        }
        let chat = load_chat(notes.store(), notes.clock(), PAGE).unwrap();
        assert_eq!(chat.stream.older, 250);
        assert_eq!(history::total(&chat.stream.days), 300);
        let empty = Notes::new();
        let page = jump(empty.store(), None, brt(), PAGE).unwrap();
        assert!(page.cards.is_empty() && page.days.is_empty() && !page.more_above);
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
