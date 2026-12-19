use ibid_ui::app::app;
use ibid_ui::i18n::lang_from_env;
use ibid_ui::state::{start, system_open_folder};

fn main() {
    // `ibid-ui` não tem opções próprias: qualquer `--…` é ferramenta do Rune (`--snap`, `--scene`,
    // `--size 720x480`…) e abre sem banco nem trabalhador. Só para as fotos, `--lang en` ou
    // `--lang pt` troca o idioma que viria do ambiente.
    let tooling = std::env::args().skip(1).any(|a| a.starts_with("--"));
    app(move |handle| {
        let mut s = start(
            tooling,
            Box::new(|k| std::env::var_os(k)),
            dirs::data_dir,
            system_open_folder,
            handle,
        );
        if let Some(v) = rune::extra_args()
            .windows(2)
            .find(|w| w[0] == "--lang")
            .map(|w| w[1].clone())
        {
            s.lang = lang_from_env(|k| (k == "LANG").then(|| v.clone()));
        }
        s
    })
    .run();
}
