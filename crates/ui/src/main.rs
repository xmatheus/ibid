use ibid_ui::app::app;
use ibid_ui::i18n::lang_from_env;
use ibid_ui::state::{State, open_screen, system_open_folder};

fn main() {
    app(|handle| {
        let lang = lang_from_env(|k| std::env::var(k).ok());
        let mut db = None;
        let screen = open_screen(&mut db);
        State {
            screen,
            lang,
            db,
            open_folder: system_open_folder,
            handle,
        }
    })
    .run();
}
