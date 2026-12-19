//! A lista de repositórios (`.pick`): o filtro com a contagem, as linhas com a caixa de marcar e
//! `dono/nome`, e o estado da lista quando ela não veio. Desenha no máximo `SHOWN` linhas: o
//! filtro (local) acha as outras.

use ibid_core::usecases::{ImportError, RepoError, RepoRow, Taken};
use rune::{El, ScrollSpec, Tx, col, icon, row, text, text_input};

use super::super::button::Button;
use super::super::parts::{
    command_copies, command_copy, error_row, key_hints, link, spinner, with_commands,
};
use crate::health::retry_helps;
use crate::i18n::T;
use crate::icons;
use crate::screens::new_project::{
    self, FILTER, NewProject, Purpose, Repos, SHOWN, filter_edited, row_key, visible,
};
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};

pub(super) fn view(s: &State, n: &NewProject, t: &Theme, tr: &T) -> El {
    let intro = match n.purpose {
        Purpose::Create => tr.repos_intro(),
        Purpose::Link { .. } => tr.link_intro(),
    };
    let mut body = col().key("np-repos").w_full().min_h(0.0).shrink().child(
        with_commands(intro)
            .key("np-intro")
            .font(type_::SMALL)
            .color(t.text_muted)
            .wrap()
            .mb(space::S8),
    );
    let tag = match n.purpose {
        Purpose::Create => tr.not_created(),
        Purpose::Link { .. } => tr.not_linked(),
    };
    for (i, (repo, e)) in n.not_made.iter().enumerate() {
        let repo = repo.to_string();
        let why = match e {
            ImportError::NameTaken | ImportError::Repo(RepoError::NameTaken) => {
                tr.name_in_use().to_owned()
            }
            ImportError::Read(e) => tr.host_sentence(&repo, e),
            // Ligar a um projeto apagado entre abrir o diálogo e ligar.
            ImportError::Repo(RepoError::NotAProject) => tr.project_gone().to_owned(),
            ImportError::Repo(RepoError::Store(_)) => tr.create_no_answer().to_owned(),
        };
        let key = format!("np-not-made-{i}");
        body = body.child(
            error_row(
                t,
                &key,
                tag,
                text(tr.repo_why(&repo, &why))
                    .key(format!("{key}-why"))
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                None,
            )
            .mb(space::S8),
        );
    }
    let listed = match &n.repos {
        Some(Repos::Listed(rows)) => Some(rows),
        _ => None,
    };
    let shown = visible(n);
    let busy = n.creating.is_some();
    let placeholder = listed.map_or_else(
        || tr.filter_repos_plain().to_owned(),
        |rows| tr.filter_repos(rows.len()),
    );
    let field = text_input(&n.filter, type_::BODY)
        .key(FILTER)
        .label(&placeholder)
        .placeholder(&placeholder, t.text_placeholder)
        .color(t.text)
        .grow(1.0)
        .min_w(0.0)
        .disabled(busy || listed.is_none())
        .on_edit_opt(|s: &mut State| s.new_project.as_mut().map(|n| &mut n.filter))
        .on_input_change(|s: &mut State, _: &mut Tx| filter_edited(s));
    let count = listed.map(|rows| {
        let filtering = !n.filter.text.trim().is_empty();
        let c = if filtering {
            tr.n_of(shown.len(), rows.len())
        } else {
            tr.repos_n(rows.len())
        };
        text(c).key("np-count").font(type_::TAG).color(t.text_muted)
    });
    let filter = row()
        .key("np-filter-row")
        .h(size::CONTROL)
        .px(space::S8)
        .gap(space::S8)
        .items_center()
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider)
        .child(icon(&icons::SEARCH, size::ICON).color(t.text_muted))
        .child(field)
        .children(count);
    let list = col()
        .key("np-list")
        .role("listbox")
        .label(tr.repositories())
        .w_full()
        .h(size::PICK_LIST)
        .min_h(size::ROW * 2.0)
        .shrink()
        .padding(space::S4);
    let list = match listed {
        Some(_) if !shown.is_empty() => {
            let mut list = list
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .scroll_edge_fade(space::S32);
            for (i, r) in shown.iter().take(SHOWN).enumerate() {
                list = list.child(repo_row(n, r, i, busy, t, tr));
            }
            if shown.len() > SHOWN {
                list = list.child(
                    text(tr.more_repos(shown.len() - SHOWN))
                        .key("np-more")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .px(space::S8)
                        .py(space::S4)
                        .wrap(),
                );
            }
            list
        }
        Some(rows) => {
            let q = n.filter.text.trim();
            let line = if q.is_empty() {
                tr.repos_n(rows.len())
            } else {
                tr.no_repo_with(q)
            };
            list.child(state(t).child(state_text(t, &line)))
        }
        None => list.child(not_listed(s, n, t, tr)),
    };
    let pick = col()
        .key("np-pick")
        .w_full()
        .min_h(0.0)
        .shrink()
        .border(size::STROKE, t.border)
        .radius(radius::MD)
        .clip_rounded(radius::MD)
        .child(filter)
        .child(list);
    body = body.child(pick);
    if listed.is_some() {
        body = body.child(
            key_hints(
                t,
                "np-hints",
                &[
                    (tr.up_down(), tr.hint_choose()),
                    (tr.space_key(), tr.hint_mark()),
                    (
                        tr.ctrl_enter(),
                        match n.purpose {
                            Purpose::Create => tr.hint_create(),
                            Purpose::Link { .. } => tr.hint_link(),
                        },
                    ),
                    (tr.esc(), tr.hint_closes()),
                ],
            )
            .mt(space::S8),
        );
    }
    body
}

/// `.pick .state`: no meio da lista, cinza, com o que fazer.
fn state(_t: &Theme) -> El {
    col()
        .key("np-state")
        .w_full()
        .grow(1.0)
        .justify_center()
        .gap(space::S8)
        .px(space::S32)
}

fn state_text(t: &Theme, line: &str) -> El {
    with_commands(line)
        .key("np-state-text")
        .font(type_::SMALL)
        .color(t.text_muted)
        .wrap()
}

/// A lista ainda não veio, ou não deu: lendo, sem `gh`, sem conta, o GitHub não respondeu.
/// Cada botão pede a lista de novo; criar à mão continua valendo.
fn not_listed(s: &State, n: &NewProject, t: &Theme, tr: &T) -> El {
    let copied = s.copied.as_ref();
    let again = |label: &'static str| {
        row().child(
            Button::new("np-again", label)
                .on_press(|s: &mut State| new_project::ask(s))
                .el(t),
        )
    };
    let login = || command_copy(t, tr, copied, "np-login", "gh auth login");
    match &n.repos {
        Some(Repos::NoGh) => state(t)
            .child(state_text(t, tr.no_gh_dialog()))
            .child(login())
            .child(again(tr.look_gh_again())),
        Some(Repos::NoAccount) => state(t)
            .child(state_text(t, tr.gh_no_account()))
            .child(login())
            .child(again(tr.look_again())),
        Some(Repos::Failed { why, at }) => {
            let sentence = tr.host_sentence(tr.repo_list(), why);
            let tz = s.chat.shell.tz;
            let mut st = state(t)
                .child(state_text(t, &sentence))
                .child(
                    text(tr.tried_at(at.with_timezone(&tz).time()))
                        .key("np-state-when")
                        .font(type_::SMALL)
                        .color(t.text_muted),
                )
                .children(command_copies(t, tr, copied, "np-cmd", &sentence));
            if retry_helps(why) {
                st = st.child(again(tr.try_again()));
            }
            st
        }
        Some(Repos::Store) | Some(Repos::Broke) => {
            let why = if n.repos == Some(Repos::Store) {
                tr.create_no_answer()
            } else {
                tr.internal_error()
            };
            state(t).child(error_row(
                t,
                "np-state-tag",
                tr.list_not_read(),
                text(why)
                    .key("np-state-text")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                Some(
                    Button::new("np-again", tr.try_again())
                        .on_press(|s: &mut State| new_project::ask(s))
                        .el(t),
                ),
            ))
        }
        // Pedida e ainda sem resposta (ou, um instante, ainda não pedida).
        _ => state(t).child(
            row()
                .gap(space::S8)
                .items_center()
                .child(spinner(t, "np-state-spin"))
                .child(
                    text(tr.reading_repos())
                        .key("np-state-text")
                        .font(type_::SMALL)
                        .color(t.text_muted),
                ),
        ),
    }
}

/// `.pick .opt`: a caixa de marcar, `dono/nome` em mono e, no já tomado, por quê. A escolhida
/// tem só o fundo; a tomada fica marcada e travada e não é parada do ↑ ↓.
fn repo_row(n: &NewProject, r: &RepoRow, i: usize, busy: bool, t: &Theme, tr: &T) -> El {
    let key = row_key(i);
    let markable = n.markable(r);
    let on = !markable || n.marked.contains(&r.repo);
    let name = r.repo.to_string();
    // A caixa (`.check`): 16, com o visto; travada, no cinza.
    let mut check = row()
        .key(format!("{key}-check"))
        .w(size::ICON)
        .h(size::ICON)
        .radius(radius::SM)
        .center();
    check = match (markable && !busy, on) {
        (true, true) => check.fill(t.primary),
        (true, false) => check.fill(t.surface).border(size::STROKE, t.border_hover),
        (false, _) => check.fill(t.fill_2).border(size::STROKE, t.divider),
    };
    if on {
        let ink = if markable && !busy {
            t.on_primary
        } else {
            t.text_muted
        };
        check = check.child(
            icon(&icons::CHECK, size::ICON - space::S4)
                .key(format!("{key}-on"))
                .color(ink),
        );
    }
    let meta = match (&n.purpose, &r.taken) {
        (_, Some(Taken::Here)) => Some(tr.already_linked().to_owned()),
        (Purpose::Create, Some(Taken::Linked)) => Some(tr.already_project().to_owned()),
        (Purpose::Create, Some(Taken::Name { name, .. })) => Some(tr.already_named(name)),
        (Purpose::Create, Some(Taken::Reserved)) => Some(tr.name_reserved().to_owned()),
        _ => None,
    };
    let mut line = row()
        .key(key.clone())
        .role("checkbox")
        .label(name.clone())
        .h(size::ROW)
        .px(space::S8)
        .mb(space::S4)
        .gap(space::S8)
        .items_center()
        .radius(radius::MD)
        .child(check)
        .child(
            text(name)
                .key(format!("{key}-name"))
                .font(type_::MONO)
                .color(if markable { t.text } else { t.text_muted })
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .children(meta.map(|m| {
            text(m)
                .key(format!("{key}-meta"))
                .font(type_::TAG)
                .color(t.text_muted)
                .min_w(0.0)
                .truncate()
        }));
    // O de mesmo nome de um projeto: o link liga o repositório a esse projeto.
    if let (Purpose::Create, Some(Taken::Name { project, name })) = (&n.purpose, &r.taken) {
        let (project, name, repo) = (*project, name.clone(), r.repo.clone());
        line = line.child(
            link(t, &format!("{key}-link"), tr.link_to(&name), busy).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    new_project::link_to(s, tx, project, name.clone(), repo.clone())
                },
            ),
        );
        return line;
    }
    if !markable || busy {
        return line.disabled(true);
    }
    let line = if i == n.selected {
        line.fill(t.tint_selected)
    } else {
        line.hover_fill(t.tint_hover)
    };
    let repo = r.repo.clone();
    line.on_press(move |s: &mut State| {
        if let Some(n) = &mut s.new_project {
            new_project::toggle(n, &repo);
        }
    })
}
