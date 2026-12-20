//! The text of the chat's scroll bar: its marks, the bubble while dragging, and what the screen
//! reader hears after a jump.

use chrono::{Datelike, NaiveDate};
use ibid_core::history::Mark;

use super::{Lang, T};

strings! {
    bar_today: "hoje", "today";
}

const MONTHS_PT: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];
const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

impl T {
    /// A mark of the bar: «jan 2025», «fev», «2024», «hoje» / "Jan 2025", "Feb", "2024", "today".
    pub fn bar_mark(&self, mark: Mark) -> String {
        let short = |m: u32| -> String {
            let i = (m.clamp(1, 12) - 1) as usize;
            match self.0 {
                Lang::Pt => MONTHS_PT[i].chars().take(3).collect(),
                Lang::En => MONTHS_EN[i][..3].to_owned(),
            }
        };
        match mark {
            Mark::Month { month, year: None } => short(month),
            Mark::Month {
                month,
                year: Some(y),
            } => format!("{} {y}", short(month)),
            Mark::Year(y) => y.to_string(),
            Mark::Today => self.bar_today().to_owned(),
        }
    }

    /// The bubble's date: «6 de fevereiro de 2025» / "February 6, 2025".
    pub fn long_date(&self, d: NaiveDate) -> String {
        let m = d.month0() as usize;
        match self.0 {
            Lang::Pt => format!("{} de {} de {}", d.day(), MONTHS_PT[m], d.year()),
            Lang::En => format!("{} {}, {}", MONTHS_EN[m], d.day(), d.year()),
        }
    }

    /// The bubble's count: «144 notas neste dia» / "144 notes on this day".
    pub fn notes_that_day(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 nota neste dia".into(),
            (Lang::Pt, n) => format!("{n} notas neste dia"),
            (Lang::En, 1) => "1 note on this day".into(),
            (Lang::En, n) => format!("{n} notes on this day"),
        }
    }

    /// Said after the bar jumped: «Notas de 6 de fevereiro de 2025» / "Notes from February 6,
    /// 2025".
    pub fn notes_from(&self, d: NaiveDate) -> String {
        match self.0 {
            Lang::Pt => format!("Notas de {}", self.long_date(d)),
            Lang::En => format!("Notes from {}", self.long_date(d)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_reads_as_in_the_board_in_both_languages() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        let jan = Mark::Month {
            month: 1,
            year: Some(2025),
        };
        let feb = Mark::Month {
            month: 2,
            year: None,
        };
        assert_eq!(pt.bar_mark(jan), "jan 2025");
        assert_eq!(pt.bar_mark(feb), "fev");
        assert_eq!(
            pt.bar_mark(Mark::Month {
                month: 3,
                year: None
            }),
            "mar"
        );
        assert_eq!(en.bar_mark(jan), "Jan 2025");
        assert_eq!(en.bar_mark(feb), "Feb");
        assert_eq!(pt.bar_mark(Mark::Year(2024)), "2024");
        assert_eq!(pt.bar_mark(Mark::Today), "hoje");
        assert_eq!(en.bar_mark(Mark::Today), "today");
        let d = NaiveDate::from_ymd_opt(2025, 2, 6).unwrap();
        assert_eq!(pt.long_date(d), "6 de fevereiro de 2025");
        assert_eq!(en.long_date(d), "February 6, 2025");
        assert_eq!(pt.notes_that_day(144), "144 notas neste dia");
        assert_eq!(pt.notes_that_day(1), "1 nota neste dia");
        assert_eq!(en.notes_that_day(144), "144 notes on this day");
        assert_eq!(en.notes_that_day(1), "1 note on this day");
        assert_eq!(pt.notes_from(d), "Notas de 6 de fevereiro de 2025");
        assert_eq!(en.notes_from(d), "Notes from February 6, 2025");
    }
}
