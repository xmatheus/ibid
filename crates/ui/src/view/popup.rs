//! A lista de `#` e `@` (board 07): flutua acima do cursor, as setas escolhem, Enter ou Tab
//! marcam, Escape fecha até a consulta mudar.

use ibid_core::fold::fold;
use ibid_core::host::{HostItemKind, RepoRef};
use ibid_core::mentions::{Offer, Offers};
use ibid_core::ports::StoreError;
use ibid_core::usecases::NameError;
use rune::{Align, El, Key, KeyEvent, ScrollSpec, Side, TextCase, Tx, col, icon, row, text};

use super::composer::{note_of, tagged_projects, with_field};
use crate::compose_text::trigger;
use crate::health::HostHealth;
use crate::i18n::T;
use crate::icons;
use crate::state::{Chat, PopupState, SendError, State};
use crate::theme::{Theme, radius, shadow, size, space, type_};
use crate::worker::{Job, Worker};

/// As opções na ordem em que aparecem: projetos, issues, PRs, pessoas e, no fim, criar.
pub(crate) fn rows(o: &Offers) -> Vec<&Offer> {
    o.projects
        .iter()
        .chain(&o.issues)
        .chain(&o.pulls)
        .chain(&o.people)
        .chain(&o.create)
        .collect()
}

/// A lista à mostra: aberta para o `#` ou `@` onde o cursor está agora, sem Escape nesta
/// consulta e com algo a oferecer.
pub(crate) fn shown(chat: &Chat) -> Option<&PopupState> {
    let p = chat.composer.popup.as_ref()?;
    let f = &chat.composer.field;
    let ranges: Vec<_> = f.pills().map(|(r, _)| r).collect();
    let now = (f.focused && f.anchor == f.focus)
        .then(|| trigger(&f.text, f.focus, &ranges))
        .flatten()?;
    (now == p.at && p.closed_at.as_ref() != Some(&p.at.query) && !rows(&p.offers).is_empty())
        .then_some(p)
}

/// A caixa da nota do GitHub embaixo da lista de `#`.
const NOTE: &str = "popup-host-notes";

/// A leitura do GitHub tem uma nota para a lista de `#`.
/// O teto da nota do GitHub na lista: três linhas da lista.
const NOTE_MAX: f32 = 3.0 * size::ROW;

/// A nota do GitHub está na lista e passa do teto: Page Up e Page Down a rolam.
pub(crate) fn note_scrolls(c: &Chat) -> bool {
    host_note(&c.shell.host) && c.composer.popup_note_h > NOTE_MAX + 0.5
}

fn host_note(h: &HostHealth) -> bool {
    !matches!(
        h,
        HostHealth::NotYet | HostHealth::Reading | HostHealth::Read { .. }
    )
}

/// As teclas do campo com a lista à mostra; sem ela, seguem para o campo.
pub(crate) fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    with_field(s, |c, w| {
        let Some(p) = shown(c) else {
            return false;
        };
        let n = rows(&p.offers).len();
        let selected = p.selected.min(n - 1);
        let next = match &ev.key {
            Key::Down => (selected + 1) % n,
            Key::Up => (selected + n - 1) % n,
            Key::Escape => {
                if let Some(p) = &mut c.composer.popup {
                    p.closed_at = Some(p.at.query.clone());
                }
                return true;
            }
            Key::Enter | Key::Tab if !ev.mods.shift => {
                pick(c, w, selected);
                return true;
            }
            Key::PageDown | Key::PageUp if p.at.sigil == '#' && note_scrolls(c) => {
                tx.scroll_page(NOTE, if ev.key == Key::PageDown { 1 } else { -1 });
                return true;
            }
            _ => return false,
        };
        if let Some(p) = &mut c.composer.popup {
            p.selected = next;
        }
        tx.scroll_into_view(format!("opt-{next}"));
        true
    })
    .unwrap_or(false)
}

/// Marca a opção `i`: troca o `#consulta` pela marcação, seguida de um espaço. "Criar" pede ao
/// trabalhador e marca quando ele contar que criou (`created`); se não deu, nada muda no campo e
/// o erro aparece no lugar da dica.
pub(crate) fn pick(c: &mut Chat, w: Option<&Worker>, i: usize) {
    let Some(p) = c.composer.popup.clone() else {
        return;
    };
    let Some(offer) = rows(&p.offers).get(i).map(|o| (*o).clone()) else {
        return;
    };
    let label = match offer {
        Offer::Project { name, .. } => format!("#{name}"),
        Offer::Person { name } => format!("@{name}"),
        Offer::Item(item) => item.at.to_string(),
        Offer::CreateProject(_) | Offer::CreatePerson(_) => {
            let (project, name) = match offer {
                Offer::CreateProject(n) => (true, n),
                Offer::CreatePerson(n) => (false, n),
                _ => return,
            };
            let job = if project {
                Job::CreateProject(name)
            } else {
                Job::CreatePerson(name)
            };
            match w.map(|w| w.send(job)) {
                Some(Ok(_)) => {}
                _ => {
                    let gone = NameError::Store(StoreError::Backend("sem arquivo".into()));
                    c.composer.send_error = Some(if project {
                        SendError::Project(gone)
                    } else {
                        SendError::Person(gone)
                    });
                }
            }
            return;
        }
    };
    mark(c, &p, &label);
}

/// Troca o `#consulta` de `p` pela marcação `label` e um espaço; a lista fecha.
fn mark(c: &mut Chat, p: &PopupState, label: &str) {
    let caret = c.composer.field.focus;
    c.composer.field.undo_group(|e| {
        e.replace_with_pill(p.at.start..caret, label.to_owned(), label);
        e.insert(" ");
    });
    c.composer.popup = None;
}

/// O trabalhador criou o projeto ou a pessoa de "Criar": marca no campo, se a lista ainda está
/// nessa consulta. Se a pessoa já escreveu outra coisa, o nome fica para a próxima lista.
pub(crate) fn created(c: &mut Chat, offer: &Offer) {
    c.composer.send_error = None;
    let Some(p) = shown(c).cloned() else {
        return;
    };
    if p.offers.create.as_ref() != Some(offer) {
        return;
    }
    let label = match offer {
        Offer::CreateProject(name) => format!("#{name}"),
        Offer::CreatePerson(name) => format!("@{name}"),
        _ => return,
    };
    mark(c, &p, &label);
}

/// `.popup.is-floating`: 320 de largura, acima do cursor, a lista rolando depois de 272.
/// `at`: onde a lista se apoia, no x do cursor e na borda de cima do campo.
/// `copied`: o bloco de comando copiado agora (`Settings::copied`).
pub(crate) fn view(
    chat: &Chat,
    p: &PopupState,
    (t, tr, copied): (&Theme, &T, Option<&str>),
    at: [f32; 4],
) -> El {
    let all = rows(&p.offers);
    let selected = p.selected.min(all.len().saturating_sub(1));
    let o = &p.offers;
    let mut list = col()
        .key("popup-list")
        .role("listbox")
        .label(tr.popup_list())
        .w_full()
        // Três linhas sempre; a nota do GitHub encolhe antes.
        .min_h((3.0 * size::ROW).min(size::ROW * all.len() as f32))
        .shrink()
        .max_h(size::POPUP_LIST)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(space::S32);
    let mut i = 0;
    let mut add = |list: El, el: El| {
        let el = el
            .key(format!("opt-{i}"))
            .role("option")
            .a11y_selected(i == selected);
        let el = if i == selected {
            el.fill(t.tint_selected)
        } else {
            el.hover_fill(t.tint_hover)
        };
        let at = i;
        i += 1;
        list.child(el.on_press(move |s: &mut State| {
            with_field(s, |c, w| pick(c, w, at));
        }))
    };
    if !o.projects.is_empty() {
        list = list.child(section(t, "popup-projects", tr.projects(), None));
        for offer in &o.projects {
            if let Offer::Project {
                name,
                open,
                from_host,
            } = offer
            {
                let ic = if *from_host {
                    &icons::BOOK
                } else {
                    &icons::FOLDER
                };
                let meta = (*open > 0).then(|| tr.open_items(*open));
                list = add(list, option(t, ic, t.text_muted, name, meta, false));
            }
        }
    }
    let tagged = tagged_here(chat);
    for (items, kind) in [
        (&o.issues, HostItemKind::Issue),
        (&o.pulls, HostItemKind::PullRequest),
    ] {
        if items.is_empty() {
            continue;
        }
        let (key, title, ic) = match kind {
            HostItemKind::Issue => ("popup-issues", tr.issues_in(), &icons::ISSUE),
            HostItemKind::PullRequest => ("popup-pulls", tr.pulls_in(), &icons::PULL),
        };
        list = list.child(section(
            t,
            key,
            title,
            Some(place(&tagged, &chat.composer.source.linked, items, tr)),
        ));
        let one_repo = items.windows(2).all(|w| repo_of(&w[0]) == repo_of(&w[1]));
        for offer in items {
            if let Offer::Item(item) = offer {
                let num = if one_repo {
                    format!("#{}", item.at.number)
                } else {
                    item.at.to_string()
                };
                list = add(list, option(t, ic, t.success, &item.title, Some(num), true));
            }
        }
    }
    for offer in &o.people {
        if let Offer::Person { name } = offer {
            list = add(
                list,
                option(t, &icons::PERSON, t.text_muted, name, None, false),
            );
        }
    }
    let mut body = col();
    let create = match &o.create {
        Some(Offer::CreatePerson(q)) => Some((tr.create_person(q), tr.no_match_at(q))),
        Some(Offer::CreateProject(q)) => Some((tr.create_project(q), tr.no_match_hash(q))),
        _ => None,
    };
    if let Some((label, none)) = create {
        // Nada mais casa: a frase diz isso acima de "Criar".
        if all.len() == 1 {
            body = body.child(
                text(none)
                    .key("popup-note")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap()
                    .padding(space::S8),
            );
        }
        let meta = Some(tr.enter().to_owned());
        list = add(
            list,
            option(t, &icons::PLUS, t.text_muted, &label, meta, false),
        );
    }
    let mut list_and_note = body.min_h(0.0).shrink().child(list);
    // Board 07, "# com o GitHub fora do ar": as issues e PRs do cache são de antes.
    // Sem `gh` ou sem repositório ligado, a seção de issues diz por que está vazia.
    let note = match &chat.shell.host {
        _ if p.at.sigil != '#' => None,
        HostHealth::Failed { failed, last, .. } => {
            let today = chat
                .shell
                .wall
                .max(chat.shell.now)
                .with_timezone(&chat.shell.tz)
                .date_naive();
            let when =
                last.map(|l| tr.read_at(l.with_timezone(&chat.shell.tz).naive_local(), today));
            Some(tr.host_note(failed, when))
        }
        HostHealth::NoGh => Some(tr.no_gh_items().to_owned()),
        HostHealth::NoRepos => Some(tr.no_repos_items().to_owned()),
        HostHealth::NotRead => Some(tr.host_broke().to_owned()),
        HostHealth::NotYet | HostHealth::Reading | HostHealth::Read { .. } => None,
    };
    if let Some(note) = note {
        // Todas as frases (a barra lateral mostra só a primeira), até três linhas da lista; o
        // resto rola, com a roda ou com Page Up e Page Down no campo, que guarda o foco.
        list_and_note = list_and_note.child(
            col()
                .key(NOTE)
                .max_h(NOTE_MAX)
                .min_h(0.0)
                .shrink()
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(space::S16)
                .child(
                    super::parts::with_commands(&note)
                        .key("popup-host-note")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .wrap()
                        .padding(space::S8)
                        .on_layout(|s: &mut State, r: [f32; 4]| {
                            if let (true, c) = (s.screen.live(), &mut s.chat) {
                                c.composer.popup_note_h = r[3];
                            }
                        }),
                )
                // Os comandos que rodam fora do ibid, cada um num bloco para copiar.
                .children(
                    super::parts::command_copies(t, tr, copied, "popup-host-cmd", &note)
                        .into_iter()
                        .map(|c| c.mx(space::S8).mb(space::S8)),
                ),
        );
    }
    col()
        .key("popup")
        // Clicar numa opção não tira o foco do campo: a marcação entra e a escrita continua.
        .preserve_focus_on_press(true)
        // Um aperto no título de uma seção ou na borda não passa para o fluxo atrás da lista.
        .on_press(|_: &mut State| {})
        .w(size::POPUP)
        .padding(space::S4)
        .radius(radius::LG)
        .fill(t.surface)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::STRONG_Y, shadow::STRONG_BLUR, t.shadow_strong)
        // Sem lugar acima, a lista encolhe e rola; nunca vira para baixo, sobre o campo.
        .anchored_rect_fit(at, Side::Top, Align::Start, space::S4)
        .anchored_flip(false)
        .child(list_and_note)
}

fn repo_of(o: &Offer) -> Option<&RepoRef> {
    match o {
        Offer::Item(i) => Some(&i.at.repo),
        _ => None,
    }
}

/// Os projetos marcados no campo que existem, com o nome como está gravado.
fn tagged_here(chat: &Chat) -> Vec<String> {
    tagged_projects(&note_of(chat))
        .into_iter()
        .filter_map(|n| {
            chat.composer
                .source
                .projects
                .iter()
                .find(|(p, ..)| fold(p) == fold(&n))
                .map(|(p, ..)| p.clone())
        })
        .collect()
}

/// De onde vêm as issues e os PRs: os projetos marcados que existem; sem nenhum, para cada
/// repositório dos itens listados, o projeto dele quando é um só, senão o próprio repositório.
fn place(tagged: &[String], linked: &[(RepoRef, String)], items: &[Offer], tr: &T) -> String {
    let mut names: Vec<String> = tagged.to_vec();
    if names.is_empty() {
        for r in items.iter().filter_map(repo_of) {
            let owners: Vec<&String> = linked
                .iter()
                .filter(|(l, _)| l == r)
                .map(|(_, p)| p)
                .collect();
            let name = match owners.as_slice() {
                [one] => (*one).clone(),
                _ => r.to_string(),
            };
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names.join(tr.list_sep())
}

/// `.popup .sec`: 11/16, caixa alta, cinza; o nome que vem depois (`place`) fica como está
/// gravado (`acme/site`, não `ACME/SITE`).
fn section(t: &Theme, key: &str, label: &'static str, place: Option<String>) -> El {
    let head = row()
        .key(key)
        .px(space::S8)
        .pt(space::S8)
        .pb(space::S4)
        .gap(space::S4)
        .child(
            text(label)
                .key(format!("{key}-label"))
                .text_case(TextCase::Uppercase)
                .font(type_::GROUP_UPPER)
                .color(t.text_muted),
        );
    match place {
        Some(place) => head.child(
            text(place)
                .key(format!("{key}-place"))
                .font(type_::GROUP)
                .color(t.text_muted)
                .min_w(0.0)
                .truncate(),
        ),
        None => head,
    }
}

/// `.popup .opt`: o ícone, o nome cortado com "…" e, à direita, o número ou a contagem.
fn option(
    t: &Theme,
    ic: &'static rune::Icon,
    ink: rune::Color,
    label: &str,
    meta: Option<String>,
    mono: bool,
) -> El {
    let mut r = row()
        .h(size::ROW)
        .px(space::S8)
        .mb(size::NAV_GAP)
        .radius(radius::MD)
        .items_center()
        .gap(space::S8)
        .child(icon(ic, size::ICON).color(ink))
        .child(
            text(label.to_owned())
                .font(type_::SMALL)
                .color(t.text)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    if let Some(meta) = meta {
        r = r.child(
            text(meta)
                .font(if mono { type_::NUM } else { type_::TAG })
                .color(t.text_muted),
        );
    }
    r
}
