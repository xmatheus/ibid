//! Ajustes › Modelo: o programa que organiza (um por linha, achado ou não), o modelo e, quando
//! quem organiza não está pronto, por quê e o que fazer.

use ibid_providers::{Installed, ProviderKind};
use rune::{El, col, el, icon, row, text};

use super::super::parts::{Button, Tag, command_copy, error_row, spinner, tag, with_commands};
use super::{line, section};
use crate::health::ProviderHealth;
use crate::i18n::T;
use crate::icons;
use crate::screens::settings::{MenuFrom, choose_provider, detect};
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};

/// `failed`: a leitura dos ajustes não deu (a tela diz em cima, com «Tentar de novo»).
pub(super) fn view(s: &State, failed: bool, t: &Theme, tr: &T) -> El {
    let set = &s.settings;
    let saved = set.data.as_ref().and_then(|d| d.provider.as_deref());
    let mut sec = section(
        t,
        "settings-model",
        tr.section_model(),
        tr.model_intro(),
        true,
    );
    // Sem os ajustes lidos, a lista não diria qual está guardado: espera por eles (a não ser que
    // a leitura não tenha dado, e então a tela diz em cima).
    let reading = set.data.is_none() && !failed;
    match (&set.installed, reading) {
        (None, _) | (Some(_), true) => {
            // O programa e o modelo guardados, como estão guardados, enquanto procura.
            let chosen = set.data.as_ref().and_then(|d| {
                let p = d.provider.as_deref()?;
                Some(format!(
                    "{}{}{}",
                    tr.program_name(p),
                    tr.meta_sep(),
                    tr.model_name(d.model_now())
                ))
            });
            let says = if set.installed.is_none() {
                tr.looking_programs()
            } else {
                tr.reading_saved()
            };
            sec = sec.child(
                row()
                    .key("programs-wait")
                    .min_h(size::ROW)
                    .gaps(space::S4, space::S16)
                    .items_center()
                    .flex_wrap()
                    .children(chosen.map(|c| {
                        text(c)
                            .key("programs-saved")
                            .font(type_::BODY)
                            .color(t.text)
                    }))
                    .child(
                        row()
                            .key("programs-looking")
                            .gap(space::S8)
                            .items_center()
                            .child(spinner(t, "programs-spin"))
                            .child(text(says).font(type_::SMALL).color(t.text_muted)),
                    ),
            );
        }
        (Some(list), false) => {
            let rows = list.iter().map(|i| program(t, tr, i, saved));
            sec = sec.child(
                col()
                    .key("programs")
                    .role("radiogroup")
                    .label(tr.section_model())
                    .focus_group()
                    .children(rows),
            );
            if !list.iter().any(|i| i.found && i.usable) {
                sec = sec.child(
                    row()
                        .key("programs-none")
                        .mt(space::S8)
                        .gap(space::S8)
                        .items_center()
                        .flex_wrap()
                        .child(tag(
                            t,
                            Tag::Warn,
                            "programs-none-tag",
                            tr.none_installed().into(),
                        ))
                        .child(
                            text(tr.none_installed_body())
                                .font(type_::SMALL)
                                .color(t.text_muted)
                                .min_w(0.0)
                                .shrink()
                                .wrap(),
                        ),
                );
            }
        }
    }
    // A linha «Modelo»: o botão abre o menu dos modelos do programa guardado. Só com os
    // ajustes lidos e a lista à vista: antes, a linha de espera já diz o que está guardado.
    if let (Some(data), Some(_)) = (&set.data, &set.installed) {
        let open = set.model_menu == Some(MenuFrom::Settings);
        let name = tr.model_name(data.model_now());
        let button = Button::new("settings-model-button", name)
            .trailing(&icons::CHEVRON_DOWN)
            .pressed(open)
            .disabled(saved.is_none())
            .on_press(|s: &mut State| crate::screens::settings::toggle_menu(s, MenuFrom::Settings))
            .el(t);
        sec = sec.child(
            line(t, "settings-model-line", Some(tr.section_model()))
                .mt(space::S8)
                .child(button)
                .child(
                    text(tr.model_applies())
                        .key("settings-model-applies")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .min_w(0.0)
                        .shrink()
                        .wrap(),
                ),
        );
    }
    if set.failed.is_some() {
        sec = sec.child(
            error_row(
                t,
                "settings-model-failed",
                tr.setting_not_saved(),
                text(tr.create_no_answer())
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                None,
            )
            .key("settings-model-failed-row"),
        );
    }
    if let Some(h) = health(s, t, tr) {
        sec = sec.child(h);
    }
    // A primeira procura já diz na linha de espera; «Procurar de novo» só depois dela.
    if set.installed.is_none() {
        return sec;
    }
    sec.child(
        row().mt(space::S8).child(
            Button::new("look-again", tr.look_again())
                .loading(set.looking)
                .on_press(detect)
                .el(t),
        ),
    )
}

/// Uma linha por programa (`.item`): o botão de opção, o nome e, em cinza, se está instalado.
/// Só pode ser escolhido o que foi achado e pode ser usado.
fn program(t: &Theme, tr: &T, i: &Installed, saved: Option<&str>) -> El {
    let name = i.kind.name();
    let on = saved == Some(name);
    let usable = i.usable && i.found;
    let key = format!("program-{name}");
    let product = tr.program_name(name).to_owned();
    // `.check.radio`: 16, redondo; ligado, a bolinha no meio.
    let mut dot = row()
        .key(format!("{key}-radio"))
        .w(size::ICON)
        .h(size::ICON)
        .mt(space::S4)
        .radius(radius::FULL)
        .center();
    dot = match (on, usable) {
        (true, _) => dot
            .fill(t.primary)
            .child(el().w(6.0).h(6.0).radius(radius::FULL).fill(t.on_primary)),
        (false, true) => dot.fill(t.surface).border(size::STROKE, t.border_hover),
        (false, false) => dot.fill(t.fill_2).border(size::STROKE, t.divider),
    };
    let ink = if usable { t.text } else { t.text_muted };
    let mut tx = col().grow(1.0).min_w(0.0).child(
        text(product.clone())
            .key(format!("{key}-name"))
            .font(type_::BODY)
            .color(ink),
    );
    if !i.usable {
        tx = tx.child(
            text(tr.not_used())
                .key(format!("{key}-why"))
                .font(type_::SMALL)
                .color(t.text_muted)
                .mb(space::S4)
                .wrap(),
        );
    }
    let meta = if i.found {
        tr.installed_v(i.version.as_deref())
    } else {
        tr.not_installed().to_owned()
    };
    let item = row()
        .key(key.clone())
        .role("radio")
        .label(product)
        .checked(on)
        // `.item { margin: 0 -8px }`: o botão de opção alinhado ao título.
        .mx(-space::S8)
        .min_h(size::ROW)
        .px(space::S8)
        .py(space::S4)
        .radius(radius::MD)
        .gap(space::S8)
        .items_start()
        .child(dot)
        .child(tx)
        .child(
            text(meta)
                .key(format!("{key}-meta"))
                .font(type_::SMALL)
                .color(t.text_muted)
                .max_w(size::CONTENT * 0.4)
                .truncate(),
        );
    if !usable {
        return item.disabled(true);
    }
    let kind_name = name;
    item.focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, 0.0, t.focus)
        .hover_fill(t.tint_hover)
        .on_press(move |s: &mut State| choose_provider(s, kind_name))
}

/// Quem organiza não está pronto: a frase da faixa e, quando se sabe, o que fazer. Os comandos
/// que rodam fora do ibid (o login do Claude Code) ficam num bloco para copiar.
fn health(s: &State, t: &Theme, tr: &T) -> Option<El> {
    let h = &s.chat.shell.health;
    let provider = s.chat.shell.provider.as_deref().or(s
        .settings
        .data
        .as_ref()
        .and_then(|d| d.provider.as_deref()));
    let small = |key: &str, sentence: String| {
        text(sentence)
            .key(key)
            .font(type_::SMALL)
            .color(t.text_muted)
            .wrap()
    };
    let copied = s.copied.as_ref();
    let body = match h {
        ProviderHealth::Ready => return None,
        // A lista de programas acima resolve: só a frase.
        ProviderHealth::NotConfigured => col().child(small(
            "model-health-text",
            tr.banner_not_configured().into(),
        )),
        ProviderHealth::Missing { provider } => col()
            .gap(space::S4)
            .child(small("model-health-text", tr.banner_missing(provider)))
            .child(small("model-health-hint", tr.missing_hint(provider))),
        ProviderHealth::LoggedOut { .. } => {
            let mut c = col()
                .gap(space::S8)
                .child(small("model-health-text", tr.banner_logged_out(provider)));
            // Como a CLI diz: `claude` e, dentro dele, `/login`. Só o do Claude Code é conhecido.
            if provider == Some(ProviderKind::Claude.name()) {
                c = c
                    .child(
                        with_commands(tr.login_steps())
                            .key("model-health-hint")
                            .font(type_::SMALL)
                            .color(t.text_muted)
                            .wrap(),
                    )
                    .child(command_copy(t, tr, copied, "login-program", "claude"))
                    .child(command_copy(t, tr, copied, "login-inside", "/login"));
            }
            c
        }
        ProviderHealth::Offline { .. } => {
            col().child(small("model-health-text", tr.banner_offline().into()))
        }
        ProviderHealth::NoAnswer { .. } => {
            col().child(small("model-health-text", tr.banner_no_answer().into()))
        }
    };
    let (ic, ink) = match h {
        ProviderHealth::Offline { .. } | ProviderHealth::NoAnswer { .. } => {
            (&icons::OFFLINE, t.text_muted)
        }
        _ => (&icons::WARN, t.warn_text),
    };
    Some(
        row()
            .key("model-health")
            .mt(space::S8)
            .gap(space::S8)
            .items_start()
            // O ícone no meio da primeira linha (20) da frase.
            .child(
                row()
                    .h(type_::SMALL.line_height)
                    .items_center()
                    .child(icon(ic, size::ICON).color(ink)),
            )
            .child(body.grow(1.0).min_w(0.0)),
    )
}
