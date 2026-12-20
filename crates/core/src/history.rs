//! The chat's scroll bar over the whole history: how many notes each day has, and the pure rules
//! that map a point of the bar to a note and back. The bar is measured in notes, not in calendar
//! time: the thumb moves evenly through the notes, and a quiet month takes little room.

use chrono::{Datelike, NaiveDate};

/// How many notes were sent on a day (in the person's time zone).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayCount {
    pub day: NaiveDate,
    pub notes: usize,
}

/// Every note of the history.
pub fn total(days: &[DayCount]) -> usize {
    days.iter().map(|d| d.notes).sum()
}

/// How many notes were sent before `day`.
pub fn before(days: &[DayCount], day: NaiveDate) -> usize {
    days.iter()
        .take_while(|d| d.day < day)
        .map(|d| d.notes)
        .sum()
}

/// Where note number `index` (0 is the oldest) sits on the bar, from 0 (top) to 1 (bottom).
pub fn fraction(days: &[DayCount], index: f32) -> f32 {
    match total(days) {
        0 => 0.0,
        n => (index / n as f32).clamp(0.0, 1.0),
    }
}

/// The note at a point of the bar: its day, how many notes that day has, and how many notes come
/// before the day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub day: NaiveDate,
    pub notes: usize,
    pub before: usize,
}

/// The note at `at` (0 is the top of the bar, 1 the bottom); `None` for an empty history.
pub fn point(days: &[DayCount], at: f32) -> Option<Point> {
    let n = total(days);
    let last = n.checked_sub(1)?;
    let index = ((at.clamp(0.0, 1.0) * n as f32) as usize).min(last);
    let mut seen = 0;
    days.iter().find_map(|d| {
        let p = Point {
            day: d.day,
            notes: d.notes,
            before: seen,
        };
        seen += d.notes;
        (index < seen).then_some(p)
    })
}

/// What a mark of the bar names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// A month, with its year where the year changes (and on the first mark).
    Month {
        month: u32,
        year: Option<i32>,
    },
    Year(i32),
    /// The newest note is from today: the bottom of the bar.
    Today,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
    /// From 0 (top) to 1 (bottom), as `fraction`.
    pub at: f32,
    pub mark: Mark,
}

/// The marks of the bar: one per month, or one per year when the months are more than `max` (and
/// every few years when even those are), and «hoje» at the bottom when the newest note is from
/// `today`. A mark closer than `min_gap` to the one above it (or to «hoje») is left out, so labels
/// never overlap.
pub fn ticks(days: &[DayCount], today: NaiveDate, max: usize, min_gap: f32) -> Vec<Tick> {
    let n = total(days);
    if n == 0 || max == 0 {
        return vec![];
    }
    let today_mark = days.last().is_some_and(|d| d.day == today);
    let room = max - usize::from(today_mark);
    // Where each month (or year) starts: (at, year, month).
    let starts = |key: fn(NaiveDate) -> (i32, u32)| {
        let mut out: Vec<(f32, i32, u32)> = Vec::new();
        let mut seen = 0usize;
        for d in days {
            let (y, m) = key(d.day);
            if out.last().is_none_or(|&(_, ly, lm)| (ly, lm) != (y, m)) {
                out.push((seen as f32 / n as f32, y, m));
            }
            seen += d.notes;
        }
        out
    };
    let months = starts(|d| (d.year(), d.month()));
    let by_month = months.len() <= room;
    let mut picked = if by_month {
        months
    } else {
        let years = starts(|d| (d.year(), 0));
        let every = years.len().div_ceil(room.max(1));
        years.into_iter().step_by(every).collect()
    };
    let mut kept: Vec<(f32, i32, u32)> = Vec::new();
    for p in picked.drain(..) {
        if kept.last().is_none_or(|k| p.0 - k.0 >= min_gap) {
            kept.push(p);
        }
    }
    if today_mark {
        kept.retain(|k| 1.0 - k.0 >= min_gap);
    }
    let mut out: Vec<Tick> = Vec::new();
    let mut last_year = None;
    for (at, year, month) in kept {
        let mark = if by_month {
            Mark::Month {
                month,
                year: (last_year != Some(year)).then_some(year),
            }
        } else {
            Mark::Year(year)
        };
        last_year = Some(year);
        out.push(Tick { at, mark });
    }
    if today_mark {
        out.push(Tick {
            at: 1.0,
            mark: Mark::Today,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn day(s: &str, notes: usize) -> DayCount {
        DayCount { day: d(s), notes }
    }

    /// 10 notes in January, 144 on 6 February, 46 in March: 200 in all.
    fn winter() -> Vec<DayCount> {
        vec![
            day("2025-01-10", 6),
            day("2025-01-20", 4),
            day("2025-02-06", 144),
            day("2025-03-01", 30),
            day("2025-03-12", 16),
        ]
    }

    #[test]
    fn a_point_of_the_bar_names_the_note_by_count_not_by_calendar() {
        let days = winter();
        assert_eq!(total(&days), 200);
        // The top is the oldest note.
        assert_eq!(
            point(&days, 0.0),
            Some(Point {
                day: d("2025-01-10"),
                notes: 6,
                before: 0
            })
        );
        // Note 10 is the first of 6 February: 5% of the bar, though February starts a third of
        // the way through the calendar.
        assert_eq!(point(&days, 0.05).unwrap().day, d("2025-02-06"));
        assert_eq!(point(&days, 0.049).unwrap().day, d("2025-01-20"));
        // The middle of the bar is still that busy day.
        let mid = point(&days, 0.5).unwrap();
        assert_eq!((mid.day, mid.notes, mid.before), (d("2025-02-06"), 144, 10));
        // The bottom, and past it, is the newest day.
        assert_eq!(point(&days, 1.0).unwrap().day, d("2025-03-12"));
        assert_eq!(point(&days, 7.0).unwrap().day, d("2025-03-12"));
        assert_eq!(point(&days, -1.0).unwrap().day, d("2025-01-10"));
        assert_eq!(point(&[], 0.5), None);
    }

    #[test]
    fn fraction_and_point_agree_both_ways() {
        let days = winter();
        assert_eq!(before(&days, d("2025-02-06")), 10);
        assert_eq!(before(&days, d("2025-01-01")), 0);
        assert_eq!(before(&days, d("2026-01-01")), 200);
        for index in [0usize, 9, 10, 153, 154, 199] {
            let at = fraction(&days, index as f32);
            let p = point(&days, at).unwrap();
            assert!(
                p.before <= index && index < p.before + p.notes,
                "{index} → {at} → {p:?}"
            );
        }
        assert_eq!(fraction(&days, 400.0), 1.0);
        assert_eq!(fraction(&[], 3.0), 0.0);
    }

    #[test]
    fn ticks_are_one_per_month_with_the_year_where_it_changes_and_today_at_the_bottom() {
        let mut days = vec![day("2024-12-30", 50)];
        days.extend(winter());
        days.push(day("2025-03-20", 50));
        let today = d("2025-03-20");
        let ticks = ticks(&days, today, 8, 0.0);
        let marks: Vec<Mark> = ticks.iter().map(|t| t.mark).collect();
        assert_eq!(
            marks,
            vec![
                Mark::Month {
                    month: 12,
                    year: Some(2024)
                },
                Mark::Month {
                    month: 1,
                    year: Some(2025)
                },
                Mark::Month {
                    month: 2,
                    year: None
                },
                Mark::Month {
                    month: 3,
                    year: None
                },
                Mark::Today,
            ]
        );
        // February starts after the 50 + 10 notes before it.
        assert_eq!(ticks[2].at, 60.0 / 300.0);
        assert_eq!(ticks[4].at, 1.0);
        // Not from today: no «hoje».
        let other = super::ticks(&days, d("2025-04-01"), 8, 0.0);
        assert!(other.iter().all(|t| t.mark != Mark::Today));
    }

    #[test]
    fn many_months_become_years_and_many_years_every_few_years() {
        // Three years, one note a month: 36 months.
        let three: Vec<DayCount> = (2022..2025)
            .flat_map(|y| (1..=12).map(move |m| day(&format!("{y}-{m:02}-15"), 1)))
            .collect();
        let marks: Vec<Mark> = ticks(&three, d("2030-01-01"), 8, 0.0)
            .iter()
            .map(|t| t.mark)
            .collect();
        assert_eq!(
            marks,
            vec![Mark::Year(2022), Mark::Year(2023), Mark::Year(2024)]
        );
        // Twenty years: at most 8 marks, all of them years.
        let twenty: Vec<DayCount> = (2000..2020)
            .map(|y| day(&format!("{y}-06-01"), 1))
            .collect();
        let years = ticks(&twenty, d("2030-01-01"), 8, 0.0);
        assert!(years.len() <= 8, "{}", years.len());
        assert!(years.len() >= 4, "{}", years.len());
        assert_eq!(years[0].mark, Mark::Year(2000));
        assert!(years.iter().all(|t| matches!(t.mark, Mark::Year(_))));
    }

    #[test]
    fn marks_too_close_are_left_out_and_the_year_moves_to_the_next_one_kept() {
        // December has 1 note of 101: its mark and January's would touch.
        let days = vec![
            day("2024-12-31", 1),
            day("2025-01-02", 50),
            day("2025-02-02", 50),
        ];
        let ticks = ticks(&days, d("2025-02-02"), 8, 0.05);
        let marks: Vec<Mark> = ticks.iter().map(|t| t.mark).collect();
        assert_eq!(
            marks,
            vec![
                Mark::Month {
                    month: 12,
                    year: Some(2024)
                },
                Mark::Month {
                    month: 2,
                    year: Some(2025)
                },
                Mark::Today,
            ]
        );
        // A mark right above «hoje» gives way to it.
        let late = vec![day("2025-01-02", 99), day("2025-02-02", 1)];
        let marks: Vec<Mark> = super::ticks(&late, d("2025-02-02"), 8, 0.05)
            .iter()
            .map(|t| t.mark)
            .collect();
        assert_eq!(
            marks,
            vec![
                Mark::Month {
                    month: 1,
                    year: Some(2025)
                },
                Mark::Today
            ]
        );
        assert!(super::ticks(&[], d("2025-02-02"), 8, 0.05).is_empty());
    }
}
