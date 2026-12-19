//! A barra lateral: marca, Chat, Notas sem projeto e os projetos com o número de abertas.
//! Só o que já funciona neste plano: a busca, "Novo projeto" e "Ajustes" voltam quando suas
//! telas existirem, e as linhas ainda não abrem nada (sem foco e sem fundo ao passar).

use rune::{El, TextCase, col, el, icon, row, text};

use super::parts::{link, spinner, strong};
use crate::health::HostHealth;
use crate::i18n::T;
use crate::icons;
use crate::state::{Chat, Screen, State};
use crate::theme::{Theme, size, space, type_};

/// `.nav-item`: linha de 32; a selecionada é só um fundo, sem barra e sem mudar o peso.
fn nav_item(
    t: &Theme,
    key: &str,
    ic: Option<&'static rune::Icon>,
    label: String,
    count: Option<usize>,
    selected: bool,
) -> El {
    let ink = if selected { t.text } else { t.text_muted };
    let mut item = row()
        .key(key)
        .h(size::ROW)
        .px(space::S8)
        .radius(crate::theme::radius::MD)
        .items_center()
        .gap(space::S8)
        .mb(size::NAV_GAP);
    if selected {
        item = item.fill(t.tint_selected);
    }
    if let Some(ic) = ic {
        item = item.child(icon(ic, size::ICON).color(ink));
    }
    item = item.child(
        text(label)
            .key(format!("{key}-label"))
            .font(type_::SMALL)
            .color(ink)
            .grow(1.0)
            .min_w(0.0)
            .truncate(),
    );
    // `.count` vazio quando não há abertas, como no board.
    if let Some(count) = count {
        let shown = if count > 0 {
            count.to_string()
        } else {
            String::new()
        };
        item = item.child(
            text(shown)
                .key(format!("{key}-count"))
                .font(type_::KBD)
                .color(t.text_muted)
                .w(size::COUNT)
                .align(rune::Align::End),
        );
    }
    item
}

/// `.nav-group`: 11/16, cinza; o da esquerda em caixa alta.
fn nav_group(t: &Theme, label: &'static str, upper: bool) -> El {
    let el = text(label).font(type_::GROUP).color(t.text_muted);
    if upper {
        el.text_case(TextCase::Uppercase).font(type_::GROUP_UPPER)
    } else {
        el
    }
}

pub(crate) fn view(t: &Theme, tr: &T, chat: &Chat) -> El {
    let logo = el()
        .size(size::BRAND, size::BRAND)
        .child(icon(&icons::BRAND, size::BRAND).color(t.text))
        .child(
            icon(&icons::BRAND_DOT, size::BRAND)
                .color(t.primary)
                .absolute(0.0, 0.0),
        );
    let brand = row()
        .key("brand")
        .items_center()
        .gap(space::S8)
        .px(space::S8)
        .pb(space::S16)
        .child(logo)
        .child(text(tr.brand()).font(strong(type_::BODY)).color(t.text));
    let head = row()
        .key("projects-head")
        .justify_between()
        .items_baseline()
        .pt(space::S16)
        .px(space::S8)
        .pb(space::S4)
        .child(nav_group(t, tr.projects(), true))
        .child(nav_group(t, tr.open_count(), false));
    let projects = col()
        .key("projects")
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .children(chat.projects.iter().map(|p| {
            nav_item(
                t,
                &format!("project-{}", p.id.0),
                None,
                p.name.clone(),
                Some(p.open),
                false,
            )
        }));
    col()
        .key("sidebar")
        .w(size::SIDEBAR)
        .h_full()
        .fill(t.fill_1)
        .border_sides([0.0, size::STROKE, 0.0, 0.0], t.divider)
        .px(space::S8)
        .py(space::S16)
        .child(brand)
        .child(nav_item(
            t,
            "nav-chat",
            Some(&icons::CHAT),
            tr.chat().into(),
            None,
            true,
        ))
        .child(nav_item(
            t,
            "nav-inbox",
            Some(&icons::INBOX),
            tr.inbox().into(),
            Some(chat.inbox_open),
            false,
        ))
        .child(head)
        .child(projects)
        .child(status(t, tr, chat))
}

/// `.sidebar .status`, no pé, abaixo de um traço: a leitura do GitHub. Vazia sem `gh` ou sem
/// repositório ligado.
fn status(t: &Theme, tr: &T, chat: &Chat) -> El {
    let foot = col().key("sidebar-status");
    let line = row()
        .h(size::STATUS)
        .px(space::S8)
        .gap(space::S8)
        .items_center();
    let words = |s: String| {
        text(s)
            .key("host-status")
            .font(type_::STATUS)
            .color(t.text_muted)
            .grow(1.0)
            .min_w(0.0)
            .truncate()
    };
    let line = match &chat.host {
        HostHealth::NoGh | HostHealth::NeverRead => return foot,
        HostHealth::Reading => line
            .child(spinner(t, "host-spin"))
            .child(words(tr.host_reading().into())),
        HostHealth::Read { at } => line.child(words(
            tr.host_read_ago((chat.wall - *at).num_minutes().max(0)),
        )),
        HostHealth::Failed { why, .. } => {
            let retry = link(t, "host-retry", tr.host_try().into());
            let retry = if chat.host_asked {
                retry.disabled(true)
            } else {
                retry.on_press(|s: &mut State| {
                    if let (Screen::Chat(c), Some(w)) = (&mut s.screen, &s.worker) {
                        crate::events::read_host(c, w);
                    }
                })
            };
            line.child(
                icon(&icons::WARN, size::ICON)
                    .color(t.danger_text)
                    .key("host-icon"),
            )
            .child(words(tr.host_failed(why)))
            .child(retry)
        }
    };
    // `.sidebar .rule`: o traço acima, com 8 de cada lado.
    foot.child(el().h(size::STROKE).fill(t.divider).my(space::S8))
        .child(line)
}

#[cfg(test)]
mod tests {
    use ibid_core::ports::HostError;

    use crate::health::HostHealth;
    use crate::sample::{Notes, SITE, board_01};
    use crate::testing::{chat_rt, click, el, text_of};

    #[test]
    fn the_sidebar_lists_projects_with_their_open_counts_and_the_inbox_count() {
        let notes = board_01();
        let chat = notes.chat();
        let rows: Vec<_> = chat
            .projects
            .iter()
            .map(|p| (p.id, p.name.clone(), p.open))
            .collect();
        let inbox = chat.inbox_open;
        let rt = chat_rt(chat);
        assert_eq!(text_of(&rt, "nav-chat"), "Chat");
        assert_eq!(text_of(&rt, "nav-inbox-label"), "Notas sem projeto");
        assert_eq!(text_of(&rt, "nav-inbox-count"), inbox.to_string());
        assert!(inbox > 0);
        let names: Vec<_> = rows.iter().map(|r| r.1.as_str()).collect();
        assert_eq!(names, ["api", "infra", "notas", SITE]);
        for (id, name, open) in rows {
            let k = format!("project-{}", id.0);
            assert_eq!(text_of(&rt, &format!("{k}-label")), name);
            let count = text_of(&rt, &format!("{k}-count"));
            assert_eq!(
                count,
                if open > 0 {
                    open.to_string()
                } else {
                    String::new()
                }
            );
            let row = el(&rt, &k);
            assert!(!row.focusable, "linhas ainda não abrem nada");
            assert_eq!(row.effective_fill, None, "sem fundo");
        }
        assert!(
            rt.find("sidebar-status").is_some(),
            "o lugar da linha de estado"
        );
        for k in ["find", "nav-new-project", "nav-settings"] {
            assert!(
                rt.find(k).is_none(),
                "«{k}» ainda não funciona e não aparece"
            );
        }
    }

    #[test]
    fn a_long_project_name_is_cut_and_does_not_widen_the_sidebar() {
        let notes = Notes::new();
        notes.project(SITE);
        notes.project("notas");
        let chat = notes.chat();
        let id = chat.projects.iter().find(|p| p.name == SITE).unwrap().id;
        let rt = chat_rt(chat);
        assert_eq!(rt.presented("sidebar").unwrap().0[2], 240.0);
        let k = format!("project-{}", id.0);
        let row = rt.presented(&k).unwrap().0;
        assert!(row[0] + row[2] <= 240.0 - 8.0 + 0.5, "{row:?}");
        assert!(el(&rt, &format!("{k}-label")).text_cut, "reticências");
    }

    #[test]
    fn nothing_but_the_tint_sits_on_the_left_edge_of_the_selected_item() {
        let rt = chat_rt(board_01().chat());
        let chat = el(&rt, "nav-chat");
        let [x, y, _, h] = chat.rect;
        let on_edge: Vec<_> = rt
            .elements()
            .into_iter()
            .filter(|e| e.path != chat.path && !chat.path.starts_with(&format!("{}/", e.path)))
            .filter(|e| {
                let [ex, ey, ew, eh] = e.rect;
                ex < x + 4.0 && ex + ew > x && ey < y + h && ey + eh > y
            })
            .map(|e| (e.path, e.rect))
            .collect();
        assert!(on_edge.is_empty(), "{on_edge:?}");
        assert_eq!(chat.border_color, None);
    }

    fn at(s: &str) -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    fn with_host(host: HostHealth) -> rune::Runtime<crate::state::State> {
        let mut chat = board_01().chat();
        chat.host = host;
        chat.wall = at("2026-12-18T17:20:00Z");
        chat_rt(chat)
    }

    #[test]
    fn the_status_line_reads_reading_then_read_minutes_ago_then_failed_with_try() {
        let rt = with_host(HostHealth::Reading);
        assert_eq!(text_of(&rt, "host-status"), "Lendo issues e PRs do GitHub");
        assert!(rt.find("host-spin").is_some());
        assert!(rt.find("host-retry").is_none());

        let rt = with_host(HostHealth::Read {
            at: at("2026-12-18T17:18:00Z"),
        });
        assert_eq!(text_of(&rt, "host-status"), "Issues e PRs lidos há 2 min");
        assert!(rt.find("host-spin").is_none());

        let rt = with_host(HostHealth::Failed {
            why: HostError::Offline,
            last: Some(at("2026-12-18T17:18:00Z")),
        });
        assert_eq!(text_of(&rt, "host-status"), "O GitHub não respondeu");
        assert!(rt.find("host-icon").is_some());
        let retry = el(&rt, "host-retry");
        assert_eq!(text_of(&rt, "host-retry"), "Tentar");
        assert_eq!(retry.role, "link");
        assert!(!retry.disabled);
        // A linha fica no pé da barra lateral.
        let side = el(&rt, "sidebar").rect;
        let line = el(&rt, "host-status").rect;
        assert!(
            line[1] > side[1] + side[3] - 64.0,
            "{line:?} no pé de {side:?}"
        );
    }

    #[test]
    fn without_gh_or_a_linked_repository_the_status_line_is_empty() {
        for h in [HostHealth::NoGh, HostHealth::NeverRead] {
            let rt = with_host(h);
            assert!(rt.find("host-status").is_none());
            assert!(rt.find("sidebar-status").is_some());
        }
    }

    #[test]
    fn try_asks_one_reading_and_is_off_until_it_ends() {
        let (worker, inbox) = crate::worker::Worker::idle();
        let mut chat = board_01().chat();
        chat.host = HostHealth::Failed {
            why: HostError::Timeout,
            last: None,
        };
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            // O primeiro quadro já leu; o próximo pedido é daqui a 15 minutos.
            host_at: Some(1.0e9),
            ..crate::testing::state(crate::state::Screen::Chat(Box::new(chat)))
        });
        click(&mut rt, "host-retry");
        click(&mut rt, "host-retry");
        let asked: Vec<_> = inbox
            .try_iter()
            .filter(|(_, j)| *j == crate::worker::Job::ReadHost)
            .collect();
        assert_eq!(asked.len(), 1, "um pedido só");
        assert!(el(&rt, "host-retry").disabled, "desligado enquanto lê");
        rt.update(|s, tx| {
            crate::events::apply(s, tx, crate::worker::Event::Host(HostHealth::Reading))
        });
        rt.frame(0.016);
        assert_eq!(text_of(&rt, "host-status"), "Lendo issues e PRs do GitHub");
        rt.update(|s, tx| {
            crate::events::apply(
                s,
                tx,
                crate::worker::Event::Host(HostHealth::Read {
                    at: at("2026-12-18T17:20:00Z"),
                }),
            )
        });
        rt.frame(0.016);
        assert_eq!(text_of(&rt, "host-status"), "Issues e PRs lidos agora");
    }

    #[test]
    fn after_a_failed_reading_try_works_again() {
        let (worker, inbox) = crate::worker::Worker::idle();
        let mut chat = board_01().chat();
        chat.host = HostHealth::Failed {
            why: HostError::Timeout,
            last: None,
        };
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            host_at: Some(1.0e9),
            ..crate::testing::state(crate::state::Screen::Chat(Box::new(chat)))
        });
        let reads =
            |inbox: &std::sync::mpsc::Receiver<(crate::worker::Seq, crate::worker::Job)>| {
                inbox
                    .try_iter()
                    .filter(|(_, j)| *j == crate::worker::Job::ReadHost)
                    .count()
            };
        click(&mut rt, "host-retry");
        assert_eq!(reads(&inbox), 1);
        rt.update(|s, tx| {
            crate::events::apply(
                s,
                tx,
                crate::worker::Event::Host(HostHealth::Failed {
                    why: HostError::Timeout,
                    last: None,
                }),
            )
        });
        rt.frame(0.016);
        assert!(!el(&rt, "host-retry").disabled, "a leitura acabou");
        click(&mut rt, "host-retry");
        assert_eq!(reads(&inbox), 1, "pediu de novo");
    }
}
