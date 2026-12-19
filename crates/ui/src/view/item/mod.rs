//! O painel do item (board `item/01`, opção A): a barra com o tipo e o estado, o corpo que rola
//! (o texto, o aviso, os fatos, a nota de onde veio e o histórico) e o pé com as ações. Na janela
//! larga, uma coluna de 384 à direita; na estreita, por cima da tela, a partir da borda direita.

mod actions;
mod history;
#[cfg(test)]
mod tests;

use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use ibid_core::item_page::{HistoryStep, ItemAction, ItemPage, Step, moved_away, moved_from};
use ibid_core::model::{ClaimKind, INBOX_NAME};
use ibid_core::state::Standing;
use rune::tok::TextStyle;
use rune::{El, ScrollSpec, Tx, col, el, row, text};

use super::parts::{Tag, chip, icon_button, kbd, link, strong, tag};
use crate::i18n::{T, kind_name};
use crate::icons;
use crate::screens::item::{self, ItemPanel, KEY};
use crate::state::State;
use crate::theme::{Theme, radius, shadow, size, space, type_};
use crate::worker::JobError;

pub(crate) use actions::said_failed;

/// `.panel .lead`: 20/32 regular.
const LEAD: TextStyle = TextStyle {
    weight: type_::REGULAR,
    ..type_::TITLE
};

/// `.facts`: 13 na linha de 24; a coluna dos nomes tem 80.
const FACT_LABEL: f32 = 80.0;

/// `.origin .text.is-clamped`: três linhas de 24 (72 px).
const ORIGIN_LINES: usize = 3;

/// A largura do texto da nota de onde veio: o painel menos 24 de cada lado e 16 de cada lado
/// dentro da caixa.
const ORIGIN_W: f32 = size::PANEL - 2.0 * space::S24 - 2.0 * space::S16;

/// A nota de onde veio passa de três linhas na coluna dela, medida como o Rune a põe:
/// «Mostrar tudo».
fn origin_long(text: &str) -> bool {
    let (_, h) = rune::text::measure(text, &[], type_::BODY, Some(ORIGIN_W));
    h > ORIGIN_LINES as f32 * type_::BODY.line_height + 0.5
}

/// O que um link do aviso faz.
type Press = Box<dyn Fn(&mut State, &mut Tx)>;

/// O dia de hoje e o fuso, para as datas do painel.
pub(super) struct Days {
    pub tz: FixedOffset,
    pub today: NaiveDate,
}

impl Days {
    fn of(s: &State) -> Self {
        let tz = s.chat.shell.tz;
        Self {
            tz,
            today: s.chat.shell.now.with_timezone(&tz).date_naive(),
        }
    }

    fn day(&self, at: DateTime<Utc>) -> NaiveDate {
        at.with_timezone(&self.tz).date_naive()
    }
}

/// O passo mais novo que `f` aceita.
fn newest(page: &ItemPage, f: impl Fn(&Step) -> bool) -> Option<&HistoryStep> {
    page.steps.iter().find(|s| f(&s.what))
}

/// O nome de um projeto como a pessoa o vê.
fn shown<'a>(tr: &T, name: &'a str) -> &'a str {
    if name == INBOX_NAME { tr.inbox() } else { name }
}

/// O painel aberto: na janela larga, a coluna ao lado da tela; na estreita, por cima, com o véu
/// atrás e o foco preso nele.
pub(crate) fn view(s: &State, p: &ItemPanel, t: &Theme, tr: &T, narrow: bool) -> El {
    let kind = p.page.as_ref().map(|pg| pg.line.claim.kind);
    let label = tr.panel_label(kind.map_or("", |k| kind_name(tr.0, k)));
    let mut panel = col()
        .key(KEY)
        .label(label)
        .focusable(true)
        .tab_index(-1)
        .no_focus_ring()
        .w(size::PANEL)
        .h_full()
        .min_h(0.0)
        .fill(t.surface)
        .child(bar(s, p, t, tr));
    if let Some(page) = &p.page {
        panel = panel
            .child(body(s, p, page, t, tr))
            .children(actions::foot(s, p, page, t, tr));
    } else {
        panel = panel.child(el().grow(1.0));
    }
    if !narrow {
        return panel
            .role("complementary")
            .border_sides([0.0, 0.0, 0.0, size::STROKE], t.divider);
    }
    let panel = panel
        .role("dialog")
        .pin(None, Some(0.0), Some(0.0), Some(0.0))
        .modal_tx(true, item::close)
        .shadow(shadow::STRONG_Y, shadow::STRONG_BLUR, t.shadow_strong);
    el().key("item-scrim")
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
        .child(panel)
}

/// `.panel .bar`: o tipo, o estado, a tecla `Esc` e «Fechar o painel».
fn bar(s: &State, p: &ItemPanel, t: &Theme, tr: &T) -> El {
    let mut bar = row()
        .key("item-bar")
        .h(space::S48)
        .pl(space::S24)
        .pr(space::S8)
        .items_center()
        .gap(space::S8)
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider);
    if let Some(page) = &p.page {
        let kind = page.line.claim.kind;
        bar = bar
            .child(
                text(kind_name(tr.0, kind))
                    .key("item-kind")
                    .font(strong(type_::SMALL))
                    .color(t.text),
            )
            .child(state(s, page, t, tr));
    }
    bar.child(el().grow(1.0)).child(kbd(t, tr.esc())).child(
        icon_button(t, "item-close", &icons::CLOSE, tr.close_panel())
            .on_press(|s: &mut State, tx: &mut Tx| item::close(s, tx)),
    )
}

/// O estado na barra: «aberta» / «valendo» em cinza, ou a etiqueta do que tirou o item de vigor,
/// com o dia em que deixou de valer (o mesmo da página do projeto).
fn state(s: &State, page: &ItemPage, t: &Theme, tr: &T) -> El {
    let days = Days::of(s);
    let line = &page.line;
    let kind = line.claim.kind;
    let ended = days.day(line.ended_at.unwrap_or(s.chat.shell.now));
    let muted = |label: &str| {
        text(label.to_owned())
            .key("item-state")
            .font(type_::SMALL)
            .color(t.text_muted)
    };
    match line.standing {
        Standing::ConcludedBy(_) if item::completion_window(s) => {
            tag(t, Tag::Success, "item-state", tr.completed_now().into())
        }
        Standing::Current if kind == ClaimKind::Task => muted(tr.state_open()),
        Standing::Current => muted(tr.state_in_effect()),
        Standing::SupersededBy(_) => {
            let label = tr.superseded_on(kind, ended, days.today);
            tag(t, Tag::Neutral, "item-state", label)
        }
        Standing::ConcludedBy(_) => {
            let label = tr.concluded_on(ended, days.today);
            tag(t, Tag::Success, "item-state", label)
        }
        Standing::Retracted => {
            let label = tr.undone_on(kind, ended, days.today);
            tag(t, Tag::Neutral, "item-state", label)
        }
        Standing::Pending(_) => tag(t, Tag::Neutral, "item-state", tr.pending_tag().into()),
    }
}

/// O corpo que rola: o texto, o aviso, os fatos, a nota de onde veio e o histórico.
fn body(s: &State, p: &ItemPanel, page: &ItemPage, t: &Theme, tr: &T) -> El {
    let line = &page.line;
    let in_effect = matches!(line.standing, Standing::Current | Standing::Pending(_));
    let mut lead = text(line.claim.text.clone())
        .key("item-text")
        .font(LEAD)
        .color(if in_effect { t.text } else { t.text_muted })
        .wrap_anywhere();
    // Uma cópia movida desfeita não foi riscada pela pessoa: o movimento é que foi desfeito.
    if line.standing == Standing::Retracted && moved_from(line).is_none() {
        lead = lead.strike(0, line.claim.text.len(), Some(t.border_hover));
    }
    let content = col()
        .padding(space::S24)
        .child(lead)
        // A ação que não deu toma o lugar do aviso: o item continua como estava.
        .children(match &p.error {
            Some((a, e)) => Some(actions::error_line(s, p, page, *a, e, t, tr).mt(space::S16)),
            None => notice(s, page, t, tr),
        })
        .children(facts(s, page, t, tr))
        .child(heading(t, "item-origin-title", tr.where_from().to_owned()))
        .child(origin(s, p, page, t, tr))
        .child(history::view(s, page, t, tr));
    col()
        .key("item-body")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(space::S32)
        .child(content)
}

/// `.panel h3`: 13 forte, 24 acima e 8 abaixo.
pub(super) fn heading(t: &Theme, key: &str, label: String) -> El {
    text(label)
        .key(key)
        .role("heading")
        .font(strong(type_::SMALL))
        .color(t.text)
        .mt(space::S24)
        .mb(space::S8)
}

/// Um texto pequeno e cinza que quebra.
fn small(t: &Theme, key: &str, s: String) -> El {
    text(s)
        .key(key)
        .font(type_::SMALL)
        .color(t.text_muted)
        .min_w(0.0)
        .wrap()
}

/// O aviso sob o texto, quando há: possivelmente vencido, o que está no lugar, como foi
/// concluído, que foi desfeito, ou a pergunta que ele espera.
fn notice(s: &State, page: &ItemPage, t: &Theme, tr: &T) -> Option<El> {
    let days = Days::of(s);
    let line = &page.line;
    let kind = line.claim.kind;
    let wrap = |children: Vec<El>| {
        row()
            .key("item-notice")
            .mt(space::S16)
            .flex_wrap()
            .items_center()
            .gap(space::S8)
            .children(children)
    };
    let opener = |key: &str, label: String, f: Press| {
        link(t, key, label, false).on_press(move |s: &mut State, tx: &mut Tx| f(s, tx))
    };
    let start = |text: &str| super::project::row::start_of(text, 60);
    let parts = match line.standing {
        Standing::Current if !page.stale.is_empty() => {
            let it = &page.stale[0];
            let at = it
                .closed_at
                .unwrap_or(it.updated_at)
                .with_timezone(&days.tz);
            vec![
                tag(t, Tag::Warn, "item-notice-tag", tr.maybe_outdated().into()),
                small(
                    t,
                    "item-notice-text",
                    tr.cited_closed(it, at.naive_local(), days.today),
                ),
            ]
        }
        // Movido: diz de onde saiu e onde ficou; o que está no lugar é ele mesmo.
        Standing::SupersededBy(_) if moved_away(line) => {
            let (from, to) = newest(page, |w| matches!(w, Step::Moved { .. })).and_then(|st| {
                match &st.what {
                    Step::Moved { from, to } => Some((from.clone(), to.clone())),
                    _ => None,
                }
            })?;
            vec![
                small(
                    t,
                    "item-notice-text",
                    tr.step_moved(&history::names(tr, &from), &history::names(tr, &to)),
                )
                // Um nome de projeto longo, sem espaço, quebra onde precisar.
                .wrap_anywhere()
                .grow(1.0),
            ]
        }
        Standing::SupersededBy(_) => {
            let mut v = vec![small(t, "item-notice-text", tr.not_in_effect_instead(kind))];
            if let Some(new) = &line.replaced_by {
                let id = new.id;
                v.push(opener(
                    "item-notice-link",
                    start(&new.text),
                    Box::new(move |s, _| item::follow(s, id, None)),
                ));
            }
            v
        }
        Standing::ConcludedBy(_) if line.completed_by_hand() => {
            vec![small(
                t,
                "item-notice-text",
                tr.completed_by_you_full().into(),
            )]
        }
        Standing::ConcludedBy(_) => {
            let mut v = vec![small(
                t,
                "item-notice-text",
                tr.completed_by_the_note().into(),
            )];
            // As palavras da nota, não as do item que ela gravou.
            let note = line
                .concluded_by
                .as_ref()
                .and_then(|by| page.notes.iter().find(|m| m.id == by.message));
            if let Some(note) = note {
                let msg = note.id;
                v.push(opener(
                    "item-notice-link",
                    start(&note.text),
                    Box::new(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::ChatAt(msg))),
                ));
            }
            v
        }
        // Uma cópia movida desfeita: o movimento é que foi desfeito.
        Standing::Retracted if moved_from(line).is_some() => {
            vec![small(
                t,
                "item-notice-text",
                tr.step_reopened(crate::i18n::Reopened::Move).into(),
            )]
        }
        Standing::Retracted => {
            // Só quando foi a pessoa: um item que saiu com a pergunta não foi desfeito por ela.
            let by_you = newest(page, |w| *w == Step::Undone)
                .is_some_and(|st| st.who == ibid_core::item_page::Who::Person);
            if !by_you {
                return None;
            }
            vec![small(t, "item-notice-text", tr.you_undid().into())]
        }
        Standing::Pending(_) => {
            let q = page.waits_on.as_ref()?;
            let msg = page.origin.id;
            vec![
                small(t, "item-notice-text", tr.waits_answer(&q.text)),
                opener(
                    "item-notice-link",
                    tr.answer_in_chat_cap().into(),
                    Box::new(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::ChatAt(msg))),
                ),
            ]
        }
        Standing::Current => return None,
    };
    Some(wrap(parts))
}

/// `.facts`: projetos, pessoas, prazo e o que cita; uma linha só quando há o que dizer.
fn facts(s: &State, page: &ItemPage, t: &Theme, tr: &T) -> Option<El> {
    let days = Days::of(s);
    let line = &page.line;
    let value = |key: String, v: String| {
        text(v)
            .key(key)
            .font(type_::ITEM_META)
            .color(t.text)
            .wrap_anywhere()
    };
    let mut rows: Vec<(&str, &str, El)> = Vec::new();
    if !line.projects.is_empty() {
        let names: Vec<&str> = line.projects.iter().map(|n| shown(tr, n)).collect();
        let label = if names.len() > 1 {
            tr.fact_projects()
        } else {
            tr.fact_project()
        };
        rows.push((
            "projects",
            label,
            value("item-fact-projects".into(), names.join("\n")),
        ));
    }
    if !line.people.is_empty() {
        let label = if line.people.len() > 1 {
            tr.fact_people()
        } else {
            tr.fact_person()
        };
        rows.push((
            "people",
            label,
            value("item-fact-people".into(), line.people.join("\n")),
        ));
    }
    if let Some(d) = line.claim.due {
        let in_effect = matches!(line.standing, Standing::Current | Standing::Pending(_));
        let due = if in_effect {
            tr.due(d, days.today)
        } else {
            tr.was_due(d, days.today)
        };
        rows.push(("due", tr.fact_due(), value("item-fact-due".into(), due)));
    }
    if !page.cites.is_empty() {
        let cites = col().key("item-fact-cites").gap(space::S4).children(
            page.cites.iter().enumerate().map(|(i, it)| {
                let url = it.url.clone();
                let closed = (it.state != ibid_core::host::HostState::Open)
                    .then(|| format!("{}{}", tr.meta_sep(), tr.closed_state(it)));
                row()
                    .flex_wrap()
                    .items_baseline()
                    .child(
                        link(t, &format!("item-cite-{i}"), tr.cite(it), url.is_empty()).on_press(
                            move |s: &mut State| {
                                (s.open_url)(&url);
                            },
                        ),
                    )
                    .children(closed.map(|c| small(t, &format!("item-cite-{i}-state"), c)))
            }),
        );
        rows.push(("cites", tr.fact_cites(), cites));
    }
    if rows.is_empty() {
        return None;
    }
    Some(
        col()
            .key("item-facts")
            .mt(space::S16)
            .gap(space::S4)
            .children(rows.into_iter().map(|(k, label, v)| {
                row()
                    .key(format!("item-fact-{k}-row"))
                    .gap(space::S16)
                    .items_start()
                    .child(
                        text(label.to_owned())
                            .key(format!("item-fact-{k}-label"))
                            .font(type_::ITEM_META)
                            .color(t.text_muted)
                            .w(FACT_LABEL),
                    )
                    .child(v.grow(1.0).min_w(0.0))
            })),
    )
}

/// `.origin`: a nota de onde o item veio, até três linhas com «Mostrar tudo», quando foi escrita
/// e «Ver no chat».
fn origin(s: &State, p: &ItemPanel, page: &ItemPage, t: &Theme, tr: &T) -> El {
    let days = Days::of(s);
    let note = &page.origin;
    let (shown, ranges) = super::message::chips(&note.text);
    // Medida como aparece: as marcações viram pílulas.
    let long = origin_long(&shown);
    let clamped = long && !p.origin_full;
    let pills: Vec<_> = ranges.into_iter().map(|r| (r, chip(t))).collect();
    let mut words = text(shown)
        .key("item-origin-text")
        .font(type_::BODY)
        .color(t.text)
        .wrap_anywhere()
        .selectable(true)
        .pills(pills);
    if clamped {
        words = words.max_lines(ORIGIN_LINES);
    }
    let id = note.id;
    let local = note.sent_at.with_timezone(&days.tz).naive_local();
    let by = row()
        .key("item-origin-by")
        .mt(space::S4)
        .flex_wrap()
        .items_center()
        .gap(space::S16)
        .child(small(t, "item-origin-when", tr.sent_on(local, days.today)))
        .child(
            link(t, "item-origin-see", tr.see_in_chat().into(), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    crate::nav::go(s, tx, crate::nav::Dest::ChatAt(id))
                },
            ),
        );
    col()
        .key("item-origin")
        .fill(t.fill_1)
        .radius(radius::MD)
        .py(space::S8)
        .px(space::S16)
        .child(words)
        .children(clamped.then(|| {
            row()
                .mt(space::S4)
                .child(link(t, "item-origin-more", tr.show_all(0), false).on_press(
                    |s: &mut State| {
                        if let Some(p) = &mut s.panel {
                            p.origin_full = true;
                        }
                    },
                ))
        }))
        .child(by)
}

/// O que o leitor de tela ouve quando a ação dá certo.
pub(crate) fn said_done(tr: &T, a: ItemAction, k: ClaimKind) -> String {
    use crate::i18n::Reopened;
    match a {
        ItemAction::Complete => tr.completed_now().into(),
        ItemAction::Reopen => tr.step_reopened(Reopened::Completion).into(),
        ItemAction::Unreplace => tr.step_reopened(Reopened::Replacement).into(),
        ItemAction::Undo => tr.step_undone(k),
        ItemAction::Redo => tr.step_redone(k),
        ItemAction::Move => tr.move_item().into(),
    }
}

/// Uma falha que a janela não sabe explicar melhor.
fn internal(tr: &T, e: &JobError) -> String {
    match e {
        JobError::Store(e) => super::actions::store_why(tr, e).into(),
        _ => tr.internal_error().into(),
    }
}
