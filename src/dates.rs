//! Calendar arithmetic on whole days, counted from 1 January 1970.

pub type Day = i64;

/// Year, month from 1, day from 1.
pub fn from_civil(year: i64, month: i64, day: i64) -> Day {
    // Counting years from March puts the leap day last.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

pub fn to_civil(day: Day) -> (i64, i64, i64) {
    let day = day + 719_468;
    let era = day.div_euclid(146_097);
    let of_era = day.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (year + era * 400 + i64::from(month <= 2), month, of_year - (153 * shifted + 2) / 5 + 1)
}

/// 0 is Monday.
pub fn weekday(day: Day) -> i64 {
    (day + 3).rem_euclid(7)
}

pub fn month_length(year: i64, month: i64) -> i64 {
    let (next_year, next) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    from_civil(next_year, next, 1) - from_civil(year, month, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agrees_with_known_dates() {
        assert_eq!(from_civil(1970, 1, 1), 0);
        assert_eq!(from_civil(2000, 3, 1), 11_017);
        // Tuesday.
        assert_eq!(weekday(from_civil(2026, 12, 29)), 1);
        assert_eq!((month_length(2024, 2), month_length(2100, 2), month_length(2026, 12)), (29, 28, 31));
    }

    #[test]
    fn every_day_converts_back() {
        for day in -40_000..60_000 {
            let (year, month, date) = to_civil(day);
            assert_eq!(from_civil(year, month, date), day);
        }
    }
}
