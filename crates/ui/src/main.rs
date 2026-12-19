use ibid_ui::app::app;
use ibid_ui::state::{start, system_open_folder};

fn main() {
    // `ibid-ui` não tem opções próprias: qualquer `--…` é ferramenta do Rune (`--snap`, `--scene`…).
    let tooling = std::env::args().skip(1).any(|a| a.starts_with("--"));
    app(move |handle| {
        start(
            tooling,
            Box::new(|k| std::env::var_os(k)),
            dirs::data_dir,
            system_open_folder,
            handle,
        )
    })
    .run();
}
