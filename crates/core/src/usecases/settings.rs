//! The person's settings: the model program, the model, the guidance and how an item opens. The only place that knows
//! the keys the `Store` keeps them under.

use crate::ports::{Clock, Store, StoreError};
use crate::prompt::DEFAULT_GUIDANCE;

const PROVIDER: &str = "provider";
const MODEL: &str = "model";
/// Empty = ibid's guidance (`DEFAULT_GUIDANCE`).
const GUIDANCE: &str = "default_prompt";
const ITEM_OPENING: &str = "item_opening";

/// Where the window opens an item: beside the screen it came from, or as a page of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ItemOpening {
    #[default]
    Beside,
    Page,
}

impl ItemOpening {
    fn stored(self) -> &'static str {
        match self {
            ItemOpening::Beside => "beside",
            ItemOpening::Page => "page",
        }
    }
}

/// How an item opens; never chosen (or a value this version does not know): beside.
pub async fn item_opening<S: Store>(store: &S) -> Result<ItemOpening, StoreError> {
    Ok(match store.setting(ITEM_OPENING).await?.as_deref() {
        Some("page") => ItemOpening::Page,
        _ => ItemOpening::Beside,
    })
}

pub async fn save_item_opening<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    how: ItemOpening,
) -> Result<(), StoreError> {
    store
        .set_setting(ITEM_OPENING, how.stored(), clock.now())
        .await
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuidanceError {
    /// Only spaces: to go back to the default, `reset_guidance`.
    Empty,
    Store(StoreError),
}

impl From<StoreError> for GuidanceError {
    fn from(e: StoreError) -> Self {
        GuidanceError::Store(e)
    }
}

pub async fn provider<S: Store>(store: &S) -> Result<Option<String>, StoreError> {
    store.setting(PROVIDER).await
}

pub async fn model<S: Store>(store: &S) -> Result<Option<String>, StoreError> {
    store.setting(MODEL).await
}

/// The stored guidance; None = ibid's (never stored, or stored empty).
pub async fn guidance<S: Store>(store: &S) -> Result<Option<String>, StoreError> {
    Ok(store
        .setting(GUIDANCE)
        .await?
        .filter(|g| !g.trim().is_empty()))
}

pub async fn save_provider<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    name: &str,
) -> Result<(), StoreError> {
    store.set_setting(PROVIDER, name, clock.now()).await
}

pub async fn save_model<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    name: &str,
) -> Result<(), StoreError> {
    store.set_setting(MODEL, name, clock.now()).await
}

/// Stores the guidance. Text equal to the default (ignoring surrounding spaces) is stored as the
/// default: if the default changes in a new version, whoever did not edit it gets the new one.
pub async fn save_guidance<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    text: &str,
) -> Result<(), GuidanceError> {
    if text.trim().is_empty() {
        return Err(GuidanceError::Empty);
    }
    if text.trim() == DEFAULT_GUIDANCE.trim() {
        return Ok(reset_guidance(store, clock).await?);
    }
    Ok(store.set_setting(GUIDANCE, text, clock.now()).await?)
}

pub async fn reset_guidance<S: Store, C: Clock>(store: &S, clock: &C) -> Result<(), StoreError> {
    store.set_setting(GUIDANCE, "", clock.now()).await
}
