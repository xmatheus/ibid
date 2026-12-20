//! The text of the settings, the model menu in the field, the first run and the command block to
//! copy.

use super::{Lang, T, provider_name};

strings! {
    settings: "Configurações", "Settings";
    open_settings: "Abrir configurações", "Open settings";
    section_model: "Modelo", "Model";
    section_guidance: "Instruções", "Instructions";
    section_github: "GitHub", "GitHub";
    section_data: "Dados", "Data";
    section_appearance: "Aparência", "Appearance";
    appearance_intro: "Como a janela mostra o que você abre.", "How the window shows what you open.";
    item_opening_label: "Abrir um item", "Open an item";
    opening_beside: "Ao lado", "Beside";
    opening_page: "Em página", "As a page";
    item_opening_applies: "Vale para o próximo item que você abrir.", "Applies to the next item you open.";
    items_open_beside: "Os itens abrem ao lado", "Items open beside";
    items_open_as_page: "Os itens abrem em página", "Items open as a page";
    content_width: "Largura do conteúdo", "Content width";
    content_width_how:
        "Arraste uma das bordas da coluna do conteúdo para mudar.",
        "Drag either edge of the content column to change it.";
    model_intro:
        "O programa que organiza as notas. Ele recebe cada nota com as ferramentas desligadas e só devolve texto.",
        "The program that organizes the notes. It receives each note with its tools turned off and only returns text.";
    not_installed: "não instalado", "not installed";
    not_used:
        "ainda sem suporte no ibid",
        "not supported by ibid yet";
    looking_programs: "Procurando os programas instalados", "Looking for the installed programs";
    current: "atual", "current";
    model_applies:
        "Vale a partir da próxima nota; também muda no campo de escrever.",
        "Applies from the next note on; also changes in the writing field.";
    none_installed: "Nenhum instalado", "None installed";
    logged_out_tag: "Deslogado", "Logged out";
    none_installed_body:
        "As notas são salvas, mas só são organizadas depois que o Claude Code for instalado.",
        "Notes are saved, not organized, until Claude Code is installed.";
    look_again: "Procurar de novo", "Look again";
    reading_saved: "Carregando…", "Loading…";
    login_steps:
        "O ibid não faz o login por você. Num terminal, rode `claude` e, dentro dele, `/login`.",
        "ibid cannot log in for you. In a terminal, run `claude` and, inside it, `/login`.";
    guidance_intro:
        "Um texto seu que vai junto com cada nota, para guiar como o ibid organiza. Vale para todos os projetos.",
        "A text of yours that goes with each note, to guide how ibid organizes. It applies to all projects.";
    guidance_label: "Instruções para o modelo", "Instructions for the model";
    restore_default: "Restaurar o padrão", "Restore the default";
    guidance_reset: "Voltar ao texto padrão", "Reset to default";
    save: "Salvar", "Save";
    ctrl_s: "Ctrl S", "Ctrl S";
    guidance_changed: "Alterações não salvas", "Unsaved changes";
    guidance_saving: "Salvando…", "Saving…";
    guidance_saved_now:
        "Salvo. Vale a partir da próxima nota.",
        "Saved just now. Applies from the next note on.";
    setting_not_saved: "Não salvo", "Not saved";
    guidance_empty:
        "As instruções não podem ficar vazias. Para voltar ao texto original, use Voltar ao texto padrão.",
        "The instructions cannot be empty. To go back to the original text, use Reset to default.";
    github_intro:
        "O ibid só lê issues e PRs dos repositórios vinculados aos seus projetos. Nada é escrito, comentado ou fechado no GitHub.",
        "ibid only reads issues and PRs of the repositories linked to your projects. Nothing is written, commented on or closed on GitHub.";
    no_gh_tag: "Sem gh", "No gh";
    no_gh_settings:
        "O programa `gh` não está instalado. Projetos criados à mão funcionam sem ele. Para instalar: cli.github.com",
        "The `gh` program is not installed. Projects created by hand work without it. To install: cli.github.com";
    no_account_tag: "Sem conta", "No account";
    no_account_settings:
        "O `gh` está instalado, mas sem conta. Rode `gh auth login` num terminal.",
        "`gh` is installed, but has no account. Run `gh auth login` in a terminal.";
    read_through: "Lido pelo", "Read through";
    repositories: "Repositórios", "Repositories";
    read_now: "Ler agora", "Read now";
    read_now_no_account: "Ler agora: precisa de login no gh", "Read now: needs a gh login";
    repo_reading: "lendo", "reading";
    repo_never: "ainda não lido", "not read yet";
    no_repos_linked:
        "Nenhum repositório vinculado. Para vincular, abra um projeto e escolha «Vincular repositório do GitHub».",
        "No repository linked. To link one, open a project and choose “Link a GitHub repository”.";
    data_intro:
        "Todas as notas ficam num arquivo só, nesta máquina, com as imagens numa pasta ao lado.",
        "All notes are in a single file, on this machine, with the images in a folder beside it.";
    file_label: "Arquivo", "File";
    size_label: "Tamanho", "Size";
    under_1mb: "menos de 1 MB", "less than 1 MB";
    choose_model: "Escolher modelo", "Choose model";
    no_program_note:
        "Nenhum programa de modelo configurado. As notas são salvas, mas não organizadas.",
        "No model program configured. Notes are saved, not organized.";
    first_run_tag: "Primeira abertura", "First run";
    switch_in_settings: "Trocar nos ajustes", "Change in settings";
    first_none:
        "O Claude Code não está instalado. As notas são salvas, mas só são organizadas depois que ele for instalado.",
        "Claude Code is not installed. Notes are saved, not organized, until it is installed.";
    no_network_never: "Sem rede · issues e PRs ainda não lidos", "No network · issues and PRs not read yet";
    host_no_gh_link: "Issues e PRs: sem gh", "Issues and PRs: no gh";
    host_no_account_link: "Issues e PRs: sem conta no gh", "Issues and PRs: no gh account";
    copy: "Copiar", "Copy";
    copied: "Copiado", "Copied";
    not_copied: "Não copiado", "Not copied";
    sections_word: "seções", "sections";
    enters: "entra", "enters";
    program_head: "Programa", "Program";
    guidance_not_saved: "Instruções não salvas", "Instructions not saved";
}

impl T {
    /// The accessible name of a command block's «Copiar»: "Copiar o comando gh auth login".
    pub fn copy_command(&self, cmd: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Copiar o comando {cmd}"),
            Lang::En => format!("Copy the command {cmd}"),
        }
    }

    /// The label over the model toggle: "Modelo do Claude Code" / "Claude Code model".
    pub fn model_of(&self, provider: &str) -> String {
        let p = provider_name(provider);
        match self.0 {
            Lang::Pt => format!("Modelo do {p}"),
            Lang::En => format!("{p} model"),
        }
    }

    /// The name of the warning on the GitHub section: "1 repositório não lido", true for every
    /// reason a read fails.
    pub fn repos_not_read(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 repositório não lido".into(),
            (Lang::Pt, n) => format!("{n} repositórios não lidos"),
            (Lang::En, 1) => "1 repository not read".into(),
            (Lang::En, n) => format!("{n} repositories not read"),
        }
    }

    /// "instalado · 2.1.4 (Claude Code)": the first line of `--version`; without it, only
    /// "instalado".
    pub fn installed_v(&self, version: Option<&str>) -> String {
        let word = match self.0 {
            Lang::Pt => "instalado",
            Lang::En => "installed",
        };
        match version {
            Some(v) => format!("{word}{}{v}", self.meta_sep()),
            None => word.into(),
        }
    }

    /// The model's name as it appears: "Sonnet"; one that is not from Claude's family, as it came.
    pub fn model_name<'a>(&self, model: &'a str) -> &'a str {
        match model {
            "sonnet" => "Sonnet",
            "opus" => "Opus",
            "haiku" => "Haiku",
            other => other,
        }
    }

    /// The program's name as it appears: "Claude Code".
    pub fn program_name<'a>(&self, provider: &'a str) -> &'a str {
        provider_name(provider)
    }

    /// "lido há 12 min" / "read 12 min ago"; in the same format as the status line.
    pub fn repo_read(&self, minutes: i64, on: &str) -> String {
        match (self.0, minutes) {
            (Lang::Pt, ..1) => "lido agora".into(),
            (Lang::Pt, ..60) => format!("lido há {minutes} min"),
            (Lang::Pt, ..1440) => format!("lido há {} h", minutes / 60),
            (Lang::Pt, _) => format!("lido em {on}"),
            (Lang::En, ..1) => "read just now".into(),
            (Lang::En, ..60) => format!("read {minutes} min ago"),
            (Lang::En, ..1440) => format!("read {} h ago", minutes / 60),
            (Lang::En, _) => format!("read on {on}"),
        }
    }

    /// "não respondeu às 14h20 · lido às 13h08": the read that failed and, if there was one, the
    /// last that worked (`at` and `last` from `read_at`). Only the delay and the network «não
    /// responderam»; with any other reason GitHub did answer, and the sentence is "não lido às
    /// 18h00".
    pub fn repo_failed(
        &self,
        at: &str,
        last: Option<&str>,
        e: &ibid_core::ports::HostError,
    ) -> String {
        use ibid_core::ports::HostError::{Offline, Timeout};
        let silent = matches!(e, Timeout | Offline);
        let failed = match (self.0, silent) {
            (Lang::Pt, true) => format!("não respondeu {at}"),
            (Lang::En, true) => format!("did not respond {at}"),
            (Lang::Pt, false) => format!("não lido {at}"),
            (Lang::En, false) => format!("not read {at}"),
        };
        match (self.0, last) {
            (Lang::Pt, Some(l)) => format!("{failed}{}lido {l}", self.meta_sep()),
            (Lang::En, Some(l)) => format!("{failed}{}read {l}", self.meta_sep()),
            (_, None) => failed,
        }
    }

    /// The size of the notes file: "48 MB", "4,2 MB" below 10 MB, "menos de 1 MB".
    pub fn db_size(&self, bytes: u64) -> String {
        const MB: u64 = 1024 * 1024;
        if bytes < MB {
            return self.under_1mb().into();
        }
        if bytes >= 10 * MB {
            return format!("{} MB", (bytes + MB / 2) / MB);
        }
        let tenths = (bytes * 10 + MB / 2) / MB;
        let sep = match self.0 {
            Lang::Pt => ',',
            Lang::En => '.',
        };
        format!("{}{sep}{} MB", tenths / 10, tenths % 10)
    }

    /// The model menu's note while a note is being organized.
    pub fn switch_note(&self, model: &str) -> String {
        let m = self.model_name(model);
        match self.0 {
            Lang::Pt => format!(
                "A troca vale para a próxima nota. A que está sendo organizada continua com {m}."
            ),
            Lang::En => format!(
                "The change applies to the next note. The one being organized continues with {m}."
            ),
        }
    }

    /// The first-run card with the chosen program.
    pub fn first_chosen(&self, provider: &str, model: &str) -> String {
        let (p, m) = (provider_name(provider), self.model_name(model));
        match self.0 {
            Lang::Pt => format!("As notas vão ser organizadas pelo {p}, com o modelo {m}."),
            Lang::En => format!("Notes will be organized by {p}, with the {m} model."),
        }
    }

    /// The status line without a network: when issues and PRs were read (`at` from `read_at`).
    pub fn no_network_read_at(&self, at: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Sem rede · issues e PRs lidos {at}"),
            Lang::En => format!("No network · issues and PRs read {at}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Lang, T};

    #[test]
    fn sizes_and_readings_read_as_the_board_says() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        const MB: u64 = 1024 * 1024;
        assert_eq!(pt.db_size(48 * MB), "48 MB");
        assert_eq!(pt.db_size(4 * MB + MB / 5), "4,2 MB");
        assert_eq!(en.db_size(4 * MB + MB / 5), "4.2 MB");
        assert_eq!(pt.db_size(MB / 2), "menos de 1 MB");
        assert_eq!(en.db_size(0), "less than 1 MB");
        assert_eq!(pt.repo_read(12, ""), "lido há 12 min");
        assert_eq!(en.repo_read(12, ""), "read 12 min ago");
        assert_eq!(
            pt.repo_failed(
                "às 14h20",
                Some("às 13h08"),
                &ibid_core::ports::HostError::Timeout
            ),
            "não respondeu às 14h20 · lido às 13h08"
        );
        assert_eq!(
            en.repo_failed("at 14:20", None, &ibid_core::ports::HostError::Timeout),
            "did not respond at 14:20"
        );
        assert_eq!(
            pt.installed_v(Some("2.1.4 (Claude Code)")),
            "instalado · 2.1.4 (Claude Code)"
        );
        assert_eq!(
            pt.first_chosen("claude", "sonnet"),
            "As notas vão ser organizadas pelo Claude Code, com o modelo Sonnet."
        );
        assert_eq!(
            pt.switch_note("sonnet"),
            "A troca vale para a próxima nota. A que está sendo organizada continua com Sonnet."
        );
        assert_eq!(pt.copy_command("/login"), "Copiar o comando /login");
        assert_eq!(en.copy_command("/login"), "Copy the command /login");
        assert_eq!(pt.model_of("claude"), "Modelo do Claude Code");
        assert_eq!(en.model_of("claude"), "Claude Code model");
        assert_eq!(pt.repos_not_read(1), "1 repositório não lido");
        assert_eq!(pt.repos_not_read(2), "2 repositórios não lidos");
        assert_eq!(en.repos_not_read(1), "1 repository not read");
        assert_eq!(en.repos_not_read(3), "3 repositories not read");
        assert_eq!(
            pt.no_network_read_at("às 14h18"),
            "Sem rede · issues e PRs lidos às 14h18"
        );
    }
}
