use ibid_ui::app::app;
use ibid_ui::i18n::{T, lang_from_env};
use ibid_ui::state::{start, system_open_folder, system_open_url};

/// How the program opens.
#[derive(Debug, PartialEq)]
enum Mode {
    /// No arguments: the window, with the database and the worker.
    Window,
    /// `--snap`: a picture of a scene, without a window, a database or a worker; `lang` overrides
    /// the language that would come from the environment.
    Snap { lang: Option<String> },
}

/// The accepted arguments: none (the window) or a picture, `--snap <png>` with `--scene <name>`,
/// `--theme light|dark`, `--scale <n>`, `--size <W>x<H>` and `--lang pt|en` (the Rune tools we use,
/// and our `--lang`). Anything else is an error: a wrong argument never opens the window. The error
/// is the argument that failed.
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

/// `check_args`, refusing `--snap` in a build without the `scenes` feature (`snaps`).
fn snap_mode(args: &[String], snaps: bool) -> Result<Mode, String> {
    match check_args(args)? {
        Mode::Snap { .. } if !snaps => Err(args.join(" ")),
        mode => Ok(mode),
    }
}

/// Pictures are a tool of the `scenes` build only: the shipped program takes no argument at all.
const SNAPS: bool = cfg!(feature = "scenes");

/// The arguments as text; the first one that is not UTF-8 is the error, as `check_args` says.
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
    // The window carries the icon itself (Wayland `xdg-toplevel-icon-v1`, X11 `_NET_WM_ICON`);
    // a compositor without that protocol needs a desktop entry, which ibid does not install.
    if let Err(e) = rune::set_app_icon(include_bytes!("../assets/app-icon.png").as_slice()) {
        eprintln!("ibid: {e}");
    }
    app(move |handle| {
        let tooling = mode != Mode::Window;
        // With a tool (`--snap`), nothing opens the browser.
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

    /// An argument that is not UTF-8 is refused like any other, without a panic: the error shows
    /// the argument with � in place of the bytes that failed.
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

    /// Rune only takes pictures (`--snap`) in a debug build or with the `tooling` feature: without
    /// it, a release `--snap` ignored the picture and opened a real window, which waited forever.
    /// With `scenes`, release pictures work.
    #[test]
    fn the_scenes_feature_turns_on_the_snapshots_of_rune_in_release() {
        let toml = include_str!("../Cargo.toml");
        let line = toml
            .lines()
            .find(|l| l.trim_start().starts_with("scenes ="))
            .expect("the scenes feature");
        assert!(line.contains("\"rune/tooling\""), "{line}");
    }

    /// Without Rune's pictures compiled in, `--snap` is refused: it never opens the window.
    #[test]
    fn a_snap_is_refused_where_rune_cannot_take_it() {
        assert_eq!(
            super::snap_mode(&args("--snap a.png --scene padrao"), false),
            Err("--snap a.png --scene padrao".to_owned())
        );
        assert!(super::snap_mode(&args("--snap a.png --scene padrao"), true).is_ok());
        assert_eq!(super::snap_mode(&[], false), Ok(Mode::Window));
    }

    /// The shipped program (built without `scenes`) takes no argument at all: the picture tools
    /// exist only with the feature.
    #[cfg(not(feature = "scenes"))]
    #[test]
    fn without_the_scenes_feature_any_argument_is_refused() {
        assert_eq!(
            super::snap_mode(&args("--snap a.png --scene padrao"), super::SNAPS),
            Err("--snap a.png --scene padrao".to_owned())
        );
        assert_eq!(super::snap_mode(&[], super::SNAPS), Ok(Mode::Window));
    }

    #[cfg(feature = "scenes")]
    #[test]
    fn with_the_scenes_feature_the_documented_snap_is_accepted() {
        assert!(
            super::snap_mode(
                &args(
                    "--snap a.png --scene padrao --theme dark --scale 1 --size 720x480 --lang en"
                ),
                super::SNAPS
            )
            .is_ok()
        );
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
            assert!(check_args(&args(bad)).is_err(), "«{bad}» should be refused");
        }
    }
}
