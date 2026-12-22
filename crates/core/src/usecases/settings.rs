//! The person's settings: the model program, the model, the guidance, how an item opens and how
//! the window is laid out (closed page groups, hidden sidebar, the content column's width). The only place that knows the keys
//! the `Store` keeps them under.

use crate::model::{ClaimKind, Rgb};
use crate::ports::{Clock, Store, StoreError};
use crate::project_page::PageGroup;
use crate::prompt::DEFAULT_GUIDANCE;

const PROVIDER: &str = "provider";
const MODEL: &str = "model";
/// Empty = ibid's guidance (`DEFAULT_GUIDANCE`).
const GUIDANCE: &str = "default_prompt";
const ITEM_OPENING: &str = "item_opening";
/// The last colour of the person's own applied to a project's icon, `#RRGGBB`.
pub(crate) const LAST_CUSTOM_COLOR: &str = "last_custom_color";

/// The last colour of the person's own applied to any project («Outra cor…», the tenth swatch);
/// None if never, or if the stored text is not a colour.
pub async fn last_custom_color<S: Store>(store: &S) -> Result<Option<Rgb>, StoreError> {
    Ok(store
        .setting(LAST_CUSTOM_COLOR)
        .await?
        .and_then(|t| Rgb::parse(&t).ok()))
}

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

const THEME: &str = "theme";

/// The window's colours: the system's, or always light or always dark.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    /// Whether the window draws dark, given what the system says.
    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            ThemeChoice::System => system_dark,
            ThemeChoice::Light => false,
            ThemeChoice::Dark => true,
        }
    }
}

/// The chosen theme; never chosen (or a value this version does not know): the system's.
pub async fn theme_choice<S: Store>(store: &S) -> Result<ThemeChoice, StoreError> {
    Ok(match store.setting(THEME).await?.as_deref() {
        Some("light") => ThemeChoice::Light,
        Some("dark") => ThemeChoice::Dark,
        _ => ThemeChoice::System,
    })
}

pub async fn save_theme_choice<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    choice: ThemeChoice,
) -> Result<(), StoreError> {
    let stored = match choice {
        ThemeChoice::System => "system",
        ThemeChoice::Light => "light",
        ThemeChoice::Dark => "dark",
    };
    store.set_setting(THEME, stored, clock.now()).await
}

const PAGE_ORDER: &str = "page_order";

/// How a project page lists its items: in groups by kind, or newest first under day heads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PageOrder {
    #[default]
    ByKind,
    ByDate,
}

/// How project pages list items; never chosen (or a value this version does not know): by kind.
pub async fn page_order<S: Store>(store: &S) -> Result<PageOrder, StoreError> {
    Ok(match store.setting(PAGE_ORDER).await?.as_deref() {
        Some("date") => PageOrder::ByDate,
        _ => PageOrder::ByKind,
    })
}

pub async fn save_page_order<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    view: PageOrder,
) -> Result<(), StoreError> {
    let stored = match view {
        PageOrder::ByKind => "kind",
        PageOrder::ByDate => "date",
    };
    store.set_setting(PAGE_ORDER, stored, clock.now()).await
}

/// The setting that says the person hid the sidebar of the wide window.
const SIDEBAR_HIDDEN: &str = "sidebar_hidden";

/// The setting that says whether the page group `g` is closed.
fn group_key(g: PageGroup) -> &'static str {
    match g {
        PageGroup::Kind(ClaimKind::Decision) => "collapsed:decision",
        PageGroup::Kind(ClaimKind::Task) => "collapsed:task",
        PageGroup::Kind(ClaimKind::Question) => "collapsed:question",
        PageGroup::Kind(ClaimKind::Fact) => "collapsed:fact",
        PageGroup::Kind(ClaimKind::Idea) => "collapsed:idea",
        PageGroup::Host => "collapsed:host",
    }
}

/// A yes/no as stored: "1" or "0"; one never stored reads as no (open, shown).
fn flag(on: bool) -> &'static str {
    if on { "1" } else { "0" }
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

/// Stores the program and, when it is another one, its `default_model` first: a model of the
/// program before means nothing to this one.
pub async fn switch_provider<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    name: &str,
    default_model: &str,
) -> Result<(), StoreError> {
    let before = provider(store).await?;
    if before.as_deref().is_some_and(|p| p != name) {
        save_model(store, clock, default_model).await?;
    }
    save_provider(store, clock, name).await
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

/// The page groups the person closed, in `PageGroup::ALL` order: the same for every project.
pub async fn collapsed_groups<S: Store>(store: &S) -> Result<Vec<PageGroup>, StoreError> {
    let mut out = Vec::new();
    for g in PageGroup::ALL {
        if store.setting(group_key(g)).await?.as_deref() == Some("1") {
            out.push(g);
        }
    }
    Ok(out)
}

pub async fn save_collapsed<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    group: PageGroup,
    collapsed: bool,
) -> Result<(), StoreError> {
    store
        .set_setting(group_key(group), flag(collapsed), clock.now())
        .await
}

/// The person hid the sidebar of the wide window.
pub async fn sidebar_hidden<S: Store>(store: &S) -> Result<bool, StoreError> {
    Ok(store.setting(SIDEBAR_HIDDEN).await?.as_deref() == Some("1"))
}

pub async fn save_sidebar_hidden<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    hidden: bool,
) -> Result<(), StoreError> {
    store
        .set_setting(SIDEBAR_HIDDEN, flag(hidden), clock.now())
        .await
}

const CONTENT_WIDTH: &str = "content_width";

/// The content column's maximum width the person dragged, in points; never chosen, set back to
/// the default (stored empty) or unreadable: `None`, the default width.
pub async fn content_width<S: Store>(store: &S) -> Result<Option<u32>, StoreError> {
    Ok(store
        .setting(CONTENT_WIDTH)
        .await?
        .and_then(|w| w.parse().ok()))
}

pub async fn save_content_width<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    width: Option<u32>,
) -> Result<(), StoreError> {
    let stored = width.map(|w| w.to_string()).unwrap_or_default();
    store.set_setting(CONTENT_WIDTH, &stored, clock.now()).await
}
