//! All text visible in the window, in Brazilian Portuguese and in English. No other file in the
//! crate writes text for the person.

use chrono::{Datelike, NaiveDate, NaiveTime, Timelike};
use ibid_core::host::{HostItem, HostItemKind, HostState, RepoRef};
use ibid_core::image::ImageError;
use ibid_core::model::{ClaimKind, StructureFailure};
use ibid_core::ports::HostError;

use crate::attach::Why;
use crate::health::ProviderHealth;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    Pt,
    En,
}

/// `LC_ALL`, then `LC_MESSAGES`, then `LANG`: the first non-empty one decides. `pt*` is Portuguese;
/// any other value, or none, is English.
pub fn lang_from_env(get: impl Fn(&str) -> Option<String>) -> Lang {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(&get)
        .find(|v| !v.is_empty());
    match locale {
        Some(v) if is_pt(&v) => Lang::Pt,
        _ => Lang::En,
    }
}

/// `pt` followed by the end or by `_`, `-`, `.` or `@`, ignoring case: `ptx` is not Portuguese.
fn is_pt(locale: &str) -> bool {
    locale
        .to_ascii_lowercase()
        .strip_prefix("pt")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['_', '-', '.', '@']))
}

pub struct T(pub Lang);

/// The item kind as it appears at the head of a card line.
pub fn kind_name(lang: Lang, k: ClaimKind) -> &'static str {
    match (lang, k) {
        (Lang::Pt, ClaimKind::Decision) => "Decisão",
        (Lang::Pt, ClaimKind::Task) => "Tarefa",
        (Lang::Pt, ClaimKind::Question) => "Dúvida",
        (Lang::Pt, ClaimKind::Fact) => "Fato",
        (Lang::Pt, ClaimKind::Idea) => "Ideia",
        (Lang::En, ClaimKind::Decision) => "Decision",
        (Lang::En, ClaimKind::Task) => "Task",
        (Lang::En, ClaimKind::Question) => "Open question",
        (Lang::En, ClaimKind::Fact) => "Fact",
        (Lang::En, ClaimKind::Idea) => "Idea",
    }
}

/// The kind in lowercase, with the article: "a decisão", "o fato" / "the decision".
fn kind_the(lang: Lang, k: ClaimKind) -> String {
    let lower = kind_name(lang, k).to_lowercase();
    match (lang, k) {
        (Lang::Pt, ClaimKind::Fact) => format!("o {lower}"),
        (Lang::Pt, _) => format!("a {lower}"),
        (Lang::En, _) => format!("the {lower}"),
    }
}

/// The kind in lowercase, with the demonstrative: "esta tarefa", "este fato" / "this task". The
/// participle ending takes the kind's gender: only "fato" is masculine.
pub(crate) fn gender(k: ClaimKind) -> &'static str {
    if k == ClaimKind::Fact { "o" } else { "a" }
}

fn kind_this(lang: Lang, k: ClaimKind) -> String {
    let lower = kind_name(lang, k).to_lowercase();
    match (lang, k) {
        (Lang::Pt, ClaimKind::Fact) => format!("este {lower}"),
        (Lang::Pt, _) => format!("esta {lower}"),
        (Lang::En, _) => format!("this {lower}"),
    }
}

/// The kind in lowercase, with the indefinite article: "uma tarefa", "um fato" / "a task", "an
/// idea".
fn kind_a(lang: Lang, k: ClaimKind) -> String {
    let lower = kind_name(lang, k).to_lowercase();
    match (lang, k) {
        (Lang::Pt, ClaimKind::Fact) => format!("um {lower}"),
        (Lang::Pt, _) => format!("uma {lower}"),
        (Lang::En, ClaimKind::Idea | ClaimKind::Question) => format!("an {lower}"),
        (Lang::En, _) => format!("a {lower}"),
    }
}

/// The name of the program that organizes, as the person knows it.
fn provider_name(provider: &str) -> &str {
    match provider {
        "claude" => "Claude Code",
        "opencode" => "OpenCode",
        "cursor" => "Cursor",
        "antigravity" => "Antigravity",
        other => other,
    }
}

/// A file name as it appears on a line: without control characters or text-direction characters
/// (replaced by �) and, past 40 letters, cut in the middle.
fn shown_name(name: &str) -> String {
    const MAX: usize = 40;
    let bidi = |c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{061c}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let clean: Vec<char> = name
        .chars()
        .map(|c| {
            if c.is_control() || bidi(c) {
                '\u{fffd}'
            } else {
                c
            }
        })
        .collect();
    if clean.len() <= MAX {
        return clean.into_iter().collect();
    }
    let head: String = clean[..MAX / 2 - 1].iter().collect();
    let tail: String = clean[clean.len() - MAX / 2..].iter().collect();
    format!("{head}…{tail}")
}

const WEEKDAYS_PT: [&str; 7] = ["Seg", "Ter", "Qua", "Qui", "Sex", "Sáb", "Dom"];
const WEEKDAYS_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

impl T {
    fn weekday(&self, d: NaiveDate) -> &'static str {
        let i = d.weekday().num_days_from_monday() as usize;
        match self.0 {
            Lang::Pt => WEEKDAYS_PT[i],
            Lang::En => WEEKDAYS_EN[i],
        }
    }

    /// `18/12` and `Dec 18`; with the year when it is not that of `today`.
    pub fn date(&self, d: NaiveDate, today: NaiveDate) -> String {
        let other_year = d.year() != today.year();
        match (self.0, other_year) {
            (Lang::Pt, false) => format!("{:02}/{:02}", d.day(), d.month()),
            (Lang::Pt, true) => format!("{:02}/{:02}/{}", d.day(), d.month(), d.year()),
            (Lang::En, false) => format!("{} {}", MONTHS_EN[d.month0() as usize], d.day()),
            (Lang::En, true) => format!(
                "{} {}, {}",
                MONTHS_EN[d.month0() as usize],
                d.day(),
                d.year()
            ),
        }
    }

    /// The day divider: "Hoje · 18/12", "Ontem · 17/12", "Ter · 02/12".
    pub fn day(&self, d: NaiveDate, today: NaiveDate) -> String {
        let name = if d == today {
            self.today()
        } else if today.pred_opt() == Some(d) {
            self.yesterday()
        } else {
            self.weekday(d)
        };
        format!("{name} · {}", self.date(d, today))
    }

    /// The time in the margin, 24 h in both languages: `14h02` and `14:02`.
    pub fn time(&self, t: NaiveTime) -> String {
        match self.0 {
            Lang::Pt => format!("{:02}h{:02}", t.hour(), t.minute()),
            Lang::En => format!("{:02}:{:02}", t.hour(), t.minute()),
        }
    }

    /// "até sex 25/12" / "due Fri, Dec 25". The weekday only within the next 7 days, when it helps:
    /// "até sex 25/12", "até 15/01". Today and tomorrow by name; past, that it is overdue.
    pub fn due(&self, d: NaiveDate, today: NaiveDate) -> String {
        let date = self.date(d, today);
        let days = (d - today).num_days();
        match (self.0, days) {
            (Lang::Pt, ..0) => return format!("venceu em {date}"),
            (Lang::En, ..0) => return format!("overdue since {date}"),
            (Lang::Pt, 0) => return "até hoje".into(),
            (Lang::En, 0) => return "due today".into(),
            (Lang::Pt, 1) => return "até amanhã".into(),
            (Lang::En, 1) => return "due tomorrow".into(),
            _ => {}
        }
        match (self.0, days <= 7) {
            (Lang::Pt, true) => format!("até {} {date}", self.weekday(d).to_lowercase()),
            (Lang::Pt, false) => format!("até {date}"),
            (Lang::En, true) => format!("due {}, {date}", self.weekday(d)),
            (Lang::En, false) => format!("due {date}"),
        }
    }

    /// "em notas, api" / "in notas, api".
    pub fn in_projects(&self, names: &str) -> String {
        match self.0 {
            Lang::Pt => format!("em {names}"),
            Lang::En => format!("in {names}"),
        }
    }

    /// " em " / " in ", between what happened and the projects on the compact line.
    pub fn in_word(&self) -> &'static str {
        match self.0 {
            Lang::Pt => " em ",
            Lang::En => " in ",
        }
    }

    /// "substitui a decisão de 02/12"; with more than one, "substitui 2 itens".
    pub fn replaces(&self, old: &[(ClaimKind, NaiveDate)], today: NaiveDate) -> String {
        match (self.0, old) {
            (Lang::Pt, [(k, d)]) => format!(
                "substitui {} de {}",
                kind_the(self.0, *k),
                self.date(*d, today)
            ),
            (Lang::En, [(k, d)]) => format!(
                "replaces {} from {}",
                kind_the(self.0, *k),
                self.date(*d, today)
            ),
            (Lang::Pt, _) => format!("substitui {} itens", old.len()),
            (Lang::En, _) => format!("replaces {} items", old.len()),
        }
    }

    /// "conclui a tarefa de 02/12"; with more than one, "conclui 2 itens".
    pub fn concludes(&self, old: &[(ClaimKind, NaiveDate)], today: NaiveDate) -> String {
        match (self.0, old) {
            (Lang::Pt, [(k, d)]) => format!(
                "conclui {} de {}",
                kind_the(self.0, *k),
                self.date(*d, today)
            ),
            (Lang::En, [(k, d)]) => format!(
                "completes {} from {}",
                kind_the(self.0, *k),
                self.date(*d, today)
            ),
            (Lang::Pt, _) => format!("conclui {} itens", old.len()),
            (Lang::En, _) => format!("completes {} items", old.len()),
        }
    }

    /// The compact line of a message with one item: "Salva como decisão".
    pub fn saved_as(&self, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Salva como {}", kind_name(self.0, k).to_lowercase()),
            Lang::En => format!("Saved as {}", kind_a(self.0, k)),
        }
    }

    /// The compact line of a message with several items: "Salva como 12 itens".
    pub fn saved_items(&self, n: usize) -> String {
        match self.0 {
            Lang::Pt => format!("Salva como {n} itens"),
            Lang::En => format!("Saved as {n} items"),
        }
    }

    /// The compact line of a message whose item concluded another: "Concluiu uma tarefa".
    pub fn concluded(&self, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Concluiu {}", kind_a(self.0, k)),
            Lang::En => format!("Completed {}", kind_a(self.0, k)),
        }
    }

    /// "Substituída em 18/12" / "Substituído em 18/12" (fact) / "Replaced on Dec 18".
    pub fn superseded_on(&self, k: ClaimKind, d: NaiveDate, today: NaiveDate) -> String {
        match self.0 {
            Lang::Pt => format!("Substituíd{} em {}", gender(k), self.date(d, today)),
            Lang::En => format!("Replaced on {}", self.date(d, today)),
        }
    }

    /// "Excluída em 14/12" / "Excluído em 14/12" (fact) / "Deleted on Dec 14".
    pub fn undone_on(&self, k: ClaimKind, d: NaiveDate, today: NaiveDate) -> String {
        match self.0 {
            Lang::Pt => format!("Excluíd{} em {}", gender(k), self.date(d, today)),
            Lang::En => format!("Deleted on {}", self.date(d, today)),
        }
    }

    /// "Organizando · 3 s"; after a while, "Ainda organizando · 12 s".
    pub fn organizing_for(&self, secs: u64, still: bool) -> String {
        let what = match (self.0, still) {
            (Lang::Pt, false) => "Organizando",
            (Lang::Pt, true) => "Ainda organizando",
            (Lang::En, false) => "Organizing",
            (Lang::En, true) => "Still organizing",
        };
        format!("{what}{}{}", self.meta_sep(), self.seconds(secs))
    }

    /// "4 s": how long the model took, the same in both languages.
    pub fn seconds(&self, secs: u64) -> String {
        format!("{secs} s")
    }

    /// "Mostrar mais 9 itens" / "Show 9 more items".
    pub fn show_more(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Mostrar mais 1 item".into(),
            (Lang::Pt, _) => format!("Mostrar mais {n} itens"),
            (Lang::En, 1) => "Show 1 more item".into(),
            (Lang::En, _) => format!("Show {n} more items"),
        }
    }

    /// "Mostrar tudo (412 linhas)" / "Show all (412 lines)".
    pub fn show_all(&self, lines: usize) -> String {
        match (self.0, lines) {
            (Lang::Pt, 0 | 1) => "Mostrar tudo".into(),
            (Lang::En, 0 | 1) => "Show all".into(),
            (Lang::Pt, _) => format!("Mostrar tudo ({lines} linhas)"),
            (Lang::En, _) => format!("Show all ({lines} lines)"),
        }
    }

    /// Why the message was not organized, after the "Não organizada" label. Why it did not
    /// organize. With the program known, as on board 07: "sem resposta do Claude Code"; an
    /// unreadable answer was an answer, so it keeps its own sentence.
    pub fn failure(&self, why: StructureFailure, provider: Option<&str>) -> String {
        // The unreadable answer was an answer, and the internal error is not the model program's.
        let read = matches!(
            why,
            StructureFailure::InvalidResponse
                | StructureFailure::Internal
                | StructureFailure::Cancelled
        );
        if let Some(p) = provider.filter(|_| !read) {
            let name = provider_name(p);
            return match (self.0, why) {
                (Lang::Pt, StructureFailure::ProviderLoggedOut) => {
                    format!("o {name} está deslogado")
                }
                (Lang::En, StructureFailure::ProviderLoggedOut) => format!("{name} is logged out"),
                (Lang::Pt, _) => format!("sem resposta do {name}"),
                (Lang::En, _) => format!("no response from {name}"),
            };
        }
        let plain: &str = match (self.0, why) {
            (Lang::Pt, StructureFailure::ProviderUnavailable) => "o modelo não está disponível",
            (Lang::Pt, StructureFailure::Timeout) => "o modelo demorou demais para responder",
            (Lang::Pt, StructureFailure::InvalidResponse) => {
                "a resposta do modelo não pôde ser lida"
            }
            (Lang::Pt, StructureFailure::ProviderLoggedOut) => {
                "o programa do modelo está deslogado"
            }
            (Lang::Pt, StructureFailure::ProviderOffline) => "não houve conexão com o modelo",
            (Lang::En, StructureFailure::ProviderUnavailable) => "the model is not available",
            (Lang::En, StructureFailure::ProviderLoggedOut) => "the model's program is logged out",
            (Lang::En, StructureFailure::ProviderOffline) => "there was no connection to the model",
            (Lang::En, StructureFailure::Timeout) => "the model took too long to respond",
            (Lang::En, StructureFailure::InvalidResponse) => {
                "the model's response could not be read"
            }
            (Lang::Pt, StructureFailure::Internal) => "um erro do ibid interrompeu a organização",
            (Lang::En, StructureFailure::Internal) => "an ibid error interrupted organizing",
            (_, StructureFailure::Cancelled) => self.you_cancelled(),
        };
        plain.into()
    }

    /// The card footer: "Sonnet via Claude Code". Product names, the same in both languages; a
    /// model that is not of the Claude family appears as it was recorded.
    pub fn via(&self, provider: &str, model: &str) -> String {
        format!("{} via {}", self.model_name(model), provider_name(provider))
    }

    /// "Concluída em 18/12" / "Completed on Dec 18": the item that another one concluded.
    pub fn concluded_on(&self, d: NaiveDate, today: NaiveDate) -> String {
        match self.0 {
            Lang::Pt => format!("Concluída em {}", self.date(d, today)),
            Lang::En => format!("Completed on {}", self.date(d, today)),
        }
    }

    /// A sidebar count's tooltip and label: the tasks and questions in force that it counts.
    pub fn open_in_project(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 tarefa ou dúvida aberta".into(),
            (Lang::Pt, n) => format!("{n} tarefas ou dúvidas abertas"),
            (Lang::En, 1) => "1 open task or question".into(),
            (Lang::En, n) => format!("{n} open tasks or questions"),
        }
    }

    /// "Excluída às 14h06" / "Deleted at 14:06".
    pub fn undone_at(&self, t: NaiveTime) -> String {
        match self.0 {
            Lang::Pt => format!("Itens excluídos às {}", self.time(t)),
            Lang::En => format!("Items deleted at {}", self.time(t)),
        }
    }

    /// What became valid again after undoing: "\"Banco: Postgres\" voltou a ficar ativo".
    pub fn holds_again(&self, texts: &[&str]) -> String {
        let quoted = self.quoted_list(texts);
        match (self.0, texts.len()) {
            (Lang::Pt, 1) => format!("{quoted} voltou a ficar ativo"),
            (Lang::Pt, _) => format!("{quoted} voltaram a ficar ativos"),
            (Lang::En, 1) => format!("{quoted} is active again"),
            (Lang::En, _) => format!("{quoted} are active again"),
        }
    }

    /// `"a", "b" e "c"` / `"a", "b" and "c"`.
    fn quoted_list(&self, texts: &[&str]) -> String {
        let and = match self.0 {
            Lang::Pt => " e ",
            Lang::En => " and ",
        };
        let q: Vec<String> = texts.iter().map(|t| self.quote(t)).collect();
        match q.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{}{and}{last}", rest.join(", ")),
            None => String::new(),
        }
    }

    /// Why it could not be undone: another note already replaced or concluded an item of this one.
    pub fn undo_blocked(&self, k: ClaimKind, concluded: bool) -> String {
        let this = kind_this(self.0, k);
        match (self.0, concluded) {
            (Lang::Pt, true) => format!("outra nota já concluiu {this}"),
            (Lang::Pt, false) => format!("outra nota já substituiu {this}"),
            (Lang::En, true) => format!("another note already completed {this}"),
            (Lang::En, false) => format!("another note already replaced {this}"),
        }
    }

    /// Why it could not be undone, when the blocked item is not on the card.
    pub fn undo_blocked_any(&self) -> &'static str {
        match self.0 {
            Lang::Pt => "outra nota já substituiu ou concluiu um item desta",
            Lang::En => "another note already replaced or completed an item of this one",
        }
    }

    /// Why it could not be undone: the note is waiting for the answer to a question.
    pub fn undo_awaits_answer(&self) -> &'static str {
        match self.0 {
            Lang::Pt => "a nota espera a resposta da pergunta; responda ou descarte antes",
            Lang::En => "the note awaits an answer to its question; answer or dismiss it first",
        }
    }

    /// Why it could not be redone: another note already replaced or concluded the item this one
    /// replaced.
    pub fn redo_blocked(&self, concluded: bool) -> &'static str {
        match (self.0, concluded) {
            (Lang::Pt, true) => "outra nota já concluiu o item que esta concluía",
            (Lang::Pt, false) => "outra nota já substituiu o item que esta substituía",
            (Lang::En, true) => "another note already completed the item this one completed",
            (Lang::En, false) => "another note already replaced the item this one replaced",
        }
    }

    /// " · você respondeu \"muda só em api\"", the answer cut after 24 letters.
    pub fn you_answered(&self, answer: &str) -> String {
        const MAX: usize = 24;
        let one_line = answer.split_whitespace().collect::<Vec<_>>().join(" ");
        let short = if one_line.chars().count() > MAX {
            // Cuts at a whole word: the one that goes past 24 letters drops out.
            let cut: String = one_line.chars().take(MAX + 1).collect();
            let cut = cut
                .rsplit_once(' ')
                .map_or(cut.as_str(), |(a, _)| a)
                .to_owned();
            format!("{cut}…")
        } else {
            one_line
        };
        match self.0 {
            Lang::Pt => format!(" · você respondeu «{short}»"),
            Lang::En => format!(" · you answered “{short}”"),
        }
    }

    /// The whole answer, quoted on the question card: «só até o Rafael…».
    pub fn said(&self, answer: &str) -> String {
        self.quote(answer)
    }

    /// The name of a control that belongs to a note: «Mais ações, nota às 14h32» (`when` from
    /// `read_at`), so no two controls of a stream are called the same.
    pub fn with_note(&self, what: &str, when: &str) -> String {
        match self.0 {
            Lang::Pt => format!("{what}, nota {when}"),
            Lang::En => format!("{what}, note {when}"),
        }
    }

    /// The name of a control that belongs to an item: «Mover: «texto»».
    pub fn with_item(&self, what: &str, item: &str) -> String {
        format!("{what}: {}", self.quote(item))
    }

    /// Quoted text: «x» in Portuguese, “x” in English.
    fn quote(&self, text: &str) -> String {
        match self.0 {
            Lang::Pt => format!("«{text}»"),
            Lang::En => format!("“{text}”"),
        }
    }

    /// The erase dialog: what will be deleted, what becomes active again and that it cannot be
    /// undone.
    pub fn purge_body(&self, items: usize, images: usize, back: &[(ClaimKind, String)]) -> String {
        let pt = self.0 == Lang::Pt;
        let mut parts = vec![if pt { "A nota" } else { "The note" }.to_owned()];
        match (pt, images) {
            (_, 0) => {}
            (true, 1) => parts.push("a imagem anexada".into()),
            (true, n) => parts.push(format!("as {n} imagens anexadas")),
            (false, 1) => parts.push("the attached image".into()),
            (false, n) => parts.push(format!("the {n} attached images")),
        }
        match (pt, items) {
            (_, 0) => {}
            (true, 1) => parts.push("o item que veio dela".into()),
            (true, n) => parts.push(format!("os {n} itens que vieram dela")),
            (false, 1) => parts.push("the item that came from it".into()),
            (false, n) => parts.push(format!("the {n} items that came from it")),
        }
        let and = if pt { " e " } else { " and " };
        let what = match parts.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{}{and}{last}", rest.join(", ")),
            None => String::new(),
        };
        // The note and its images are feminine; one item makes the whole list masculine.
        let leaves = match (pt, parts.len(), items) {
            (true, 1, _) => "será apagada.",
            (true, _, 0) => "serão apagadas.",
            (true, _, _) => "serão apagados.",
            (false, _, _) => "will be deleted.",
        };
        let mut out = format!("{what} {leaves}");
        match back {
            [] => {}
            [(ClaimKind::Task, text)] => out.push_str(&if pt {
                format!(" A tarefa «{text}» volta a ficar aberta.")
            } else {
                format!(" The task “{text}” is open again.")
            }),
            [(k, text)] => {
                let mut kind = kind_the(self.0, *k);
                kind[..1].make_ascii_uppercase();
                out.push_str(&if pt {
                    format!(
                        " {kind} anterior, «{text}», volta a ficar ativ{}.",
                        gender(*k)
                    )
                } else {
                    format!(
                        " {} previous {}, “{text}”, is active again.",
                        &kind[..3],
                        &kind[4..]
                    )
                });
            }
            many => {
                let texts: Vec<&str> = many.iter().map(|(_, t)| t.as_str()).collect();
                let list = self.quoted_list(&texts);
                out.push_str(&if pt {
                    format!(" Voltam a ficar ativos: {list}.")
                } else {
                    format!(" Active again: {list}.")
                });
            }
        }
        out.push_str(if pt {
            " Não dá para desfazer."
        } else {
            " This cannot be undone."
        });
        out
    }

    pub fn create_project(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Criar o projeto «{name}»"),
            Lang::En => format!("Create project “{name}”"),
        }
    }

    pub fn create_person(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Criar a pessoa «{name}»"),
            Lang::En => format!("Create person “{name}”"),
        }
    }

    /// The `#` list with nothing matching what was typed.
    pub fn no_match_hash(&self, query: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Nenhum projeto, issue ou PR com «{query}»."),
            Lang::En => format!("No project, issue or PR with “{query}”."),
        }
    }

    pub fn no_match_at(&self, query: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Nenhuma pessoa com «{query}»."),
            Lang::En => format!("No person with “{query}”."),
        }
    }

    /// "Nota com 1 imagem" / "Note with 1 image": the name, for the screen reader, of the note with
    /// no text.
    /// The word of the marker a pasted image leaves in the text: `[imagem 1]`.
    pub fn image_word(&self) -> &'static str {
        match self.0 {
            Lang::Pt => "imagem",
            Lang::En => "image",
        }
    }

    pub fn image_note(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Nota com 1 imagem".into(),
            (Lang::Pt, _) => format!("Nota com {n} imagens"),
            (Lang::En, 1) => "Note with 1 image".into(),
            (Lang::En, _) => format!("Note with {n} images"),
        }
    }

    /// "2 imagens · 1,4 MB" / "2 images · 1.4 MB": how many go with the note and how much they add
    /// up to.
    pub fn images_hint(&self, n: usize, bytes: usize) -> String {
        let count = match (self.0, n) {
            (Lang::Pt, 1) => "1 imagem".to_owned(),
            (Lang::Pt, _) => format!("{n} imagens"),
            (Lang::En, 1) => "1 image".to_owned(),
            (Lang::En, _) => format!("{n} images"),
        };
        format!("{count} · {}", self.size(bytes))
    }

    /// "1,4 MB", "812 KB" / "1.4 MB", "812 KB" (1 MB = 1024 KB, like the 20 MB limit); up to "999
    /// KB", and from there "1,0 MB".
    fn size(&self, bytes: usize) -> String {
        const KB: usize = 1024;
        const MB: usize = KB * KB;
        let kb = bytes.div_ceil(KB).max(1);
        if kb <= 999 {
            return format!("{kb} KB");
        }
        let tenths = ((bytes * 10 + MB / 2) / MB).max(10);
        let sep = match self.0 {
            Lang::Pt => ',',
            Lang::En => '.',
        };
        format!("{}{sep}{} MB", tenths / 10, tenths % 10)
    }

    /// "Anexando 1 imagem" / "Reading 2 images": Enviar waits for the read.
    pub fn reading_images(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Anexando 1 imagem".into(),
            (Lang::Pt, _) => format!("Anexando {n} imagens"),
            (Lang::En, 1) => "Attaching 1 image".into(),
            (Lang::En, _) => format!("Attaching {n} images"),
        }
    }

    /// Why it was not attached: "relatório.pdf: só imagens por enquanto"; with several at once and
    /// the same reason, "3 arquivos: …"; with different reasons (`why` empty), only how many.
    pub fn not_attached_why(&self, name: Option<&str>, count: usize, why: Option<Why>) -> String {
        let pt = self.0 == Lang::Pt;
        // Different reasons at once: no reason holds for all of them.
        let Some(why) = why else {
            return match self.0 {
                Lang::Pt => format!("{count} arquivos não entraram"),
                Lang::En => format!("{count} files were not attached"),
            };
        };
        let reason = match why {
            Why::Image(ImageError::NotAnImage) if pt => "só imagens por enquanto",
            Why::Image(ImageError::NotAnImage) => "images only for now",
            Why::Image(ImageError::Unsupported) if pt => "só png, jpg, gif ou webp por enquanto",
            Why::Image(ImageError::Unsupported) => "only png, jpg, gif or webp for now",
            Why::Image(ImageError::Empty) if pt => "o arquivo está vazio",
            Why::Image(ImageError::Empty) => "the file is empty",
            Why::Image(ImageError::TooBig) if pt => "passa de 20 MB, o limite de cada imagem",
            Why::Image(ImageError::TooBig) => "over 20 MB, the limit for each image",
            Why::TooMany if pt => "no máximo 10 imagens por nota",
            Why::TooMany => "at most 10 images per note",
            Why::Unreadable if pt => "o arquivo não pôde ser lido",
            Why::Unreadable => "the file could not be read",
            Why::NoDialog if pt => {
                return "o seletor de arquivos não abriu; cole ou solte a imagem no campo".into();
            }
            Why::NoDialog => {
                return "the file chooser did not open; paste or drop the image into the field"
                    .into();
            }
        };
        let who = match (count, name) {
            (2.., _) if pt => format!("{count} arquivos"),
            (2.., _) => format!("{count} files"),
            (_, Some(name)) => shown_name(name),
            (_, None) if pt => "A imagem colada".into(),
            (_, None) => "The pasted image".into(),
        };
        format!("{who}: {reason}")
    }

    /// "A imagem foi salva; o modelo não a leu.", in the plural with more than one.
    pub fn images_not_read(&self, n: usize) -> &'static str {
        match (self.0, n) {
            (Lang::Pt, 1) => "A imagem foi salva; o modelo não a leu.",
            (Lang::Pt, _) => "As imagens foram salvas; o modelo não as leu.",
            (Lang::En, 1) => "The image was saved; the model did not read it.",
            (Lang::En, _) => "The images were saved; the model did not read them.",
        }
    }

    /// What went wrong reading `repos` ("dono/nome", or several already joined) and what to do, in
    /// a whole sentence, as the CLI says it: every sentence about a `HostError` comes from here.
    /// For GitHub, only "read": nothing suggests the ibid writes there. `projects`: the projects
    /// the repository is linked to, for the rename commands (without them, `<projeto>`).
    pub fn host_sentence(&self, repos: &str, e: &HostError) -> String {
        self.host_sentence_in(repos, e, None)
    }

    /// `host_sentence`, naming `project` (the only project `repos` is linked to) where the
    /// sentence says where to fix it.
    pub fn host_sentence_in(&self, repos: &str, e: &HostError, project: Option<&str>) -> String {
        const RETRY_PT: &str = "Tente de novo; se continuar, rode `gh auth status`.";
        const RETRY_EN: &str = "Try again; if it keeps happening, run `gh auth status`.";
        let why = match (self.0, e) {
            (Lang::Pt, HostError::Unavailable) => {
                "o gh está sem login. Rode `gh auth login` e tente de novo.".to_owned()
            }
            (Lang::Pt, HostError::NoAccount(login)) => format!(
                "a conta {login} não está mais no gh. Rode `gh auth login` para entrar com ela de novo."
            ),
            (Lang::Pt, HostError::CannotRun) => {
                "o gh foi encontrado, mas não pôde ser rodado. Confira a instalação com `gh --version`.".to_owned()
            }
            (Lang::Pt, HostError::NotFound) => {
                let place = project.map_or("no projeto dele".to_owned(), |p| format!("no projeto «{p}»"));
                format!(
                    "o repositório não existe ou a sua conta não tem acesso. Se ele mudou de lugar, {place}, em «Vincular outro», marque o novo e desmarque este."
                )
            }
            (Lang::Pt, HostError::Timeout) => {
                "o gh demorou demais para responder. Tente de novo daqui a pouco.".to_owned()
            }
            (Lang::Pt, HostError::Offline) => {
                "o GitHub não respondeu. Confira a internet e tente de novo.".to_owned()
            }
            (Lang::Pt, HostError::RateLimited) => {
                "o GitHub limitou o número de leituras por enquanto. Tente de novo mais tarde."
                    .to_owned()
            }
            // «Vincular outro», in the project header: checking links, unchecking unlinks from this
            // project.
            (Lang::Pt, HostError::Renamed { now }) => {
                let place = project.map_or("No projeto dele".to_owned(), |p| format!("No projeto «{p}»"));
                format!(
                    "ele mudou de nome para {now}. {place}, em «Vincular outro», marque {now} e desmarque {repos}."
                )
            }
            // Only when closing the window; the sentence never gets shown.
            (Lang::Pt, HostError::Cancelled) => {
                "a leitura foi interrompida. Tente de novo.".to_owned()
            }
            (Lang::Pt, HostError::BadResponse) => "a resposta do gh não pôde ser lida. Tente de novo; se continuar, confira a versão com `gh --version`.".to_owned(),
            (Lang::Pt, HostError::Failed(t)) if t.trim().is_empty() => {
                format!("o gh terminou com erro sem dizer o motivo. {RETRY_PT}")
            }
            (Lang::Pt, HostError::Failed(t)) => {
                format!("o gh terminou com erro (Detalhe do gh: {}). {RETRY_PT}", gh_text(t))
            }
            (Lang::En, HostError::Unavailable) => {
                "gh is not logged in. Run `gh auth login` and try again.".to_owned()
            }
            (Lang::En, HostError::NoAccount(login)) => format!(
                "the account {login} is no longer signed in to gh. Run `gh auth login` to sign in with it again."
            ),
            (Lang::En, HostError::CannotRun) => {
                "gh was found but could not be run. Check the installation with `gh --version`.".to_owned()
            }
            (Lang::En, HostError::NotFound) => {
                let place = project.map_or("in its project".to_owned(), |p| format!("in the project “{p}”"));
                format!(
                    "the repository does not exist or your account has no access. If it moved, {place}, under “Link another”, mark the new one and unmark this one."
                )
            }
            (Lang::En, HostError::Timeout) => {
                "gh took too long to respond. Try again in a moment.".to_owned()
            }
            (Lang::En, HostError::Offline) => {
                "GitHub did not respond. Check the internet connection and try again.".to_owned()
            }
            (Lang::En, HostError::RateLimited) => {
                "GitHub is limiting reads for now. Try again later.".to_owned()
            }
            (Lang::En, HostError::Renamed { now }) => {
                let place = project.map_or("In its project".to_owned(), |p| format!("In the project “{p}”"));
                format!(
                    "it was renamed to {now}. {place}, under “Link another”, mark {now} and unmark {repos}."
                )
            }
            (Lang::En, HostError::Cancelled) => "the read was interrupted. Try again.".to_owned(),
            (Lang::En, HostError::BadResponse) => "the response from gh could not be read. Try again; if it keeps happening, check the version with `gh --version`.".to_owned(),
            (Lang::En, HostError::Failed(t)) if t.trim().is_empty() => {
                format!("gh ended with an error and gave no reason. {RETRY_EN}")
            }
            (Lang::En, HostError::Failed(t)) => {
                format!("gh ended with an error (gh's detail: {}). {RETRY_EN}", gh_text(t))
            }
        };
        match self.0 {
            Lang::Pt => format!("Não foi possível ler {repos}: {why}"),
            Lang::En => format!("Could not read {repos}: {why}"),
        }
    }

    /// The sentences of the repositories that failed: one per reason, in read order, with the
    /// repositories of that reason together.
    pub fn host_sentences(&self, failed: &[(RepoRef, HostError)]) -> String {
        self.host_sentences_in(failed, &[])
    }

    /// `host_sentences`, with the links (`MentionSource::linked`): a repository linked to only one
    /// project has that project named where the sentence says where to fix it.
    pub fn host_sentences_in(
        &self,
        failed: &[(RepoRef, HostError)],
        linked: &[(RepoRef, String)],
    ) -> String {
        let only_project = |repo: &str| {
            let mut of = linked.iter().filter(|(r, _)| r.to_string() == repo);
            match (of.next(), of.next()) {
                (Some((_, p)), None) => Some(p.as_str()),
                _ => None,
            }
        };
        let mut groups: Vec<(&HostError, Vec<String>)> = Vec::new();
        for (repo, e) in failed {
            match groups.iter_mut().find(|(g, _)| *g == e) {
                Some((_, repos)) => repos.push(repo.to_string()),
                None => groups.push((e, vec![repo.to_string()])),
            }
        }
        let and = match self.0 {
            Lang::Pt => " e ",
            Lang::En => " and ",
        };
        groups
            .into_iter()
            .map(|(e, mut repos)| {
                let last = repos.pop().unwrap_or_default();
                let (joined, project) = if repos.is_empty() {
                    let project = only_project(&last);
                    (last, project)
                } else {
                    (format!("{}{and}{last}", repos.join(", ")), None)
                };
                self.host_sentence_in(&joined, e, project)
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// After the first sentence of the `#` list's note: the repositories it does not spell out.
    pub fn host_more_not_read(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Mais 1 repositório não foi lido.".into(),
            (Lang::Pt, _) => format!("Mais {n} repositórios não foram lidos."),
            (Lang::En, 1) => "1 more repository was not read.".into(),
            (Lang::En, _) => format!("{n} more repositories were not read."),
        }
    }

    /// The sidebar row under Chat, only while the model waits for an answer.
    pub fn questions_waiting(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 pergunta aguardando".into(),
            (Lang::Pt, _) => format!("{n} perguntas aguardando"),
            (Lang::En, 1) => "1 question waiting".into(),
            (Lang::En, _) => format!("{n} questions waiting"),
        }
    }

    /// The short label of the status line, which always fits in the sidebar: how many were read, if
    /// any was; "O GitHub não respondeu" for network and delay; otherwise "Issues e PRs não lidos".
    pub fn host_label(&self, failed: &[(RepoRef, HostError)], of: usize) -> String {
        let read = of.saturating_sub(failed.len());
        let quiet = failed
            .iter()
            .all(|(_, e)| matches!(e, HostError::Offline | HostError::Timeout));
        match (self.0, read) {
            (Lang::Pt, 1..) => format!("{read} de {of} repositórios lidos"),
            (Lang::En, 1..) => format!("{read} of {of} repositories read"),
            (Lang::Pt, 0) if quiet => "O GitHub não respondeu".into(),
            (Lang::En, 0) if quiet => "GitHub did not respond".into(),
            (Lang::Pt, 0) => "Issues e PRs não lidos".into(),
            (Lang::En, 0) => "Issues and PRs not read".into(),
        }
    }

    /// The argument `ibid-ui` does not accept: nothing opens.
    pub fn bad_args(&self, bad: &str) -> String {
        match self.0 {
            Lang::Pt => format!(
                "ibid-ui: argumento não aceito: {bad}. Sem argumentos, abre a janela; para uma foto: --snap <arquivo.png> --scene <nome> [--theme light|dark] [--scale <n>] [--size <L>x<A>] [--lang pt|en]."
            ),
            Lang::En => format!(
                "ibid-ui: argument not accepted: {bad}. With no arguments, the window opens; for a snapshot: --snap <file.png> --scene <name> [--theme light|dark] [--scale <n>] [--size <W>x<H>] [--lang pt|en]."
            ),
        }
    }

    /// "Issues e PRs lidos há 2 min"; from a day back, the date (`on`): "lidos em 17/12".
    pub fn host_read(&self, minutes: i64, on: &str) -> String {
        match (self.0, minutes) {
            (Lang::Pt, ..1) => "Issues e PRs lidos agora".into(),
            (Lang::Pt, ..60) => format!("Issues e PRs lidos há {minutes} min"),
            (Lang::Pt, ..1440) => format!("Issues e PRs lidos há {} h", minutes / 60),
            (Lang::Pt, _) => format!("Issues e PRs lidos em {on}"),
            (Lang::En, ..1) => "Issues and PRs read just now".into(),
            (Lang::En, ..60) => format!("Issues and PRs read {minutes} min ago"),
            (Lang::En, ..1440) => format!("Issues and PRs read {} h ago", minutes / 60),
            (Lang::En, _) => format!("Issues and PRs read on {on}"),
        }
    }

    /// The note of the `#` list when the last read failed: the whole sentences and, if there was
    /// one, the last read (`when`, from `read_at`).
    pub fn host_note(
        &self,
        failed: &[(RepoRef, HostError)],
        linked: &[(RepoRef, String)],
        when: Option<String>,
    ) -> String {
        // The first sentence whole and a count of the rest: all of them are in Configurações › GitHub.
        let mut why = self.host_sentences_in(&failed[..1.min(failed.len())], linked);
        if failed.len() > 1 {
            why = format!("{why} {}", self.host_more_not_read(failed.len() - 1));
        }
        match (self.0, when) {
            (Lang::Pt, Some(w)) => format!("{why} Lidos pela última vez {w}."),
            (Lang::En, Some(w)) => format!("{why} Last read {w}."),
            (_, None) => why,
        }
    }

    /// "às 14h18" on the same day, otherwise "em 17/12" / "at 14:18", "on Dec 17".
    pub fn read_at(&self, at: chrono::NaiveDateTime, today: NaiveDate) -> String {
        let same = at.date() == today;
        match (self.0, same) {
            (Lang::Pt, true) => format!("às {}", self.time(at.time())),
            (Lang::Pt, false) => format!("em {}", self.date(at.date(), today)),
            (Lang::En, true) => format!("at {}", self.time(at.time())),
            (Lang::En, false) => format!("on {}", self.date(at.date(), today)),
        }
    }

    /// "Issue 14 foi fechada: 2 notas podem estar desatualizadas". `with_repo`: another repository has
    /// the same number, and the label says which ("Issue cooperativa-sul/api#14 foi fechada").
    pub fn stale_tag(&self, item: &HostItem, notes: usize, with_repo: bool) -> String {
        let what = self.closed_what(item, with_repo);
        let count = match (self.0, notes) {
            (Lang::Pt, 1) => "1 nota pode estar desatualizada".to_owned(),
            (Lang::Pt, _) => format!("{notes} notas podem estar desatualizadas"),
            (Lang::En, 1) => "1 note possibly outdated".to_owned(),
            (Lang::En, _) => format!("{notes} notes possibly outdated"),
        };
        format!("{what}: {count}")
    }

    /// The label of an item that cites `item`, closed after it: "PR 43 foi mesclado: possivelmente
    /// vencido".
    pub fn stale_item(&self, item: &HostItem, with_repo: bool) -> String {
        let what = self.closed_what(item, with_repo);
        match self.0 {
            Lang::Pt => format!("{what}: pode estar desatualizado"),
            Lang::En => format!("{what}: possibly outdated"),
        }
    }

    /// "Issue 14 foi fechada", "PR 43 foi mesclado"; with `with_repo`, the repository along with
    /// it.
    pub fn closed_what(&self, item: &HostItem, with_repo: bool) -> String {
        let n = if with_repo {
            item.at.to_string()
        } else {
            item.at.number.to_string()
        };
        match (self.0, item.kind, item.state) {
            (Lang::Pt, HostItemKind::PullRequest, HostState::Merged) => {
                format!("PR {n} foi mesclado")
            }
            (Lang::Pt, HostItemKind::PullRequest, _) => format!("PR {n} foi fechado"),
            (Lang::Pt, HostItemKind::Issue, _) => format!("Issue {n} foi fechada"),
            (Lang::En, HostItemKind::PullRequest, HostState::Merged) => {
                format!("PR {n} was merged")
            }
            (Lang::En, HostItemKind::PullRequest, _) => format!("PR {n} was closed"),
            (Lang::En, HostItemKind::Issue, _) => format!("Issue {n} was closed"),
        }
    }

    /// "sem rede desde 14h20", beside the "Na fila".
    pub fn offline_since(&self, t: NaiveTime) -> String {
        match self.0 {
            Lang::Pt => format!("sem rede desde {}", self.time(t)),
            Lang::En => format!("no network since {}", self.time(t)),
        }
    }

    /// "sem resposta desde 14h20", beside the "Na fila", when the cause is not known.
    pub fn no_answer_since(&self, t: NaiveTime) -> String {
        match self.0 {
            Lang::Pt => format!("sem resposta desde {}", self.time(t)),
            Lang::En => format!("no response since {}", self.time(t)),
        }
    }

    /// After "Tentar agora", if the model kept not answering, by the cause of now.
    pub fn retried(&self, t: NaiveTime, h: &ProviderHealth) -> String {
        let t = self.time(t);
        let still = match (self.0, h) {
            (Lang::Pt, ProviderHealth::LoggedOut { .. }) => "continua sem login",
            (Lang::Pt, ProviderHealth::Offline { .. }) => "continua sem rede",
            (Lang::Pt, _) => "continua sem resposta",
            (Lang::En, ProviderHealth::LoggedOut { .. }) => "still logged out",
            (Lang::En, ProviderHealth::Offline { .. }) => "still no network",
            (Lang::En, _) => "still no response",
        };
        match self.0 {
            Lang::Pt => format!("Tentado às {t}: {still}."),
            Lang::En => format!("Tried at {t}: {still}."),
        }
    }

    /// The banner for the configured program that is not on this computer.
    pub fn banner_missing(&self, provider: &str) -> String {
        let p = provider_name(provider);
        match self.0 {
            Lang::Pt => format!(
                "O {p} não está instalado neste computador. As notas são salvas, mas não organizadas."
            ),
            Lang::En => {
                format!(
                    "{p} is not installed on this computer. The notes are saved, not organized."
                )
            }
        }
    }

    /// What to do about the missing program: install it. Only Claude Code organizes today.
    pub fn missing_hint(&self, provider: &str) -> String {
        let p = provider_name(provider);
        match self.0 {
            Lang::Pt => format!(
                "Instale o {p}. O ibid o encontra sozinho em até um minuto, sem reabrir a janela."
            ),
            Lang::En => format!(
                "Install {p}. ibid finds it by itself within a minute; no need to reopen the window."
            ),
        }
    }

    /// The banner for the organizer without login, with the program's name when known.
    pub fn banner_logged_out(&self, provider: Option<&str>) -> String {
        match (self.0, provider.map(provider_name)) {
            (Lang::Pt, Some(p)) => {
                format!("O {p} está sem login. As notas são salvas, mas não organizadas.")
            }
            (Lang::Pt, None) => {
                "O programa do modelo está sem login. As notas são salvas, mas não organizadas."
                    .into()
            }
            (Lang::En, Some(p)) => {
                format!("{p} is logged out. The notes are saved, not organized.")
            }
            (Lang::En, None) => {
                "The model's program is logged out. The notes are saved, not organized.".into()
            }
        }
    }

    /// The folder did not open in the file manager: where it is, to copy.
    pub fn folder_not_opened(&self, dir: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Não foi possível abrir a pasta. Ela fica em {dir}"),
            Lang::En => format!("The folder could not be opened. It is at {dir}"),
        }
    }
}

macro_rules! strings {
    ($($name:ident: $pt:literal, $en:literal;)*) => {
        impl T {
            $(pub fn $name(&self) -> &'static str {
                match self.0 { Lang::Pt => $pt, Lang::En => $en }
            })*
        }

        #[cfg(test)]
        pub(super) const ALL: &[(&str, &str, &str)] = &[$((stringify!($name), $pt, $en)),*];
    };
}

mod color;
mod deleted;
mod history;
mod item;
mod new_project;
mod todo;
pub use item::{Ended, Reopened};
mod palette;
mod picker;
mod project;
mod project_head;
mod settings;
mod viewer;

/// A backtick written by `gh`, not by the ibid: `parts::with_commands` shows it as it came, without
/// opening a command. Only inside the sentences of the GitHub read.
pub(crate) const GH_TICK: char = '\u{E000}';

fn gh_text(t: &str) -> String {
    t.replace('`', &GH_TICK.to_string())
}

strings! {
    // sidebar
    brand: "ibid", "ibid";
    chat: "Chat", "Chat";
    inbox: "Notas sem projeto", "Notes without a project";
    projects: "Projetos", "Projects";
    sidebar: "Barra lateral", "Sidebar";
    open_sidebar: "Abrir a barra lateral", "Open the sidebar";
    open_sidebar_unread: "Abrir a barra lateral: issues e PRs não lidos", "Open the sidebar: issues and PRs not read";
    close_sidebar: "Fechar a barra lateral", "Close the sidebar";
    hide_sidebar: "Recolher a barra lateral", "Collapse the sidebar";
    show_sidebar: "Mostrar a barra lateral", "Show the sidebar";
    show_sidebar_unread: "Mostrar a barra lateral: issues e PRs não lidos", "Show the sidebar: issues and PRs not read";
    // the writing field
    placeholder: "Escreva uma nota", "Write a note";
    attach: "Anexar", "Attach";
    attach_title: "Anexar imagens", "Attach images";
    images: "Imagens", "Images";
    image: "Imagem", "Image";
    remove_image: "Remover imagem", "Remove image";
    not_attached: "Não anexado", "Not attached";
    drop_here: "Solte para anexar à nota", "Drop to attach to the note";
    hash: "#", "#";
    at: "@", "@";
    hint_project: "projeto", "project";
    hint_person: "pessoa", "person";
    shift_enter: "Shift ↵", "Shift ↵";
    hint_newline: "nova linha", "new line";
    send: "Enviar", "Send";
    enter: "↵", "↵";
    // what the field could not save; the text stays in the field
    not_saved: "Não salva", "Not saved";
    project_not_created: "Projeto não criado", "Project not created";
    person_not_created: "Pessoa não criada", "Person not created";
    store_no_answer: "o banco de notas não respondeu. O texto continua no campo; Enter tenta de novo.", "the notes database did not respond. The text stays in the field; Enter tries again.";
    create_no_answer: "o banco de notas não respondeu", "the notes database did not respond";
    not_shown: "Salva, mas não exibida", "Saved, not shown";
    cancel_read: "Cancelar anexo", "Cancel";
    closing: "Salvando a nota; a janela fecha em seguida.", "Saving the note; the window closes right after.";
    load_failed: "O banco de notas não respondeu ao carregar as notas. O ibid tenta de novo a cada minuto.", "The notes database did not respond when loading the notes. ibid tries again every minute.";
    not_done: "Não feito", "Not done";
    internal_error: "um erro do ibid interrompeu o trabalho; tente de novo", "an ibid error interrupted the work; try again";
    reload_no_answer: "o banco de notas não respondeu ao recarregar", "the notes database did not respond when reloading";
    name_empty: "O nome não pode ficar vazio.", "The name cannot be empty.";
    name_reserved: "Esse nome é reservado.", "That name is reserved.";
    project_taken: "Já existe um projeto com esse nome.", "A project with that name already exists.";
    person_taken: "Já existe uma pessoa com esse nome.", "A person with that name already exists.";
    name_invalid: "O nome não pode começar com # nem com @, nem ter aspas ou quebra de linha.", "The name cannot start with # or @, or have quotes or line breaks.";
    popup_list: "Sugestões para marcar", "Suggestions to tag";
    // `#` and `@` list: "Issues em notas", with the name as recorded after it
    issues_in: "Issues em", "Issues in";
    pulls_in: "PRs em", "PRs in";
    // empty chat
    empty_title: "Escreva como você escreveria no Slack", "Write the way you would in Slack";
    empty_body:
        "O ibid salva a nota e organiza o que ela diz em decisões, tarefas, dúvidas, fatos e ideias. Quando uma nota contradiz outra, ele mostra o que mudou.",
        "ibid saves the note and organizes what it says into decisions, tasks, questions, facts and ideas. When a note contradicts another, it shows what changed.";
    example_before: "mudamos pra sqlite, o ", "we moved to sqlite, ";
    example_person: "@João", "@João";
    example_middle: " revê até sexta ", " reviews it by Friday ";
    example_project: "#notas", "#notas";
    tag_project: " marca um projeto, issue ou PR. ", " tags a project, issue or PR. ";
    tag_person: " marca uma pessoa. Sem marcar nada também funciona.", " tags a person. Tagging nothing works too.";
    // database that does not open
    error_tag: "Erro", "Error";
    fatal_title: "Não foi possível abrir o banco de notas", "The notes database could not be opened";
    fatal_not_a_database:
        "O arquivo existe, mas o SQLite não conseguiu lê-lo. O ibid não alterou nem apagou nada.",
        "The file exists, but SQLite could not read it. ibid did not change or delete anything.";
    fatal_other:
        "O SQLite não conseguiu abrir o arquivo. Confira se a pasta existe e se é possível escrever nela.",
        "SQLite could not open the file. Check that the folder exists and that it can be written to.";
    fatal_newer:
        "O banco foi criado por uma versão mais nova do ibid. Instale essa versão para abri-lo. O ibid não alterou nada.",
        "The database was created by a newer version of ibid. Install that version to open it. ibid did not change anything.";
    fatal_already_open_title:
        "O ibid já está aberto em outra janela",
        "ibid is already open in another window";
    fatal_already_open:
        "Feche esta janela e use a que já está aberta.",
        "Close this window and use the one already open.";
    close_window: "Fechar", "Close";
    fatal_no_data_dir:
        "O ibid não encontrou onde salvar o banco de notas neste computador. Defina a variável de ambiente IBID_DB com o caminho de um arquivo e abra o ibid de novo.",
        "ibid found no place to save the notes database on this computer. Set the IBID_DB environment variable to the path of a file and open ibid again.";
    try_again: "Tentar de novo", "Try again";
    open_folder: "Abrir a pasta", "Open the folder";
    copy_error: "Copiar o erro", "Copy the error";
    // message flow
    today: "Hoje", "Today";
    yesterday: "Ontem", "Yesterday";
    not_organized: "Não organizada", "Not organized";
    organized: "Organizada", "Organized";
    organizing: "Organizando", "Organizing";
    queued: "Na fila", "Queued";
    question_tag: "Pergunta", "Question";
    answer_in_text: "Escrever resposta", "Write an answer";
    open_result: "abrir", "open";
    open_new: "ver a nova", "see the new one";
    undone: "Itens excluídos", "Items deleted";
    dismiss: "Descartar", "Dismiss";
    answer_placeholder: "Escreva a resposta", "Write your answer";
    answer_send: "Responder", "Send";
    esc: "Esc", "Esc";
    hint_back_to_options: "voltar às opções", "back to the options";
    you_answered_label: "Você respondeu:", "You answered:";
    undo: "Desfazer", "Undo";
    restore: "Restaurar", "Restore";
    delete_item: "Excluir", "Delete";
    delete_note: "Excluir a nota", "Delete the note";
    item_deleted: "Item excluído", "Item deleted";
    item_not_deleted: "Não excluído", "Not deleted";
    item_not_restored: "Não restaurado", "Not restored";
    ctrl_z: "Ctrl Z", "Ctrl Z";
    undo_not_done: "Não excluída", "Not deleted";
    see_note: "Ver a nota", "See the note";
    answer_not_saved: "Resposta não salva", "Answer not saved";
    answer_no_answer: "o banco de notas não respondeu. A resposta continua no campo; Enter tenta de novo.", "the notes database did not respond. The answer stays in the field; Enter tries again.";
    nothing_to_undo: "não há itens para excluir", "there are no items to delete";
    nothing_to_redo: "não há itens para restaurar", "there are no items to restore";
    redo_not_done: "Não restaurada", "Not restored";
    note_gone: "a nota não existe mais", "the note no longer exists";
    note_changed: "a nota mudou; tente de novo", "the note changed; try again";
    question_dismissed: "pergunta descartada", "question dismissed";
    preview_failed: "Não foi possível ver o que será apagado junto.", "Could not check what would be deleted with it.";
    more_actions: "Mais ações", "More actions";
    purge_menu: "Apagar definitivamente…", "Delete permanently…";
    purge_title: "Apagar esta nota definitivamente?", "Delete this note permanently?";
    purge_reading: "Vendo o que será apagado junto com a nota.", "Checking what will be deleted with it.";
    cancel: "Cancelar", "Cancel";
    purge_confirm: "Apagar definitivamente", "Delete permanently";
    not_purged: "Não apagada", "Not deleted permanently";
    purge_no_answer: "o banco de notas não respondeu. A nota continua.", "the notes database did not respond. The note stays.";
    saved_no_items: "Salva sem itens", "Saved with no items";
    items_in_deleted_project: "Itens num projeto excluído", "Items in a deleted project";
    jump_latest: "Ir para a última", "Jump to latest";
    // GitHub (the ibid only reads) and the banners of the whole app
    host_reading: "Lendo issues e PRs do GitHub", "Reading GitHub issues and PRs";
    host_try: "Tentar de novo", "Try again";
    host_not_read: "Issues e PRs não lidos", "Issues and PRs not read";
    host_details: "Ver detalhes", "See details";
    host_broke: "Um erro do ibid interrompeu a leitura. Tente de novo.", "An ibid error interrupted the read. Try again.";
    no_gh_items: "Sem issues e PRs: o gh não está instalado.", "No issues or PRs: gh is not installed.";
    see_settings_github: "Veja em Configurações › GitHub.", "See Settings › GitHub.";
    no_repos_items: "Sem issues e PRs: nenhum repositório vinculado a um projeto.", "No issues or PRs: no repository is linked to a project.";
    banner_not_configured: "Nenhum modelo configurado. As notas são salvas, mas não organizadas.", "No model is set up. The notes are saved, not organized.";
    banner_no_answer: "O modelo não respondeu. As notas são salvas e organizadas quando ele voltar a responder.", "The model did not respond. The notes are saved and get organized when it responds again.";
    banner_offline: "Sem rede. As notas são salvas e organizadas quando a rede voltar.", "No network. The notes are saved and get organized when the network comes back.";
    try_now: "Tentar agora", "Try now";
    meta_sep: " · ", " · ";
    list_sep: ", ", ", ";
    removed_sign: "−", "−";
    added_sign: "+", "+";
    // Cancel the organizing of a note (board 08)
    cancel_organizing: "Cancelar", "Cancel";
    cancelling: "Cancelando…", "Canceling…";
    you_cancelled: "você cancelou", "you canceled";
    organize: "Organizar", "Organize";
    heard_cancelled: "Organização cancelada", "Organizing canceled";
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Core refuses a project named as the reserved one is shown, in every language: its list
    /// must follow the label.
    #[test]
    fn the_inbox_label_is_a_reserved_project_name_in_every_language() {
        for lang in [Lang::Pt, Lang::En] {
            let label = T(lang).inbox();
            assert!(
                ibid_core::model::reserved_project_name(label),
                "{label:?} is not reserved in core"
            );
        }
    }

    /// Texts that are the same in both languages on purpose: names, keys and symbols.
    const SAME: &[&str] = &[
        "f2",
        "hex_label",
        "tab_key",
        "brand",
        "chat",
        "hash",
        "at",
        "shift_enter",
        "enter",
        "esc",
        "ctrl_z",
        "example_person",
        "example_project",
        "meta_sep",
        "list_sep",
        "removed_sign",
        "added_sign",
        "section_github",
        "ctrl_s",
        "up_down",
        "ctrl_enter",
        "ctrl_k",
        "tab",
        "backspace",
        "left_right",
    ];

    const FORBIDDEN: &[&str] = &[
        "sincroniz",
        "importar",
        "afirmaç",
        "estrutur",
        "caixa de entrada",
    ];

    /// Only in the window's texts (the code has `ImportError`): the stem, in any form.
    const FORBIDDEN_VISIBLE: &[&str] = &["import", "sincroniz"];

    /// The same in English: GitHub is only read, nothing suggests the ibid writes there.
    const FORBIDDEN_EN: &[&str] = &["sync", "upload", "push", "import"];

    /// Stems of a refresh, per language. Free for a list shown in ibid («Atualizar», «atualizado há 2 min») and
    /// for «desatualizado»; forbidden with GitHub's things as their object (`suggests_writing`).
    const REFRESH_PT: &[&str] = &["atualiz"];
    const REFRESH_EN: &[&str] = &["refresh", "updat"];

    /// What the refresh must not take as its object: the issues, PRs and repositories, or GitHub.
    const GITHUB_THINGS: &[&str] = &[
        "issue",
        "issues",
        "pr",
        "prs",
        "repositório",
        "repositórios",
        "repository",
        "repositories",
        "github",
    ];

    /// A text that says «atualizar issues/PRs/repositório» or "refresh the repository": it suggests
    /// the ibid writes to GitHub.
    fn suggests_writing(text: &str, stems: &[&str]) -> bool {
        let lower = text.to_lowercase().replace("desatualizad", "");
        stems.iter().any(|stem| lower.contains(stem))
            && lower
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| GITHUB_THINGS.contains(&word))
    }

    /// British spellings and the wrong word for a program's reply: English is American, and a
    /// program gives a "response" (an "answer" is only the person's reply).
    const BRITISH_EN: &[&str] = &["colour", "cancell", "organis", "out of date", "'s answer"];

    fn env(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect();
        move |k| {
            vars.iter()
                .find(|(name, _)| name == k)
                .map(|(_, v)| v.clone())
        }
    }

    #[test]
    fn language_comes_from_the_locale() {
        assert_eq!(lang_from_env(env(&[("LANG", "pt_BR.UTF-8")])), Lang::Pt);
        assert_eq!(lang_from_env(env(&[("LANG", "en_US.UTF-8")])), Lang::En);
        assert_eq!(lang_from_env(env(&[])), Lang::En);
        assert_eq!(lang_from_env(env(&[("LANG", "ptx")])), Lang::En);
        assert_eq!(lang_from_env(env(&[("LANG", "PT_BR.UTF-8")])), Lang::Pt);
        assert_eq!(lang_from_env(env(&[("LANG", "pt")])), Lang::Pt);
        assert_eq!(lang_from_env(env(&[("LANG", "pt@euro")])), Lang::Pt);
        assert_eq!(lang_from_env(env(&[("LANG", "C")])), Lang::En);
        assert_eq!(
            lang_from_env(env(&[("LC_ALL", "en_US.UTF-8"), ("LANG", "pt_BR.UTF-8")])),
            Lang::En
        );
        assert_eq!(
            lang_from_env(env(&[("LC_ALL", "pt_PT.UTF-8"), ("LANG", "en_US.UTF-8")])),
            Lang::Pt
        );
        assert_eq!(
            lang_from_env(env(&[
                ("LC_MESSAGES", "pt_BR.UTF-8"),
                ("LANG", "en_US.UTF-8")
            ])),
            Lang::Pt
        );
        assert_eq!(
            lang_from_env(env(&[("LC_ALL", ""), ("LANG", "pt_BR.UTF-8")])),
            Lang::Pt
        );
    }

    #[test]
    fn every_text_exists_in_both_languages_and_differs_unless_listed() {
        for (name, pt, en) in ALL
            .iter()
            .chain(project::ALL)
            .chain(project_head::ALL)
            .chain(palette::ALL)
            .chain(picker::ALL)
            .chain(new_project::ALL)
            .chain(item::ALL)
            .chain(settings::ALL)
            .chain(color::ALL)
            .chain(viewer::ALL)
            .chain(deleted::ALL)
            .chain(history::ALL)
            .chain(todo::ALL)
        {
            assert!(
                !pt.trim().is_empty() && !en.trim().is_empty(),
                "{name} is empty"
            );
            assert_eq!(pt == en, SAME.contains(name), "{name}: «{pt}» / «{en}»");
        }
        let (pt, en) = (
            T(Lang::Pt).folder_not_opened("/tmp/ação"),
            T(Lang::En).folder_not_opened("/tmp/ação"),
        );
        assert!(pt.ends_with("/tmp/ação") && en.ends_with("/tmp/ação") && pt != en);
        for name in SAME {
            assert!(
                ALL.iter()
                    .chain(project::ALL)
                    .chain(project_head::ALL)
                    .chain(palette::ALL)
                    .chain(picker::ALL)
                    .chain(new_project::ALL)
                    .chain(item::ALL)
                    .chain(settings::ALL)
                    .chain(color::ALL)
                    .chain(viewer::ALL)
                    .chain(history::ALL)
                    .chain(todo::ALL)
                    .any(|(n, _, _)| n == name),
                "SAME cites {name}, which does not exist"
            );
        }
    }

    #[test]
    fn days_times_and_dates_read_as_in_the_boards() {
        use chrono::{NaiveDate, NaiveTime};
        let d = |m, day| NaiveDate::from_ymd_opt(2026, m, day).unwrap();
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        let today = d(12, 18);
        assert_eq!(pt.day(today, today), "Hoje · 18/12");
        assert_eq!(pt.day(d(12, 17), today), "Ontem · 17/12");
        assert_eq!(pt.day(d(12, 2), today), "Qua · 02/12");
        assert_eq!(en.day(today, today), "Today · Dec 18");
        assert_eq!(en.day(d(12, 2), today), "Wed · Dec 2");
        assert_eq!(
            pt.day(NaiveDate::from_ymd_opt(2025, 12, 30).unwrap(), today),
            "Ter · 30/12/2025"
        );
        let t = NaiveTime::from_hms_opt(14, 2, 0).unwrap();
        assert_eq!((pt.time(t), en.time(t)), ("14h02".into(), "14:02".into()));
        assert_eq!(pt.due(d(12, 25), today), "até sex 25/12");
        assert_eq!(en.due(d(12, 25), today), "due Fri, Dec 25");
        let next_year = NaiveDate::from_ymd_opt(2027, 1, 15).unwrap();
        assert_eq!(pt.due(next_year, today), "até 15/01/2027");
        assert_eq!(
            pt.due(d(12, 26), today),
            "até 26/12",
            "8 days: only the date"
        );
        assert_eq!(
            pt.due(d(12, 10), today),
            "venceu em 10/12",
            "overdue: only the date"
        );
        assert_eq!(en.due(d(12, 26), today), "due Dec 26");
        assert_eq!(en.due(d(12, 10), today), "overdue since Dec 10");
        assert_eq!(pt.due(today, today), "até hoje");
        assert_eq!(en.due(d(12, 19), today), "due tomorrow");
        assert_eq!(kind_name(Lang::En, ClaimKind::Question), "Open question");
        assert_eq!(
            en.saved_as(ClaimKind::Question),
            "Saved as an open question"
        );
        assert_eq!(pt.concluded_on(d(12, 3), today), "Concluída em 03/12");
        let old = [(ClaimKind::Decision, d(12, 2))];
        assert_eq!(pt.replaces(&old, today), "substitui a decisão de 02/12");
        assert_eq!(en.replaces(&old, today), "replaces the decision from Dec 2");
        assert_eq!(
            pt.concludes(&[(ClaimKind::Fact, d(12, 2))], today),
            "conclui o fato de 02/12"
        );
        assert_eq!(pt.replaces(&[old[0], old[0]], today), "substitui 2 itens");
        assert_eq!(pt.saved_as(ClaimKind::Fact), "Salva como fato");
        assert_eq!(en.saved_as(ClaimKind::Idea), "Saved as an idea");
        assert_eq!(pt.concluded(ClaimKind::Task), "Concluiu uma tarefa");
        assert_eq!(pt.show_more(9), "Mostrar mais 9 itens");
        assert_eq!(pt.show_more(1), "Mostrar mais 1 item");
        assert_eq!(pt.show_all(412), "Mostrar tudo (412 linhas)");
        assert_eq!(pt.via("claude", "sonnet"), "Sonnet via Claude Code");
        assert_eq!(en.via("claude", "opus"), "Opus via Claude Code");
        assert_eq!(pt.via("opencode", "gpt-5"), "gpt-5 via OpenCode");
        assert_eq!(
            pt.via("claude", "claude-sonnet-5-5"),
            "claude-sonnet-5-5 via Claude Code"
        );
        for f in [
            StructureFailure::ProviderUnavailable,
            StructureFailure::Timeout,
            StructureFailure::InvalidResponse,
            StructureFailure::Internal,
        ] {
            assert_ne!(pt.failure(f, None), en.failure(f, None));
        }
        let gone = StructureFailure::ProviderUnavailable;
        assert_eq!(
            pt.failure(gone, Some("claude")),
            "sem resposta do Claude Code"
        );
        assert_eq!(
            en.failure(StructureFailure::Timeout, Some("claude")),
            "no response from Claude Code"
        );
        assert_eq!(pt.failure(gone, None), "o modelo não está disponível");
        assert_eq!(
            pt.failure(StructureFailure::InvalidResponse, Some("claude")),
            "a resposta do modelo não pôde ser lida"
        );
        assert_eq!(
            pt.failure(StructureFailure::Internal, Some("claude")),
            "um erro do ibid interrompeu a organização"
        );
        let cancelled = StructureFailure::Cancelled;
        assert_eq!(pt.failure(cancelled, Some("claude")), "você cancelou");
        assert_eq!(en.failure(cancelled, None), "you canceled");
    }

    #[test]
    fn the_project_colour_reads_as_on_board_projeto_03() {
        use ibid_core::model::ProjectColor;
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        let names: Vec<_> = ProjectColor::ALL.map(|c| pt.color_name(c)).into();
        assert_eq!(
            names,
            [
                "Padrão", "Âmbar", "Oliva", "Musgo", "Verde", "Turquesa", "Anil", "Violeta",
                "Ameixa"
            ]
        );
        let names: Vec<_> = ProjectColor::ALL.map(|c| en.color_name(c)).into();
        assert_eq!(
            names,
            [
                "Default", "Amber", "Olive", "Moss", "Green", "Teal", "Indigo", "Violet", "Plum"
            ]
        );
        assert_eq!(
            pt.color_said("api", ProjectColor::Indigo),
            "Cor de api: anil"
        );
        assert_eq!(
            en.color_said("api", ProjectColor::Indigo),
            "api color: indigo"
        );
        assert_eq!(
            pt.change_icon_color_of("api"),
            "Trocar a cor do ícone de api"
        );
        assert_eq!(
            en.change_icon_color_of("api"),
            "Change the icon color of api"
        );
        assert_eq!(pt.icon_color_of("api"), "Cor do ícone de api");
        assert_eq!(en.icon_color_of("api"), "Icon color of api");
        assert_eq!(
            (pt.project_kind(true), pt.project_kind(false)),
            (
                "projeto com repositório do GitHub",
                "projeto sem repositório"
            )
        );
        for c in ProjectColor::ALL {
            assert_ne!(pt.color_name(c), en.color_name(c), "{c:?}");
        }
    }

    #[test]
    fn organizing_counts_seconds_as_in_boards_01_and_07() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        assert_eq!(pt.organizing_for(3, false), "Organizando · 3 s");
        assert_eq!(pt.organizing_for(12, true), "Ainda organizando · 12 s");
        assert_eq!(en.organizing_for(12, true), "Still organizing · 12 s");
        assert_eq!(pt.queued(), "Na fila");
        assert_eq!(en.seconds(4), "4 s");
    }

    #[test]
    fn attached_images_read_as_in_board_07() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        let mb = 1024 * 1024;
        assert_eq!(pt.images_hint(2, mb * 14 / 10), "2 imagens · 1,4 MB");
        assert_eq!(en.images_hint(2, mb * 14 / 10), "2 images · 1.4 MB");
        assert_eq!(pt.images_hint(1, 812 * 1024), "1 imagem · 812 KB");
        assert_eq!(pt.images_hint(1, 70), "1 imagem · 1 KB");
        assert_eq!(pt.images_hint(1, 999 * 1024), "1 imagem · 999 KB");
        assert_eq!(pt.images_hint(1, 999 * 1024 + 1), "1 imagem · 1,0 MB");
        assert_eq!(pt.images_hint(1, mb), "1 imagem · 1,0 MB");
        assert_eq!(pt.images_hint(3, 20 * mb), "3 imagens · 20,0 MB");
        assert_eq!(pt.reading_images(1), "Anexando 1 imagem");
        assert_eq!(pt.reading_images(2), "Anexando 2 imagens");
        assert_eq!(en.reading_images(1), "Attaching 1 image");
        let pdf = Some("relatorio-final-v3.pdf");
        let not_image = Why::Image(ImageError::NotAnImage);
        assert_eq!(
            pt.not_attached_why(pdf, 1, Some(not_image)),
            "relatorio-final-v3.pdf: só imagens por enquanto"
        );
        assert_eq!(
            en.not_attached_why(pdf, 1, Some(not_image)),
            "relatorio-final-v3.pdf: images only for now"
        );
        assert_eq!(
            pt.not_attached_why(pdf, 3, Some(not_image)),
            "3 arquivos: só imagens por enquanto"
        );
        assert_eq!(pt.not_attached_why(pdf, 3, None), "3 arquivos não entraram");
        assert_eq!(
            en.not_attached_why(pdf, 3, None),
            "3 files were not attached"
        );
        assert_eq!(
            pt.not_attached_why(
                Some("foto.heic"),
                1,
                Some(Why::Image(ImageError::Unsupported))
            ),
            "foto.heic: só png, jpg, gif ou webp por enquanto"
        );
        assert_eq!(
            pt.not_attached_why(Some("ação 11.png"), 1, Some(Why::TooMany)),
            "ação 11.png: no máximo 10 imagens por nota"
        );
        assert_eq!(
            pt.not_attached_why(None, 1, Some(Why::Image(ImageError::TooBig))),
            "A imagem colada: passa de 20 MB, o limite de cada imagem"
        );
        assert_eq!(
            pt.images_not_read(1),
            "A imagem foi salva; o modelo não a leu."
        );
        assert_eq!(
            pt.images_not_read(2),
            "As imagens foram salvas; o modelo não as leu."
        );
    }

    #[test]
    fn a_file_name_is_shown_on_one_readable_line() {
        let why = Why::Image(ImageError::NotAnImage);
        let pt = T(Lang::Pt);
        assert_eq!(
            pt.not_attached_why(Some("nota\nfalsa\u{202e}fdp.exe"), 1, Some(why)),
            "nota\u{fffd}falsa\u{fffd}fdp.exe: só imagens por enquanto"
        );
        let long = "relatório-trimestral-da-cooperativa-de-água-viva-2027-final-v3.pdf";
        let shown = pt.not_attached_why(Some(long), 1, Some(why));
        let name = shown.split(": ").next().unwrap();
        assert_eq!(name.chars().count(), 40);
        assert!(name.starts_with("relatório-trimestr") && name.ends_with("2027-final-v3.pdf"));
        assert!(name.contains('…'));
    }

    #[test]
    fn the_list_of_hash_and_at_reads_as_in_board_07() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        assert_eq!(pt.create_project("relat"), "Criar o projeto «relat»");
        assert_eq!(pt.create_person("jo"), "Criar a pessoa «jo»");
        assert_eq!(
            pt.no_match_hash("relat"),
            "Nenhum projeto, issue ou PR com «relat»."
        );
        assert_eq!(en.create_project("relat"), "Create project “relat”");
    }

    #[test]
    fn the_project_list_reads_as_in_board_09() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        assert_eq!(pt.no_project_with("relat"), "Nenhum projeto com «relat».");
        assert_eq!(en.no_project_with("relat"), "No project with “relat”.");
        assert_eq!(
            pt.leaves_which(&["notas", "api"]),
            "Este item está em notas e em api. De qual projeto ele sai?"
        );
        assert_eq!(
            en.leaves_which(&["notas", "api"]),
            "This item is in notas and api. Which project does it leave?"
        );
        assert_eq!(
            pt.leaves_which(&["notas", "api", "infra"]),
            "Este item está em notas, em api e em infra. De qual projeto ele sai?"
        );
        assert_eq!(pt.leaves_and_goes("api"), "Sai de api e vai para");
        assert_eq!(en.leaves_and_goes("api"), "Leaves api and goes to");
        assert_eq!(
            pt.still_in("Notas sem projeto"),
            "o item continua em Notas sem projeto"
        );
        assert_eq!(en.still_in("notas"), "the item is still in notas");
        // The 8 s «Desfazer» is not confused with the note's «Desfazer», on the same card.
        assert_eq!(pt.item_not_undone(), "Não desfeito");
        assert_eq!(pt.moved_to("api"), "movido para api");
        assert_eq!(en.moved_to("api"), "moved to api");
    }

    #[test]
    fn texts_follow_the_wording_rules() {
        use chrono::NaiveDate;
        let d = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let mut built: Vec<(String, String, String)> = Vec::new();
        let both = |f: &dyn Fn(&T) -> String| (f(&T(Lang::Pt)), f(&T(Lang::En)));
        let mut add = |name: &str, f: &dyn Fn(&T) -> String| {
            let (pt, en) = both(f);
            built.push((name.into(), pt, en));
        };
        for k in [
            ClaimKind::Decision,
            ClaimKind::Task,
            ClaimKind::Question,
            ClaimKind::Fact,
            ClaimKind::Idea,
        ] {
            add("saved_as", &|t| t.saved_as(k));
            add("concluded", &|t| t.concluded(k));
            add("replaces", &|t| t.replaces(&[(k, d)], today));
            add("concludes", &|t| t.concludes(&[(k, d)], today));
        }
        for f in [
            StructureFailure::ProviderUnavailable,
            StructureFailure::Timeout,
            StructureFailure::InvalidResponse,
            StructureFailure::Internal,
        ] {
            add("failure", &|t| t.failure(f, None));
            add("failure", &|t| t.failure(f, Some("claude")));
        }
        add("saved_items", &|t| t.saved_items(12));
        add("via", &|t| t.via("claude", "sonnet"));
        add("change_icon_color_of", &|t| {
            t.change_icon_color_of("migração")
        });
        add("icon_color_of", &|t| t.icon_color_of("migração"));
        for c in ibid_core::model::ProjectColor::ALL {
            add("color_name", &|t| t.color_name(c));
            add("color_said", &|t| t.color_said("migração", c));
        }
        for k in [ClaimKind::Task, ClaimKind::Fact] {
            add("superseded_on", &|t| t.superseded_on(k, d, today));
        }
        add("concluded_on", &|t| t.concluded_on(d, today));
        add("show_more", &|t| t.show_more(9));
        add("write_in", &|t| t.write_in("água viva"));
        add("created_on", &|t| t.created_on(d, today));
        add("no_items_body", &|t| t.no_items_body("#\"água viva\""));
        add("show_all", &|t| t.show_all(412));
        add("due", &|t| t.due(d, today));
        add("in_projects", &|t| t.in_projects("notas"));
        add("folder_not_opened", &|t| t.folder_not_opened("/tmp/ação"));
        add("open_in_project", &|t| t.open_in_project(1));
        add("open_in_project", &|t| t.open_in_project(3));
        add("with_note", &|t| t.with_note("Mais ações", "às 14h32"));
        add("with_item", &|t| t.with_item("Mover", "Rever a migração"));
        add("host_more_not_read", &|t| t.host_more_not_read(2));
        add("create_project", &|t| t.create_project("relat"));
        add("create_person", &|t| t.create_person("jo"));
        add("no_match_hash", &|t| t.no_match_hash("relat"));
        add("no_match_at", &|t| t.no_match_at("jo"));
        add("images_hint", &|t| t.images_hint(2, 1_468_006));
        add("reading_images", &|t| t.reading_images(2));
        add("image_note", &|t| t.image_note(2));
        add("images_not_read", &|t| t.images_not_read(1).into());
        add("images_not_read", &|t| t.images_not_read(2).into());
        for why in [
            Why::Image(ImageError::NotAnImage),
            Why::Image(ImageError::Unsupported),
            Why::Image(ImageError::Empty),
            Why::Image(ImageError::TooBig),
            Why::TooMany,
            Why::Unreadable,
            Why::NoDialog,
        ] {
            add("not_attached_why", &|t| {
                t.not_attached_why(None, 1, Some(why))
            });
            add("not_attached_why", &|t| t.not_attached_why(None, 3, None));
            add("not_attached_why", &|t| {
                t.not_attached_why(Some("ação.pdf"), 3, Some(why))
            });
        }
        {
            use crate::health::ProviderHealth;
            use ibid_core::ports::HostError;
            let since = chrono::DateTime::parse_from_rfc3339("2026-12-18T17:20:00Z")
                .unwrap()
                .to_utc();
            let at = NaiveTime::from_hms_opt(14, 35, 0).unwrap();
            let back = [
                (ClaimKind::Task, "revisar a migração".to_owned()),
                (ClaimKind::Decision, "não é só a rede".to_owned()),
            ];
            for (items, images, n) in [(0, 0, 0), (1, 1, 1), (3, 2, 2)] {
                add("purge_body", &|t| t.purge_body(items, images, &back[..n]));
            }
            add("purge_body", &|t| t.purge_body(1, 0, &back[1..]));
            for p in ["claude", "opencode", "cursor"] {
                add("banner_missing", &|t| t.banner_missing(p));
                add("missing_hint", &|t| t.missing_hint(p));
                add("banner_logged_out", &|t| t.banner_logged_out(Some(p)));
            }
            add("banner_logged_out", &|t| t.banner_logged_out(None));
            for h in [
                ProviderHealth::Offline { since },
                ProviderHealth::LoggedOut { since },
                ProviderHealth::NoAnswer { since },
            ] {
                add("retried", &|t| t.retried(at, &h));
            }
            add("offline_since", &|t| t.offline_since(at));
            add("no_answer_since", &|t| t.no_answer_since(at));
            for k in [ClaimKind::Decision, ClaimKind::Task, ClaimKind::Fact] {
                add("undo_blocked", &|t| t.undo_blocked(k, false));
                add("undo_blocked", &|t| t.undo_blocked(k, true));
            }
            add("undo_blocked_any", &|t| t.undo_blocked_any().into());
            add("redo_blocked", &|t| t.redo_blocked(false).into());
            add("redo_blocked", &|t| t.redo_blocked(true).into());
            add("undo_awaits_answer", &|t| t.undo_awaits_answer().into());
            add("holds_again", &|t| t.holds_again(&["migração"]));
            add("holds_again", &|t| t.holds_again(&["migração", "ação"]));
            let repo: RepoRef = "cooperativa-sul/site".parse().unwrap();
            let errors = [
                HostError::Unavailable,
                HostError::CannotRun,
                HostError::NotFound,
                HostError::Timeout,
                HostError::Offline,
                HostError::RateLimited,
                HostError::Renamed {
                    now: "cooperativa-sul/site-novo".into(),
                },
                HostError::BadResponse,
                HostError::Failed(String::new()),
                HostError::Failed("não deu".into()),
            ];
            for e in &errors {
                add("host_sentence", &|t| {
                    t.host_sentence("cooperativa-sul/site", e)
                });
                add("host_sentence_in", &|t| {
                    t.host_sentence_in("cooperativa-sul/site", e, Some("site"))
                });
                let failed = [(repo.clone(), e.clone())];
                add("host_label", &|t| t.host_label(&failed, 2));
                add("host_note", &|t| t.host_note(&failed, &[], None));
            }
            add("questions_waiting", &|t| t.questions_waiting(1));
            add("todo_count", &|t| t.todo_count(1));
            add("todo_count", &|t| t.todo_count(2));
            for g in ibid_core::usecases::TodoGroup::ALL {
                add("todo_group", &|t| t.todo_group(g).into());
            }
            add("questions_waiting", &|t| t.questions_waiting(2));
            for m in [0, 5, 90, 3000] {
                add("host_read", &|t| t.host_read(m, "ontem"));
                add("repo_read", &|t| t.repo_read(m, "ontem"));
            }
            add("installed_v", &|t| {
                t.installed_v(Some("2.1.4 (Claude Code)"))
            });
            add("installed_v", &|t| t.installed_v(None));
            add("repo_failed", &|t| {
                t.repo_failed("às 14h20", Some("às 13h08"), &HostError::Timeout)
            });
            add("repo_failed", &|t| {
                t.repo_failed("às 14h20", None, &HostError::Timeout)
            });
            add("repo_failed", &|t| {
                t.repo_failed("às 14h20", Some("às 13h08"), &HostError::NotFound)
            });
            for b in [0, 4_404_019, 50_331_648] {
                add("db_size", &|t| t.db_size(b));
            }
            // The project page.
            for n in [1, 3] {
                add("completed_n", &|t| t.completed_n(n));
                add("left_unorganized_n", &|t| t.left_unorganized_n(n));
                add("items_n", &|t| t.items_n(n));
                add("closed_this_week", &|t| t.closed_this_week(n));
            }
            for (i, p) in [(4, 2), (1, 0), (0, 1)] {
                add("open_on_host", &|t| t.open_on_host(i, p));
            }
            for k in [
                ClaimKind::Decision,
                ClaimKind::Task,
                ClaimKind::Question,
                ClaimKind::Fact,
                ClaimKind::Idea,
            ] {
                add("section_title", &|t| t.section_title(k).to_owned());
                add("replaced_n", &|t| t.replaced_n(2, k));
                add("undone_n", &|t| t.undone_n(1, k));
                add("show_more_of", &|t| t.show_more_of(6, k));
                add("show_more_of", &|t| t.show_more_of(1, k));
            }
            add("show_more_items", &|t| t.show_more_items(50));
            add("show_more_items", &|t| t.show_more_items(1));
            add("show_more_host", &|t| t.show_more_host(50));
            add("show_more_host", &|t| t.show_more_host(1));
            add("replaces_from", &|t| {
                t.replaces_from(ClaimKind::Decision, "02/12")
            });
            add("replaced_by", &|t| {
                t.replaced_by("Lançamento passa para março")
            });
            add("undone_on", &|t| {
                t.undone_on(
                    ClaimKind::Fact,
                    chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap(),
                    chrono::NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
                )
            });
            add("left_unorganized", &|t| {
                t.left_unorganized("orçamento da Locaweb chegou")
            });
            add("not_read_yet_of", &|t| {
                t.not_read_yet_of("cooperativa-sul/site")
            });
            add("list_is_from", &|t| t.list_is_from("hoje, 13h08"));
            for open in [Some(412), None] {
                for repo in [None, Some("cooperativa-sul/site")] {
                    add("showing_recent", &|t| t.showing_recent(300, open, repo));
                }
            }
            for (kind, state) in [
                (HostItemKind::Issue, HostState::Open),
                (HostItemKind::Issue, HostState::Closed),
                (HostItemKind::PullRequest, HostState::Merged),
            ] {
                let mut item = crate::sample::host_item("cooperativa-sul/site#43", kind, "Título");
                item.state = state;
                add("host_row_name", &|t| t.host_row_name(&item));
            }
            add("items_read", &|t| t.items_read(12, "hoje"));
            add("items_read", &|t| t.items_read(600, "17/12"));
            add("see_settings_github", &|t| {
                t.see_settings_github().to_owned()
            });
            add("switch_note", &|t| t.switch_note("sonnet"));
            add("first_chosen", &|t| t.first_chosen("claude", "sonnet"));
            add("no_network_read_at", &|t| t.no_network_read_at("às 14h18"));
            // The project list that moves an item.
            add("no_project_with", &|t| t.no_project_with("relat"));
            add("already_leaves", &|t| t.already_leaves("água viva"));
            for how in [
                Ended::Replaced,
                Ended::Moved,
                Ended::Completed,
                Ended::Undone,
            ] {
                for day in [None, Some(d)] {
                    add("ended", &|t| t.ended(how, ClaimKind::Fact, day, today));
                    add("ended", &|t| t.ended(how, ClaimKind::Task, day, today));
                }
            }
            for k in [ClaimKind::Fact, ClaimKind::Decision] {
                add("tag_replaced", &|t| t.tag_replaced(k));
                add("tag_undone", &|t| t.tag_undone(k));
            }
            add("leaves_which", &|t| t.leaves_which(&["notas", "api"]));
            add("leaves_which", &|t| {
                t.leaves_which(&["notas", "api", "água viva"])
            });
            add("leaves_and_goes", &|t| t.leaves_and_goes("api"));
            add("still_in", &|t| t.still_in("Notas sem projeto"));
            add("moved_to", &|t| t.moved_to("api"));
            add("move_undone_to", &|t| {
                t.move_undone_to(&["notas".into(), "api".into()])
            });
            add("failed_because", &|t| {
                t.failed_because(t.not_moved(), &t.still_in("Notas sem projeto"))
            });
            add("project_created", &|t| t.project_created("relat"));
            // The item panel.
            let mut pr = crate::sample::host_item(
                "cooperativa-sul/site#43",
                HostItemKind::PullRequest,
                "Remove o Google Analytics",
            );
            let at = chrono::NaiveDate::from_ymd_opt(2026, 12, 17)
                .unwrap()
                .and_hms_opt(19, 2, 0)
                .unwrap();
            add("panel_label", &|t| t.panel_label("Tarefa"));
            add("steps_n", &|t| t.steps_n(8));
            add("was_due", &|t| t.was_due(d, today));
            add("sent_on", &|t| t.sent_on(at, today));
            add("who_host_at", &|t| t.who_host_at(at, today));
            add("who_host_at", &|t| {
                t.who_host_at(today.and_hms_opt(14, 2, 0).unwrap(), today)
            });
            add("waits_answer", &|t| t.waits_answer("muda para onde?"));
            add("step_asked", &|t| t.step_asked("muda para onde?"));
            add("step_answered", &|t| t.step_answered("só em api"));
            add("step_replaced", &|t| t.step_replaced("migração"));
            add("step_completed", &|t| t.step_completed(None));
            add("step_completed", &|t| t.step_completed(Some("ação")));
            add("step_moved", &|t| t.step_moved("api", "notas, água viva"));
            for what in [Reopened::Completion, Reopened::Replacement, Reopened::Move] {
                add("step_reopened", &|t| t.step_reopened(what).into());
            }
            for k in [ClaimKind::Task, ClaimKind::Fact] {
                add("earlier_back", &|t| t.earlier_back(k));
                add("step_reactivated", &|t| t.step_reactivated(k));
                add("state_tag_in_effect", &|t| t.state_tag_in_effect(k));
                add("state_tip_in_effect", &|t| t.state_tip_in_effect(k).into());
                add("not_in_effect_instead", &|t| t.not_in_effect_instead(k));
                add("step_replaced_by", &|t| t.step_replaced_by(k, "migração"));
                add("step_undone", &|t| t.step_undone(k));
                add("step_redone", &|t| t.step_redone(k));
            }
            for state in [HostState::Open, HostState::Merged, HostState::Closed] {
                pr.state = state;
                add("cite", &|t| t.cite(&pr));
                add("closed_state", &|t| t.closed_state(&pr).into());
                add("cited_closed", &|t| t.cited_closed(&pr, at, today));
            }
            pr.kind = HostItemKind::Issue;
            add("cited_closed", &|t| t.cited_closed(&pr, at, today));
            add("closed_state", &|t| t.closed_state(&pr).into());
        }
        for n in [1, 12] {
            add("items_of", &|t| {
                t.items_of("Maria Fernanda", &n.to_string())
            });
            add("person_items", &|t| t.person_items(n));
            add("results", &|t| t.results(n));
        }
        add("section_count", &|t| t.section_count("Itens", "46"));
        add("total", &|t| t.total(200, true));
        add("results_over", &|t| t.results_over());
        add("nothing_with", &|t| t.nothing_with("orçamento hostgator"));
        // «Novo projeto» and «Vincular repositórios».
        for n in [0, 1, 3] {
            add("create_n", &|t| t.create_n(n));
            add("link_n", &|t| t.link_n(n));
            add("filter_repos", &|t| t.filter_repos(n));
            add("repos_n", &|t| t.repos_n(n));
            add("chosen", &|t| t.chosen(n));
            add("more_repos", &|t| t.more_repos(n));
        }
        add("name_help_tag", &|t| t.name_help_tag("#reforma"));
        add("project_exists", &|t| t.project_exists("api"));
        add("go_to", &|t| t.go_to("api"));
        add("n_of", &|t| t.n_of(2, 81));
        for (n, total) in [(2, 3), (1, 1)] {
            add("open_image", &|t| t.open_image(n, total));
            add("image_n", &|t| t.image_n(n, total));
        }
        add("no_repo_with", &|t| t.no_repo_with("sede-nova"));
        add("tried_at", &|t| {
            t.tried_at(NaiveTime::from_hms_opt(14, 20, 0).unwrap())
        });
        add("already_named", &|t| t.already_named("api"));
        add("link_to", &|t| t.link_to("api"));
        add("copy_command", &|t| t.copy_command("gh auth login"));
        add("model_of", &|t| t.model_of("claude"));
        add("models_more", &|t| t.models_more(342));
        for n in [1, 2] {
            add("repos_not_read", &|t| t.repos_not_read(n));
        }
        {
            use ibid_core::usecases::{ImportError, RepoError};
            let errors = [
                HostError::Unavailable,
                HostError::CannotRun,
                HostError::NotFound,
                HostError::Timeout,
                HostError::Offline,
                HostError::RateLimited,
                HostError::Renamed {
                    now: "cooperativa-sul/site-novo".into(),
                },
                HostError::BadResponse,
                HostError::Cancelled,
                HostError::Failed("falhou".into()),
            ];
            for n in [1, 2, 6] {
                add("unlink_n", &|t| t.unlink_n(n));
                add("link_and_unlink", &|t| t.link_and_unlink(n, 1));
                add("not_created_n", &|t| t.not_created_n(n));
                add("not_linked_n", &|t| t.not_linked_n(n));
                add("not_unlinked_n", &|t| t.not_unlinked_n(n));
                add("these_repos", &|t| t.these_repos(n).to_owned());
                add("repos_not_found", &|t| t.repos_not_found(n).to_owned());
                add("made_summary", &|t| t.made_summary(n, 1));
                add("changes_n", &|t| t.changes_n(n, 1));
                add("link_summary", &|t| t.link_summary([n, n, n, n], n));
                for e in &errors {
                    add("unread_why", &|t| {
                        t.unread_why(e, "cooperativa-sul/site", n)
                    });
                    let ie = ImportError::Read(e.clone());
                    add("fail_why", &|t| t.fail_why(&ie, n));
                }
                for ie in [
                    ImportError::NameTaken,
                    ImportError::Repo(RepoError::NotAProject),
                    ImportError::Repo(RepoError::Inbox),
                    ImportError::Repo(RepoError::Excluded),
                    ImportError::CreatedNotRead(
                        ibid_core::ids::EntityId::new(chrono::DateTime::UNIX_EPOCH),
                        ibid_core::ports::StoreError::NotFound,
                    ),
                    ImportError::Repo(RepoError::Store(ibid_core::ports::StoreError::NotFound)),
                ] {
                    add("fail_why", &|t| t.fail_why(&ie, n));
                    add("fail_reason", &|t| t.fail_reason(&ie));
                }
            }
            for e in &errors {
                add("host_reason", &|t| t.host_reason(e));
            }
            add("renamed_mark", &|t| {
                t.renamed_mark("cooperativa-sul/site-novo")
            });
            add("already_linked_to", &|t| t.already_linked_to("api", &[]));
            let day = chrono::NaiveDate::from_ymd_opt(2025, 2, 6).unwrap();
            for n in [1, 144] {
                add("notes_that_day", &|t| t.notes_that_day(n));
            }
            add("notes_from", &|t| t.notes_from(day));
            add("long_date", &|t| t.long_date(day));
            for m in 1..=12 {
                add("bar_mark", &|t| {
                    t.bar_mark(ibid_core::history::Mark::Month {
                        month: m,
                        year: Some(2025),
                    })
                });
            }
            add("already_linked_to", &|t| {
                t.already_linked_to("api", &["site".into(), "notas".into()])
            });
        }
        let fixed = ALL
            .iter()
            .chain(project::ALL)
            .chain(project_head::ALL)
            .chain(palette::ALL)
            .chain(picker::ALL)
            .chain(new_project::ALL)
            .chain(item::ALL)
            .chain(settings::ALL)
            .chain(color::ALL)
            .chain(viewer::ALL)
            .chain(deleted::ALL)
            .chain(history::ALL)
            .chain(todo::ALL)
            .map(|(n, pt, en)| (n.to_string(), pt.to_string(), en.to_string()));
        for (name, pt, en) in fixed.chain(built) {
            // The permanent state is «excluído» / "deleted"; «desfazer» / "undo" names only the
            // immediate undo (the card's button, the 8 s after an action, the undo of a
            // completion or of a replacement).
            if !IMMEDIATE_UNDO.contains(&name.as_str()) {
                for text in [&pt, &en] {
                    let lower = text.to_lowercase();
                    for word in UNDO_WORDS {
                        assert!(!lower.contains(word), "{name}: «{text}» says «{word}»");
                    }
                }
            }
            let lower = pt.to_lowercase();
            for word in FORBIDDEN.iter().chain(FORBIDDEN_VISIBLE) {
                assert!(!lower.contains(word), "{name}: «{pt}» uses «{word}»");
            }
            assert!(
                !suggests_writing(&pt, REFRESH_PT),
                "{name}: «{pt}» suggests writing"
            );
            let lower = en.to_lowercase();
            for word in FORBIDDEN_EN.iter().chain(BRITISH_EN) {
                assert!(!lower.contains(word), "{name}: «{en}» uses «{word}»");
            }
            assert!(
                !suggests_writing(&en, REFRESH_EN),
                "{name}: «{en}» suggests writing"
            );
            // One quote style: «…» in Portuguese, “…” in English (`#"…"` is the hash syntax).
            for text in [&pt, &en] {
                let mut parts = text.split("#\"");
                let head = parts.next().unwrap_or_default();
                let rest = parts.map(|p| p.split_once('"').map_or(p, |(_, after)| after));
                for part in std::iter::once(head).chain(rest) {
                    assert!(!part.contains('"'), "{name}: straight quote in «{text}»");
                }
            }
            for text in [&pt, &en] {
                assert!(!text.contains('!'), "{name}: no exclamation mark: «{text}»");
                // Nothing in the window sends the person to the terminal to change the ibid: the
                // settings stay in the window itself.
                for sub in IBID_SUBCOMMANDS {
                    assert!(
                        !text.contains(&format!("ibid {sub}")),
                        "{name}: ibid command in the window: «{text}»"
                    );
                }
            }
        }
    }

    /// The words of undoing and redoing, which never name the permanent state.
    const UNDO_WORDS: &[&str] = &["desfe", "desfaz", "refaz", "refeit", "undo", "redo"];

    /// The texts of the immediate undo, which keep its words.
    const IMMEDIATE_UNDO: &[&str] = &[
        "undo",
        "undo_not_done",
        "nothing_to_undo",
        "item_not_undone",
        "move_undone",
        "move_undone_to",
        // «Não dá para desfazer.»: the permanent delete cannot be undone.
        "purge_body",
    ];

    /// The commands of the `ibid` command line (crates/cli).
    const IBID_SUBCOMMANDS: &[&str] = &[
        "project",
        "note",
        "log",
        "retry",
        "undo",
        "redo",
        "answer",
        "dismiss",
        "show",
        "search",
        "purge",
        "providers",
        "config",
        "github",
        "repos",
    ];

    #[test]
    fn no_other_source_file_uses_the_forbidden_words() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![src];
        let mut seen = 0;
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("i18n.rs")
                {
                    seen += 1;
                    let text = std::fs::read_to_string(&path).unwrap().to_lowercase();
                    for word in FORBIDDEN {
                        assert!(!text.contains(word), "{} uses «{word}»", path.display());
                    }
                    for line in text.lines() {
                        assert!(
                            !suggests_writing(line, REFRESH_PT),
                            "{} suggests writing: «{line}»",
                            path.display()
                        );
                    }
                }
            }
        }
        assert!(seen > 3, "read the files of src: {seen}");
    }

    #[test]
    fn a_refresh_is_free_for_a_list_but_not_for_githubs_things() {
        for ok in [
            "Atualizar",
            "atualizado há 12 min",
            "Atualizando…",
            "Atualizar: precisa de login no gh",
            "Issue 14 foi fechada: 2 notas podem estar desatualizadas",
            "Refresh",
            "updated 12 min ago",
            "Refreshing…",
        ] {
            let stems = [REFRESH_PT, REFRESH_EN].concat();
            assert!(!suggests_writing(ok, &stems), "{ok}");
        }
        for bad in [
            "Atualizar issues e PRs",
            "atualizando o repositório",
            "Refresh the repository",
            "Updating GitHub issues",
        ] {
            let stems = [REFRESH_PT, REFRESH_EN].concat();
            assert!(suggests_writing(bad, &stems), "{bad}");
        }
    }

    #[test]
    fn provider_sentences_in_english_follow_the_cause() {
        use crate::health::ProviderHealth;
        let en = T(Lang::En);
        let pt = T(Lang::Pt);
        let since = chrono::DateTime::parse_from_rfc3339("2026-12-18T17:20:00Z")
            .unwrap()
            .to_utc();
        let at = NaiveTime::from_hms_opt(14, 35, 0).unwrap();
        assert_eq!(
            en.banner_no_answer(),
            "The model did not respond. The notes are saved and get organized when it responds again."
        );
        assert_eq!(
            en.banner_missing("claude"),
            "Claude Code is not installed on this computer. The notes are saved, not organized."
        );
        assert_eq!(en.no_answer_since(at), "no response since 14:35");
        for (h, p, e) in [
            (
                ProviderHealth::Offline { since },
                "Tentado às 14h35: continua sem rede.",
                "Tried at 14:35: still no network.",
            ),
            (
                ProviderHealth::LoggedOut { since },
                "Tentado às 14h35: continua sem login.",
                "Tried at 14:35: still logged out.",
            ),
            (
                ProviderHealth::NoAnswer { since },
                "Tentado às 14h35: continua sem resposta.",
                "Tried at 14:35: still no response.",
            ),
        ] {
            assert_eq!(pt.retried(at, &h), p);
            assert_eq!(en.retried(at, &h), e);
        }
    }

    #[test]
    fn github_sentences_only_ever_say_read() {
        let errors = [
            HostError::Unavailable,
            HostError::CannotRun,
            HostError::NotFound,
            HostError::Timeout,
            HostError::Offline,
            HostError::RateLimited,
            HostError::Renamed {
                now: "cooperativa-sul/site-novo".into(),
            },
            HostError::BadResponse,
            HostError::Failed("erro de migração".into()),
        ];
        let words = [
            "atualiz",
            "sincroniz",
            "envi",
            "import",
            "refresh",
            "sync",
            "updat",
            "fetch",
            "push",
            "send",
            "upload",
        ];
        let item = crate::sample::host_item(
            "cooperativa-sul/site-institucional-da-cooperativa-2027#14",
            HostItemKind::Issue,
            "Formulário de adesão",
        );
        let repo: RepoRef = "cooperativa-sul/site".parse().unwrap();
        for lang in [Lang::Pt, Lang::En] {
            let tr = T(lang);
            let mut all: Vec<String> = errors
                .iter()
                .flat_map(|e| {
                    let failed = [(repo.clone(), e.clone())];
                    [
                        tr.host_sentences(&failed),
                        tr.host_label(&failed, 1),
                        tr.host_note(&failed, &[], Some("às 14h18".into())),
                        tr.questions_waiting(2),
                    ]
                })
                .collect();
            all.extend([0, 2, 90, 2000].map(|m| tr.host_read(m, "17/12")));
            all.extend([
                tr.host_reading().into(),
                tr.host_try().into(),
                tr.host_not_read().into(),
                tr.host_broke().into(),
                tr.no_gh_items().into(),
                tr.no_repos_items().into(),
                tr.stale_tag(&item, 2, false),
            ]);
            for text in &all {
                // «desatualizadas» says the note may be out of date; it is no refresh.
                let low = text.to_lowercase().replace("desatualizad", "");
                assert!(!words.iter().any(|w| low.contains(w)), "{text}");
                assert!(!text.contains('!'), "{text}");
            }
        }
        let tr = T(Lang::Pt);
        let offline = [(repo.clone(), HostError::Offline)];
        assert_eq!(tr.host_label(&offline, 1), "O GitHub não respondeu");
        assert_eq!(tr.host_read(2, "17/12"), "Issues e PRs lidos há 2 min");
        assert_eq!(
            tr.host_read(25 * 60, "17/12"),
            "Issues e PRs lidos em 17/12"
        );
        assert_eq!(
            tr.host_note(&offline, &[], Some("às 14h18".into())),
            "Não foi possível ler cooperativa-sul/site: o GitHub não respondeu. Confira a internet e tente de novo. Lidos pela última vez às 14h18."
        );
        assert_eq!(
            tr.host_sentences(&[(repo.clone(), HostError::CannotRun)]),
            "Não foi possível ler cooperativa-sul/site: o gh foi encontrado, mas não pôde ser rodado. Confira a instalação com `gh --version`."
        );
        let other: RepoRef = "cooperativa-sul/api".parse().unwrap();
        let third: RepoRef = "cooperativa-sul/app".parse().unwrap();
        let mixed = [
            (repo.clone(), HostError::Offline),
            (other.clone(), HostError::Unavailable),
            (third, HostError::Offline),
        ];
        assert_eq!(
            tr.host_sentences(&mixed),
            "Não foi possível ler cooperativa-sul/site e cooperativa-sul/app: o GitHub não respondeu. Confira a internet e tente de novo. Não foi possível ler cooperativa-sul/api: o gh está sem login. Rode `gh auth login` e tente de novo."
        );
        assert_eq!(tr.host_label(&mixed, 3), "Issues e PRs não lidos");
        assert_eq!(tr.questions_waiting(2), "2 perguntas aguardando");
        assert_eq!(tr.questions_waiting(1), "1 pergunta aguardando");
        assert_eq!(T(Lang::En).questions_waiting(2), "2 questions waiting");
        assert_eq!(T(Lang::En).questions_waiting(1), "1 question waiting");
        // Renamed and not found: what happened and where to link the new one, in the window («Vincular
        // outro», in the project header). Unlinking does not exist: no sentence says to do that.
        let renamed = [(
            repo.clone(),
            HostError::Renamed {
                now: "cooperativa-sul/site-novo".into(),
            },
        )];
        assert_eq!(
            tr.host_sentences(&renamed),
            "Não foi possível ler cooperativa-sul/site: ele mudou de nome para cooperativa-sul/site-novo. No projeto dele, em «Vincular outro», marque cooperativa-sul/site-novo e desmarque cooperativa-sul/site."
        );
        assert_eq!(
            T(Lang::En).host_sentences(&renamed),
            "Could not read cooperativa-sul/site: it was renamed to cooperativa-sul/site-novo. In its project, under “Link another”, mark cooperativa-sul/site-novo and unmark cooperativa-sul/site."
        );
        let missing = [(repo.clone(), HostError::NotFound)];
        assert_eq!(
            tr.host_sentences(&missing),
            "Não foi possível ler cooperativa-sul/site: o repositório não existe ou a sua conta não tem acesso. Se ele mudou de lugar, no projeto dele, em «Vincular outro», marque o novo e desmarque este."
        );
        assert_eq!(
            T(Lang::En).host_sentences(&missing),
            "Could not read cooperativa-sul/site: the repository does not exist or your account has no access. If it moved, in its project, under “Link another”, mark the new one and unmark this one."
        );
        let linked = [(repo.clone(), "notas".to_owned())];
        assert_eq!(
            tr.host_sentences_in(&missing, &linked),
            "Não foi possível ler cooperativa-sul/site: o repositório não existe ou a sua conta não tem acesso. Se ele mudou de lugar, no projeto «notas», em «Vincular outro», marque o novo e desmarque este."
        );
        assert_eq!(
            T(Lang::En).host_sentences_in(&missing, &linked),
            "Could not read cooperativa-sul/site: the repository does not exist or your account has no access. If it moved, in the project “notas”, under “Link another”, mark the new one and unmark this one."
        );
        assert_eq!(
            tr.no_repos_linked(),
            "Nenhum repositório vinculado. Para vincular, abra um projeto e escolha «Vincular repositório do GitHub»."
        );
        assert_eq!(
            T(Lang::En).no_repos_linked(),
            "No repository linked. To link one, open a project and choose “Link a GitHub repository”."
        );
        // Only the network and the delay «did not answer».
        assert_eq!(
            tr.repo_failed("às 18h00", Some("às 16h48"), &HostError::NotFound),
            "não lido às 18h00 · lido às 16h48"
        );
        assert_eq!(
            T(Lang::En).repo_failed("at 18:00", Some("at 16:48"), &HostError::RateLimited),
            "not read at 18:00 · read at 16:48"
        );
        assert_eq!(
            tr.repo_failed("às 18h00", None, &HostError::Unavailable),
            "não lido às 18h00"
        );
        assert_eq!(
            tr.repo_failed("às 14h20", Some("às 13h08"), &HostError::Timeout),
            "não respondeu às 14h20 · lido às 13h08"
        );
        assert_eq!(
            tr.host_label(&[(other, HostError::RateLimited)], 3),
            "2 de 3 repositórios lidos"
        );
        assert_eq!(
            tr.stale_tag(&item, 2, false),
            "Issue 14 foi fechada: 2 notas podem estar desatualizadas"
        );
        assert_eq!(
            tr.stale_tag(&item, 1, false),
            "Issue 14 foi fechada: 1 nota pode estar desatualizada"
        );
    }
}
