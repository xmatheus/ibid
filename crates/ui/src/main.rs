use ibid_ui::app::app;
use ibid_ui::i18n::{T, lang_from_env};
use ibid_ui::state::{start, system_open_folder, system_open_url};

/// Como o programa abre.
#[derive(Debug, PartialEq)]
enum Mode {
    /// Sem argumentos: a janela, com o banco e o trabalhador.
    Window,
    /// `--snap`: uma foto de uma cena, sem janela, sem banco e sem trabalhador; `lang` troca o
    /// idioma que viria do ambiente.
    Snap { lang: Option<String> },
}

/// Os argumentos aceitos: nenhum (a janela) ou uma foto, `--snap <png>` com `--scene <nome>`,
/// `--theme light|dark`, `--scale <n>`, `--size <L>x<A>` e `--lang pt|en` (as ferramentas do
/// Rune que usamos, e a nossa `--lang`). Qualquer outra coisa é erro: um argumento errado nunca
/// abre a janela. O erro é o argumento que não deu.
fn check_args(args: &[String]) -> Result<Mode, String> {
    if args.is_empty() {
        return Ok(Mode::Window);
    }
    let mut snap = false;
    let mut lang = None;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let ok: fn(&str) -> bool = match flag.as_str() {
            "--snap" => |v| v.ends_with(".png"),
            "--scene" => |v| !v.is_empty(),
            "--theme" => |v| matches!(v, "light" | "dark"),
            "--scale" => |v| v.parse::<f32>().is_ok_and(|n| n.is_finite() && n > 0.0),
            "--size" => |v| {
                v.split_once('x').is_some_and(|(w, h)| {
                    [w, h]
                        .iter()
                        .all(|n| n.parse::<f32>().is_ok_and(|n| n.is_finite() && n > 0.0))
                })
            },
            "--lang" => |v| matches!(v, "pt" | "en"),
            _ => return Err(flag.clone()),
        };
        let value = it.next().ok_or_else(|| flag.clone())?;
        if value.starts_with('-') || !ok(value) {
            return Err(format!("{flag} {value}"));
        }
        match flag.as_str() {
            "--snap" => snap = true,
            "--lang" => lang = Some(value.clone()),
            _ => {}
        }
    }
    if snap {
        Ok(Mode::Snap { lang })
    } else {
        Err(args.join(" "))
    }
}

/// `check_args`, recusando `--snap` quando o Rune deste build não tira fotos (`snaps`).
fn snap_mode(args: &[String], snaps: bool) -> Result<Mode, String> {
    match check_args(args)? {
        Mode::Snap { .. } if !snaps => Err(args.join(" ")),
        mode => Ok(mode),
    }
}

/// O Rune tira fotos num build de depuração (`devtools`) ou com `tooling`, que `scenes` liga.
const SNAPS: bool = cfg!(any(debug_assertions, feature = "scenes"));

/// Os argumentos como texto; o primeiro que não é UTF-8 é o erro, como `check_args` diz.
fn utf8_args(args: impl Iterator<Item = std::ffi::OsString>) -> Result<Vec<String>, String> {
    args.map(|a| {
        a.into_string()
            .map_err(|a| a.to_string_lossy().into_owned())
    })
    .collect()
}

fn main() {
    let env = |k: &str| std::env::var(k).ok();
    let mode = match utf8_args(std::env::args_os().skip(1)).and_then(|a| snap_mode(&a, SNAPS)) {
        Ok(m) => m,
        Err(bad) => {
            eprintln!("{}", T(lang_from_env(env)).bad_args(&bad));
            std::process::exit(2);
        }
    };
    app(move |handle| {
        let tooling = mode != Mode::Window;
        // Com uma ferramenta (`--snap`), nada abre o navegador.
        let open_url: fn(&str) -> bool = if tooling { |_| false } else { system_open_url };
        let mut s = start(
            tooling,
            Box::new(|k| std::env::var_os(k)),
            dirs::data_dir,
            system_open_folder,
            open_url,
            handle,
        );
        if let Mode::Snap { lang: Some(v) } = &mode {
            s.lang = lang_from_env(|k| (k == "LANG").then(|| v.clone()));
        }
        s
    })
    .run();
}

#[cfg(test)]
mod tests {
    use super::{Mode, check_args, utf8_args};

    /// Um argumento que não é UTF-8 é recusado como qualquer outro, sem pânico: o erro mostra o
    /// argumento com � no lugar dos bytes que não deram.
    #[cfg(unix)]
    #[test]
    fn an_argument_that_is_not_utf8_is_refused_without_a_panic() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        let bad = OsString::from_vec(b"migra\xe7\xe3o.png".to_vec());
        let got = utf8_args(vec![OsString::from("--snap"), bad].into_iter());
        assert_eq!(got, Err("migra\u{FFFD}\u{FFFD}o.png".to_owned()));
        assert_eq!(
            utf8_args(vec![OsString::from("--snap"), OsString::from("ação.png")].into_iter()),
            Ok(vec!["--snap".to_owned(), "ação.png".to_owned()])
        );
    }

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    /// O Rune só tira fotos (`--snap`) num build de depuração ou com a feature `tooling`: sem ela,
    /// um `--snap` de release ignorava a foto e abria uma janela de verdade, que esperava para
    /// sempre. Com `scenes`, as fotos de release funcionam.
    #[test]
    fn the_scenes_feature_turns_on_the_snapshots_of_rune_in_release() {
        let toml = include_str!("../Cargo.toml");
        let line = toml
            .lines()
            .find(|l| l.trim_start().starts_with("scenes ="))
            .expect("a feature scenes");
        assert!(line.contains("\"rune/tooling\""), "{line}");
    }

    /// Sem as fotos do Rune compiladas, `--snap` é recusado: nunca abre a janela.
    #[test]
    fn a_snap_is_refused_where_rune_cannot_take_it() {
        assert_eq!(
            super::snap_mode(&args("--snap a.png --scene padrao"), false),
            Err("--snap a.png --scene padrao".to_owned())
        );
        assert!(super::snap_mode(&args("--snap a.png --scene padrao"), true).is_ok());
        assert_eq!(super::snap_mode(&[], false), Ok(Mode::Window));
    }

    #[test]
    fn no_arguments_open_the_window() {
        assert_eq!(check_args(&[]), Ok(Mode::Window));
    }

    #[test]
    fn a_snap_with_every_known_flag_is_accepted() {
        assert_eq!(
            check_args(&args(
                "--snap /tmp/ação.png --scene padrao --theme dark --scale 1 --size 720x480 --lang en"
            )),
            Ok(Mode::Snap {
                lang: Some("en".into())
            })
        );
        assert_eq!(
            check_args(&args("--snap a.png --scene vazio")),
            Ok(Mode::Snap { lang: None })
        );
    }

    #[test]
    fn anything_else_is_refused() {
        for bad in [
            "snap",
            "-snap a.png",
            "--snapp a.png",
            "--snap",
            "--snap a.png --scene",
            "--snap a.png --lang fr",
            "--snap a.png --theme azul",
            "--snap a.png --scale 0",
            "--snap a.png --size 720",
            "--snap a.png --size 720x",
            "--snap a.png --scene --theme dark",
            "--snap a.png extra",
            "--snap migração.txt",
            "--scene padrao",
            "--lang en",
            "--theme dark",
        ] {
            assert!(
                check_args(&args(bad)).is_err(),
                "«{bad}» devia ser recusado"
            );
        }
    }
}
