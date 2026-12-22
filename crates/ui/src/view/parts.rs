//! The guide's small pieces (`components.css`) that the screens repeat.

use rune::tok::TextStyle;
use rune::{
    El, FocusGroupAxis, IntoPressHandler, LoopSpec, PillStyle, Pixels, Span, SurfaceFit,
    TextDecoration, Tx, col, el, icon, rich, row, text,
};

pub(crate) use super::button::{Button, Kind, Size};
use crate::icons;
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};
use ibid_core::model::ClaimKind;

thread_local! {
    /// Mounting a message's pieces without focus: its controls stay out of Tab.
    static TAB_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Mounts `f` with the controls out of Tab (`off`), still clickable and read by the screen reader:
/// in the flow, only those of the message with focus enter Tab.
pub(crate) fn outside_tab<R>(off: bool, f: impl FnOnce() -> R) -> R {
    // Goes back to what it was even if `f` panics.
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            TAB_OFF.set(self.0);
        }
    }
    let _restore = Restore(TAB_OFF.replace(off));
    f()
}

/// A control in Tab, unless inside `outside_tab`.
pub(crate) fn tab_stop(e: El) -> El {
    if TAB_OFF.get() { e.tab_index(-1) } else { e }
}

pub(crate) const fn strong(style: TextStyle) -> TextStyle {
    TextStyle {
        weight: type_::STRONG,
        ..style
    }
}

/// `.btn.sm.plain` with only the icon: 24×24; `name` is what the screen reader says.
pub(crate) fn icon_button(t: &Theme, key: &str, ic: &'static rune::Icon, name: &str) -> El {
    icon_button_with(t, key, icon(ic, size::ICON).color(t.text_muted), name)
}

/// `icon_button` with its own glyph: the turning ring of a search in place of the icon, say, in
/// the same 28 box.
pub(crate) fn icon_button_with(t: &Theme, key: &str, glyph: El, name: &str) -> El {
    tab_stop(row())
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .w(size::CONTROL_SM)
        .h(size::CONTROL_SM)
        .radius(radius::MD)
        .center()
        .hover_fill(t.tint_hover)
        .press_fill(t.tint_pressed)
        .child(glyph)
}

/// `.group-head .toggle`: the button that closes and opens a group: the chevron, turned to point
/// at the title when closed, then `inside` (the title and the number); `open` is its state for the
/// screen reader. It grows to fill the head: whatever comes after it stays a control of its own.
pub(crate) fn disclosure(t: &Theme, key: &str, label: String, open: bool, inside: Vec<El>) -> El {
    let chevron = icon(&crate::icons::CHEVRON_DOWN, size::ICON)
        .key(format!("{key}-chevron"))
        .color(t.text_muted);
    let chevron = if open {
        chevron
    } else {
        chevron.rotate(-std::f32::consts::FRAC_PI_2)
    };
    row()
        .key(key)
        .role("button")
        .label(label)
        .expanded(open)
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(space::S8)
        .px(space::S8)
        .py(space::S4)
        // Bleeds only to the start: at the end the group's own controls come next.
        .ml(-space::S8)
        .radius(radius::MD)
        .child(chevron)
        .children(inside)
}

/// A text that opens its own editing when pressed (or with Enter in focus): a text cursor and, on
/// hover, a field's border; the border is always there, in the surface colour, so nothing moves,
/// and the box reaches 8 past the text on each side so the text stays in its column.
pub(crate) fn editable_text(t: &Theme, key: &str, name: &str, words: El) -> El {
    tab_stop(col())
        .key(key)
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .cursor(rune::Cursor::Text)
        .mx(-space::S8)
        // A border takes no room in the layout: 8 of padding puts the text back in its column.
        .px(space::S8)
        .radius(radius::MD)
        .border(size::STROKE, t.surface)
        .hover_border(t.border_hover)
        .child(words)
}

/// `.thumb .x`: the round 20 × in a thumbnail's corner; `name` is what the screen reader says.
pub(crate) fn thumb_x(t: &Theme, key: &str, name: &str) -> El {
    tab_stop(row())
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .absolute(
            size::THUMB_W - size::THUMB_X + size::THUMB_X_OUT,
            -size::THUMB_X_OUT,
        )
        .w(size::THUMB_X)
        .h(size::THUMB_X)
        .radius(radius::FULL)
        .fill(t.surface)
        .border(size::STROKE, t.border)
        .hover_border(t.border_hover)
        .center()
        .child(icon(&icons::CLOSE, size::THUMB_X_ICON).color(t.text))
}

/// The image's number on its thumbnail, the `N` of the `[imagem N]` in the text. Drawn only: the
/// thumbnail's name already says it.
pub(crate) fn thumb_n(t: &Theme, key: &str, n: usize) -> El {
    row()
        .absolute(size::STROKE + space::S4, size::STROKE + space::S4)
        .h(size::THUMB_X)
        .px(space::S4)
        .radius(radius::FULL)
        .fill(t.surface)
        .border(size::STROKE, t.border)
        .center()
        .child(text(n.to_string()).key(key).font(type_::KBD).color(t.text))
}

/// `.link.neutral`: navigates or opens, underlined; Enter presses. Disabled (`.link.is-disabled`),
/// in the disabled text color, with the line's underline, out of Tab.
pub(crate) fn link(t: &Theme, key: &str, label: String, disabled: bool) -> El {
    let len = label.len();
    let (ink, line) = if disabled {
        (t.text_disabled, t.divider)
    } else {
        (t.text_muted, t.border_hover)
    };
    let l = text(label)
        .key(key)
        .role("link")
        .font(type_::SMALL)
        .color(ink)
        .text_decoration(TextDecoration::underline(0..len).color(line).offset(3.0));
    if disabled {
        l.disabled(true)
    } else {
        tab_stop(l).focusable(true).press_on_return().focus_ring(
            size::FOCUS_RING,
            size::FOCUS_OFFSET,
            t.focus,
        )
    }
}

/// A text (or a line) that is pressed as a link, without changing how it appears: role `link`, in
/// Tab, Enter presses, the focus ring by keyboard.
pub(crate) fn as_link(t: &Theme, el: El) -> El {
    tab_stop(el)
        .role("link")
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
}

/// A row that leads to another screen (`.nav-item`): role `link`, in Tab, Enter presses; the
/// background on hover, except on the selected one, which already has its own.
pub(crate) fn nav_link(t: &Theme, row_: El, selected: bool) -> El {
    let l = row_
        .role("link")
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus);
    if selected {
        l.current(rune::Current::Page)
    } else {
        l.hover_fill(t.tint_hover).press_fill(t.tint_pressed)
    }
}

/// `.status` with an error: the red label (with key `key`), the why and the action; 24 minimum
/// height, wrapping the line. The row has no key: whoever uses it gives its own.
pub(crate) fn error_row(t: &Theme, key: &str, tag_: &str, reason: El, action: Option<El>) -> El {
    row()
        .min_h(size::STATUS)
        .gap(space::S8)
        .items_center()
        .flex_wrap()
        .child(tag(t, Tag::Danger, key, tag_.to_owned()))
        // Shrinks to wrap inside the row, instead of going past the window.
        .child(reason.min_w(0.0).shrink())
        .children(action)
}

/// `.field`: the border, radius and background of a field, with focus, error and disabled; `area`
/// is the tall multi-line box (`.field.is-area`).
#[derive(Clone, Copy, Default)]
pub(crate) struct FieldLook {
    pub focused: bool,
    pub error: bool,
    pub disabled: bool,
    pub area: bool,
}

pub(crate) fn field_box(t: &Theme, key: &str, look: FieldLook, child: El) -> El {
    let edge = if look.error {
        t.danger
    } else if look.focused {
        t.focus
    } else {
        t.border
    };
    let b = col()
        .key(key)
        .border(size::STROKE, edge)
        .radius(radius::MD)
        .fill(if look.disabled { t.fill_1 } else { t.surface });
    let b = if look.area {
        b.w_full().h(size::AREA).px(space::S16).py(space::S8)
    } else {
        b.grow(1.0)
            .min_w(0.0)
            .min_h(size::CONTROL)
            .px(space::S8)
            .py(space::S4 - size::STROKE)
    };
    // In focus or with an error, the border does not change on hover.
    let b = if look.disabled {
        b
    } else if look.error || look.focused {
        b.hover_border(edge)
    } else {
        b.hover_border(t.border_hover)
    };
    b.child(child)
}

/// `.scrim`: the scrim over the whole window, with `child` in the middle, or at the `top` of the
/// top (`.scrim.is-top`). The scrim is not read; `child` is.
pub(crate) fn scrim(t: &Theme, key: &str, top: Option<f32>, child: El) -> El {
    // The layer keeps 16 from the window's edges, so the panel never touches them.
    let layer = col()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .padding(space::S16);
    let layer = if let Some(top) = top {
        layer.pt(top).items_center()
    } else {
        layer.center()
    };
    el().key(key)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(t.overlay)
                .a11y_hidden(),
        )
        .child(layer.child(child))
}

/// `.hint`: each key and its word, 12/16, on a single line, cut at the end. Word `i`
/// has the key `{key}-{i}`.
pub(crate) fn key_hints(t: &Theme, key: &str, pairs: &[(&str, &str)]) -> El {
    row()
        .key(key)
        .shrink()
        .min_w(0.0)
        .clip_x()
        // The clip is snapped to whole pixels: one more keeps a last word that ends on a fraction
        // of a pixel whole.
        .pr(1.0)
        .items_center()
        .gap(space::S8)
        .children(pairs.iter().enumerate().flat_map(|(i, (cap, word))| {
            [
                kbd(t, cap),
                text(word.to_string())
                    .key(format!("{key}-{i}"))
                    .font(type_::HINT)
                    .color(t.text_muted),
            ]
        }))
}

/// A command to copy: mono 13/20, selectable.
pub(crate) fn command(t: &Theme, key: &str, line: &str) -> El {
    text(line.to_owned())
        .key(key)
        .font(type_::MONO)
        .color(t.text)
        .selectable(true)
}

/// The least width of a command block's «Copiar»: «Copiado» fits in it, so the usual swap does not
/// move the command; the rare «Não copiado» widens it. A fixed 96 left `gh --version` cut in the
/// sidebar's block.
// shortcut: «Não copiado» still widens the button; reserving its width hides `gh --version` in the
// sidebar's block. Upgrade with an icon-only copy state for narrow blocks once the guide draws one.
const COPY_W: f32 = space::S64;

/// The commands between backticks of a sentence (the `gh` ones already come without backticks), in
/// order.
pub(crate) fn commands_in(sentence: &str) -> Vec<String> {
    sentence
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// The sentences of `sentence` without the ones that carry a command (between backticks): where the
/// command has no copy block, the note says what happened and points to where it is.
pub(crate) fn without_commands(sentence: &str) -> String {
    sentence
        .split_inclusive(". ")
        .map(str::trim)
        .filter(|s| !s.contains('`'))
        .collect::<Vec<_>>()
        .join(" ")
}

/// One copy block per command of the sentence, with keys `{prefix}-0`, `{prefix}-1`… A command
/// that starts with `/` is typed inside a program; the others in a shell.
pub(crate) fn command_copies(
    t: &Theme,
    tr: &crate::i18n::T,
    copied: Option<&crate::clip::Copied>,
    prefix: &str,
    sentence: &str,
) -> Vec<El> {
    commands_in(sentence)
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let p = if c.starts_with('/') {
                Prompt::Program
            } else {
                Prompt::Shell
            };
            command_copy(t, tr, copied, &format!("{prefix}-{i}"), c, p)
        })
        .collect()
}

/// Where a command is typed: the glyph before it in its block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Prompt {
    /// In a terminal: `$`.
    Shell,
    /// Inside the program that is already open (`/login` in Claude Code): `›`.
    Program,
}

impl Prompt {
    fn glyph(self) -> &'static str {
        match self {
            Prompt::Shell => "$",
            Prompt::Program => "›",
        }
    }
}

/// A command to run outside ibid (`.cmd` of the guide): on the code ground with a hairline, the
/// prompt in gray (neither selectable nor copied), the command in mono on one line (a long one
/// scrolls sideways) and the small bordered «Copiar» at the right. Copied, the button says
/// «Copiado» for two seconds (and the screen reader hears it), without changing size; refused by
/// the clipboard, «Não copiado». `copied`: the block copied now.
pub(crate) fn command_copy(
    t: &Theme,
    tr: &crate::i18n::T,
    copied: Option<&crate::clip::Copied>,
    key: &str,
    line: &str,
    prompt: Prompt,
) -> El {
    let done = copied.filter(|c| c.key == key).map(|c| c.ok);
    let shown = match done {
        Some(true) => tr.copied(),
        Some(false) => tr.not_copied(),
        None => tr.copy(),
    };
    let button_key = format!("{key}-copy");
    let (k, l) = (key.to_owned(), line.to_owned());
    let button = Button::new(&button_key, shown)
        .size(Size::Sm)
        .on_press(move |s: &mut State, tx: &mut Tx| crate::clip::copy(s, tx, &k, &l))
        .el(t)
        .label(tr.copy_command(line))
        .min_w(COPY_W)
        .justify_center();
    row()
        .key(key)
        .w_full()
        .min_h(size::CONTROL + space::S8)
        .pl(space::S16)
        .pr(space::S4)
        .gap(space::S8)
        .items_center()
        .fill(t.code_bg)
        // The divider disappears on the dark code background (#000); the border does not.
        .border(size::STROKE, t.border)
        .radius(radius::SM)
        .child(
            text(prompt.glyph())
                .key(format!("{key}-prompt"))
                .font(type_::MONO)
                .color(t.text_muted)
                .a11y_hidden(),
        )
        .child(
            row()
                .key(format!("{key}-scroll"))
                .grow(1.0)
                .min_w(0.0)
                .scroll_x()
                .child(command(t, &format!("{key}-text"), line)),
        )
        .child(button)
}

pub(crate) enum Tag {
    Neutral,
    /// `.tag.warn`: maybe overdue.
    Warn,
    Danger,
    /// `.tag.success`; the first to use it is the stage 6 screen.
    #[allow(dead_code)]
    Success,
}

/// `.tag`: state label, 12/20; color only when there is a problem.
pub(crate) fn tag(t: &Theme, kind: Tag, key: &str, label: String) -> El {
    let (fill, ink) = match kind {
        Tag::Neutral => (t.fill_1, t.text_muted),
        Tag::Warn => (t.warn_bg, t.warn_text),
        Tag::Danger => (t.danger_bg, t.danger_text),
        Tag::Success => (t.success_bg, t.success_text),
    };
    row()
        .key(key)
        .px(space::S8)
        .radius(radius::SM)
        .fill(fill)
        .child(text(label).font(type_::TAG).color(ink))
}

/// The 12 px icon of an item's kind, in the muted ink: the same wherever the kind is named.
pub(crate) fn kind_icon(t: &Theme, kind: ClaimKind) -> El {
    let glyph = match kind {
        ClaimKind::Decision => &icons::KIND_DECISION,
        ClaimKind::Task => &icons::KIND_TASK,
        ClaimKind::Question => &icons::KIND_QUESTION,
        ClaimKind::Fact => &icons::KIND_FACT,
        ClaimKind::Idea => &icons::KIND_IDEA,
    };
    icon(glyph, size::THUMB_X_ICON).color(t.text_muted)
}

/// The tag of an item's kind: its icon before the name, in the neutral tag's grey. `None`: a tag
/// with no kind of item (a note, a project).
pub(crate) fn kind_tag(t: &Theme, key: &str, kind: Option<ClaimKind>, label: String) -> El {
    let Some(kind) = kind else {
        return tag(t, Tag::Neutral, key, label);
    };
    // `.tag` with the icon in front: the same fill, height and ink as `tag(.., Tag::Neutral, ..)`.
    row()
        .key(key)
        .items_center()
        .gap(space::S4)
        .pl(space::S4 + size::STROKE)
        .pr(space::S8)
        .radius(radius::SM)
        .fill(t.fill_1)
        .child(kind_icon(t, kind))
        .child(text(label).font(type_::TAG).color(t.text_muted))
}

/// `.kbd`: shortcut key with a border.
pub(crate) fn kbd(t: &Theme, label: &str) -> El {
    row()
        .border(size::STROKE, t.border)
        .radius(radius::SM)
        .px(space::S4)
        .child(text(label.to_owned()).font(type_::KBD).color(t.text_muted))
}

/// `.chip` inside running text.
pub(crate) fn chip(t: &Theme) -> PillStyle {
    PillStyle::new()
        .bg(t.fill_2)
        .fg(t.text)
        .radius(radius::SM)
        .pad_x(space::S4)
        // `.chip` has no margin: the space around it is the text's own.
        .margin_x(0.0)
}

/// `.kbd` inside running text: only the border, in the text's letter size.
pub(crate) fn kbd_pill(t: &Theme) -> PillStyle {
    PillStyle::new()
        .bg(t.surface)
        .ring(t.border, size::STROKE)
        .fg(t.text_muted)
        .radius(radius::SM)
        .pad_x(space::S4)
}

/// `.thumb`: an image's thumbnail, 96×64, cropped to cover; without one, the icon.
pub(crate) fn thumb(t: &Theme, key: &str, label: &str, pixels: Option<&Pixels>) -> El {
    let b = row()
        .key(key)
        .role("img")
        .label(label)
        .w(size::THUMB_W)
        .h(size::THUMB_H)
        .radius(radius::MD)
        .border(size::STROKE, t.border)
        .fill(t.fill_2)
        // The image stays inside the border.
        .padding(size::STROKE)
        .center();
    match pixels {
        Some(px) => b.child(
            el().w_full()
                .h_full()
                .radius(radius::MD - size::STROKE)
                .clip_rounded(radius::MD - size::STROKE)
                .pixels_fit(px, SurfaceFit::Fill),
        ),
        None => b.child(icon(&icons::IMAGE, size::ICON).color(t.text_muted)),
    }
}

/// `.thumb` of a sent image: the same thumbnail as a button that opens it (Enter and Space press, the
/// ring only from the keyboard); `label` is its name.
pub(crate) fn thumb_button<M>(
    t: &Theme,
    key: &str,
    label: &str,
    pixels: Option<&Pixels>,
    on_press: impl IntoPressHandler<M>,
) -> El {
    tab_stop(thumb(t, key, label, pixels))
        .role("button")
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .hover_border(t.border_hover)
        .on_press(on_press)
}

/// `.spin`: the spinning ring, in the color of the text beside it, at 70 %.
pub(crate) fn spinner(t: &Theme, key: &str) -> El {
    icon(&icons::SPIN, size::SPIN)
        .key(key)
        .color(t.text_muted)
        .opacity(0.7)
        .looping(LoopSpec::rotation(1.0))
}

/// A sentence with commands between backticks (those of `i18n`; the `gh` ones arrive as `GH_TICK`):
/// without the backticks, the commands in mono, and the whole sentence selectable, to copy; it
/// wraps the line, never cuts. The commands are mono like those of `command`, but in the sentence's
/// size and color (12 in the sidebar, 13 in the list).
pub(crate) fn with_commands(sentence: &str) -> El {
    let mut plain = String::new();
    let mut spans = Vec::new();
    for (i, part) in sentence.split('`').enumerate() {
        // The `gh`'s own backticks go back to being backticks, with no command.
        let part = part.replace(crate::i18n::GH_TICK, "`");
        if i % 2 == 1 {
            spans.push(Span::new(plain.len(), plain.len() + part.len()).mono());
        }
        plain.push_str(&part);
    }
    rich(plain, spans).selectable(true)
}

/// `.find`: the 32 bordered control that opens search, with the `Ctrl K` key.
pub(crate) fn find_control(t: &Theme, tr: &crate::i18n::T, key: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(tr.find_control())
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .h(size::CONTROL)
        .min_w(0.0)
        .px(space::S8)
        .gap(space::S8)
        .items_center()
        .radius(radius::MD)
        .fill(t.surface)
        .border(size::STROKE, t.border)
        .hover_border(t.border_hover)
        .child(icon(&icons::SEARCH, size::ICON).color(t.text_muted))
        .child(
            text(tr.find_control())
                .key(format!("{key}-label"))
                .font(type_::SMALL)
                .color(t.text_muted)
                .grow(1.0)
                .min_w(0.0),
        )
        .child(kbd(t, tr.ctrl_k()))
        .on_press(|s: &mut State, tx: &mut Tx| crate::screens::palette::open(s, tx))
}

/// `.scroll-bar`: the plain bar of a long page or list, over the viewport's right edge while its
/// content overflows. Thin in `border_hover` at rest; under the pointer `text_muted` and wider, on
/// a faint track (the chat's own bar over the whole history is `view/history.rs`).
pub fn scroll_bar(t: &Theme, viewport: El) -> El {
    use rune_kit_core::{ScrollBar, ScrollBarStyle};
    viewport.scroll_bar_styled(
        ScrollBarStyle::native(t.border_hover, t.text_muted)
            .width(size::BAR_THUMB)
            .hover_width(size::BAR_THUMB_WIDE)
            .track_hover(t.tint_hover)
            .inside()
            .always_visible(),
    )
}

/// `.skel`: a waiting row in the shape of a list row (a checkbox square, the name bar and, when
/// `bars.1 > 0`, a shorter bar on the right), without shimmer; the widths vary like real names.
pub fn skeleton_row(t: &Theme, key: &str, (name, why): (f32, f32)) -> El {
    let bar = |w: f32| {
        el().w(w)
            .min_w(0.0)
            .shrink()
            .h(space::S8)
            .radius(radius::SM)
            .fill(t.fill_2)
    };
    row()
        .key(key)
        .h(size::ROW)
        .px(space::S8)
        .gap(space::S8)
        .items_center()
        .child(
            el().w(size::ICON)
                .h(size::ICON)
                .radius(radius::SM)
                .fill(t.fill_1)
                .border(size::STROKE, t.divider),
        )
        .child(bar(name))
        .child(el().grow(1.0))
        .children((why > 0.0).then(|| bar(why)))
}

/// One choice of a `.seg` toggle: its label, filled when it is the chosen one.
pub(crate) fn seg_option(t: &Theme, key: &str, label: &str, on: bool) -> El {
    let o = row()
        .key(key)
        .role("radio")
        .label(label)
        .checked(on)
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .px(space::S8)
        .center()
        .radius(radius::SM)
        .focus_ring(size::FOCUS_RING, 0.0, t.focus)
        .child(
            text(label)
                .font(type_::SMALL)
                .color(if on { t.text } else { t.text_muted })
                .truncate()
                .help_when_truncated(label),
        );
    if on {
        o.fill(t.surface).border(size::STROKE, t.border)
    } else {
        o.hover_fill(t.tint_hover)
    }
}

/// `.seg`: choices side by side, one Tab stop (on `active`); ← → choose and apply at once (Rune
/// presses a radio when the arrows move onto it). `h`: the toggle's height.
pub(crate) fn segmented(
    t: &Theme,
    key: &str,
    label: &str,
    active: &str,
    h: f32,
    opts: Vec<El>,
) -> El {
    row()
        .key(key)
        .role("radiogroup")
        .label(label)
        .min_w(0.0)
        .shrink()
        .h(h)
        .padding(space::S4)
        .gap(space::S4)
        .fill(t.fill_1)
        .radius(radius::MD)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Horizontal)
        .focus_group_wrap(false)
        .focus_group_active(active)
        .children(opts)
}

/// `.repo-chip` (board `projeto/cabecalho`): a linked repository as a button that opens its menu:
/// GitHub's mark, `owner/` muted, the name (mono: it is an identifier, cut with an ellipsis when
/// the column is short; the whole name in the hint) and a chevron. `open`: its menu is open.
pub(crate) fn repo_chip(
    t: &Theme,
    key: &str,
    owner: &str,
    name: &str,
    label: String,
    open: bool,
) -> El {
    let inside = vec![
        text(format!("{owner}/"))
            .key(format!("{key}-owner"))
            .font(type_::MONO)
            .color(t.text_muted),
        text(name.to_owned())
            .key(format!("{key}-name"))
            .font(type_::MONO)
            .color(t.text)
            .min_w(0.0)
            .truncate(),
    ];
    github_chip(t, key, label, open, inside).help(format!("{owner}/{name}"))
}

/// The bordered button of `repo_chip`, around `inside`: GitHub's mark before it, a chevron after.
pub(crate) fn github_chip(t: &Theme, key: &str, label: String, open: bool, inside: Vec<El>) -> El {
    tab_stop(row())
        .key(key)
        .role("button")
        .label(label)
        .expanded(open)
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, 0.0, t.focus)
        .h(size::CONTROL_SM)
        .px(space::S4)
        .gap(space::S4)
        .items_center()
        .min_w(0.0)
        .radius(radius::MD)
        .border(size::STROKE, if open { t.border_hover } else { t.border })
        .hover_fill(t.tint_hover)
        .press_fill(t.tint_pressed)
        .child(icon(&icons::GITHUB, size::ICON).color(t.text_muted))
        .children(inside)
        .child(icon(&icons::CHEVRON_DOWN, size::ICON).color(t.text_muted))
}

#[cfg(test)]
mod tests {
    use rune::{Key, KeyEvent, Mods, col, text};

    use super::{Button, error_row, icon_button, link};
    use crate::icons;

    /// Without a copy block, the note stays without the commands' sentences.
    #[test]
    fn a_note_without_commands_keeps_only_the_sentences_without_one() {
        assert_eq!(
            super::without_commands(
                "Não foi possível ler a/b: o gh está sem login. Rode `gh auth login` e tente de novo. Lidos às 14h18."
            ),
            "Não foi possível ler a/b: o gh está sem login. Lidos às 14h18."
        );
        assert_eq!(
            super::without_commands("Sem comando aqui."),
            "Sem comando aqui."
        );
    }

    /// A panic inside `outside_tab` does not leave the controls out of Tab forever.
    #[test]
    fn outside_tab_comes_back_even_after_a_panic() {
        let hit = std::panic::catch_unwind(|| super::outside_tab(true, || panic!("in the middle")));
        assert!(hit.is_err());
        assert!(!super::TAB_OFF.get(), "Tab comes back");
    }
    use crate::testing::probe::{el, inside, probe};
    use crate::theme::{size, theme, type_};

    /// A long command scrolls sideways inside its block: the block keeps one line and its width;
    /// both prompts render.
    #[test]
    fn a_long_command_does_not_grow_its_block() {
        fn block(t: &crate::theme::Theme, key: &str, cmd: &str, p: super::Prompt) -> rune::El {
            col().w(320.0).child(super::command_copy(
                t,
                &crate::i18n::T(crate::i18n::Lang::Pt),
                None,
                key,
                cmd,
                p,
            ))
        }
        let rt = probe(
            |t| {
                col()
                    .child(block(t, "short", "claude", super::Prompt::Shell))
                    .child(block(
                        t,
                        "long",
                        "gh api repos/cooperativa-sul/site-institucional-da-cooperativa-2027/issues?state=open&per_page=100",
                        super::Prompt::Program,
                    ))
            },
            (480.0, 200.0),
        );
        let (short, long) = (el(&rt, "short").rect, el(&rt, "long").rect);
        assert_eq!((long[2], long[3]), (short[2], short[3]), "same size");
        assert_eq!(el(&rt, "short-prompt").text.as_deref(), Some("$"));
        assert_eq!(el(&rt, "long-prompt").text.as_deref(), Some("›"));
        assert!(!el(&rt, "long-text").wrap, "one line");
    }

    /// With «reduzir animações» on, the spinner holds still (a non-essential loop): nothing asks
    /// for the next frame.
    #[test]
    fn the_spinner_holds_still_with_reduced_motion() {
        let show = |t: &crate::theme::Theme| super::spinner(t, "spin");
        let mut rt = probe(show, (200.0, 200.0));
        assert!(rt.frame(0.016), "it turns normally");
        let mut rt = probe(show, (200.0, 200.0));
        rt.set_system_reduced_motion(true);
        rt.frame(0.016);
        assert!(!rt.frame(0.016), "held still");
    }

    /// The block's edge stays visible on the dark code background (#000): the border token, not the
    /// divider, which disappears on black.
    #[test]
    fn the_command_block_edge_shows_in_dark() {
        let rt = probe(
            |_| {
                super::command_copy(
                    &crate::theme::theme(true),
                    &crate::i18n::T(crate::i18n::Lang::Pt),
                    None,
                    "cmd",
                    "gh auth login",
                    super::Prompt::Shell,
                )
            },
            (480.0, 200.0),
        );
        let dark = crate::theme::theme(true);
        assert_eq!(
            el(&rt, "cmd").border_color.map(|c| c.hex()),
            Some(dark.border.hex())
        );
    }

    /// In a sentence, a command that starts with `/` is typed inside the program (`›`); the others
    /// in a terminal (`$`).
    #[test]
    fn a_slash_command_in_a_sentence_gets_the_program_prompt() {
        let rt = probe(
            |t| {
                col().w(320.0).children(super::command_copies(
                    t,
                    &crate::i18n::T(crate::i18n::Lang::Pt),
                    None,
                    "cmd",
                    "Num terminal, rode `claude` e, dentro dele, `/login`.",
                ))
            },
            (480.0, 200.0),
        );
        assert_eq!(el(&rt, "cmd-0-prompt").text.as_deref(), Some("$"));
        assert_eq!(el(&rt, "cmd-1-prompt").text.as_deref(), Some("›"));
    }

    #[test]
    fn an_icon_button_is_24_square_and_names_itself() {
        let rt = probe(
            |t| icon_button(t, "more", &icons::MORE, "Mais ações"),
            (320.0, 120.0),
        );
        let b = el(&rt, "more");
        assert_eq!((b.rect[2], b.rect[3]), (size::CONTROL_SM, size::CONTROL_SM));
        assert_eq!(b.role, "button");
        assert_eq!(b.label.as_deref(), Some("Mais ações"));
        assert_eq!(b.accessible_name.as_deref(), Some("Mais ações"));
        assert!(b.focusable);
    }

    #[test]
    fn a_long_error_wraps_and_keeps_its_action_inside_a_720_window() {
        let rt = probe(
            |t| {
                error_row(
                    t,
                    "erro",
                    "Não salva",
                    text("A migração não foi guardada porque o banco não respondeu a tempo; a ação continua no campo e não é só tentar de novo mais tarde, é conferir o disco.")
                        .key("erro-why")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .min_w(0.0)
                        .wrap(),
                    Some(Button::new("erro-retry", "Tentar de novo").el(t)),
                )
                .key("erro-row")
                // As in a message's column: the row has its width.
                .w_full()
            },
            size::MIN_WINDOW,
        );
        let window = [0.0, 0.0, size::MIN_WINDOW.0, size::MIN_WINDOW.1];
        let row = el(&rt, "erro-row");
        assert!(row.rect[3] >= size::STATUS, "at least 24 high");
        assert!(
            el(&rt, "erro-why").rect[3] > type_::SMALL.line_height,
            "the sentence wraps"
        );
        assert!(
            inside(window, el(&rt, "erro-retry").rect),
            "the action stays in the window"
        );
        assert!(inside(window, row.rect));
        let tag = el(&rt, "erro");
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.path.starts_with(&tag.path) && e.text.as_deref() == Some("Não salva")),
            "the label has the key"
        );
    }

    /// Without an action, the label (20) and the hint sentence (16) would give 20: `.status` asks
    /// for 24.
    #[test]
    fn an_error_row_without_an_action_is_still_24_high() {
        let rt = probe(
            |t| {
                error_row(
                    t,
                    "erro",
                    "Não salva",
                    text("o banco de notas não respondeu")
                        .font(type_::HINT)
                        .color(t.text_muted),
                    None,
                )
                .key("erro-row")
            },
            (320.0, 120.0),
        );
        assert!(el(&rt, "erro-row").rect[3] >= size::STATUS);
    }

    #[test]
    fn a_disabled_link_has_the_disabled_colour_and_is_no_tab_stop() {
        let mut rt = probe(
            |t| {
                col()
                    .child(link(t, "on", "Tentar".into(), false))
                    .child(link(t, "off", "Tentar".into(), true))
            },
            (320.0, 120.0),
        );
        let t = theme(false);
        let (on, off) = (el(&rt, "on"), el(&rt, "off"));
        assert_eq!((on.role, off.role), ("link", "link"));
        assert_eq!(off.text_color.map(|c| c.hex()), Some(t.text_disabled.hex()));
        assert_eq!(on.text_color.map(|c| c.hex()), Some(t.text_muted.hex()));
        assert!(off.disabled && !off.focusable && on.focusable);
        for _ in 0..3 {
            rt.key(KeyEvent {
                key: Key::Tab,
                mods: Mods::default(),
            });
            rt.frame(0.016);
            assert!(
                !el(&rt, "off").focused,
                "the disabled one does not enter Tab"
            );
        }
    }
}
