//! Days of the proleptic Gregorian calendar, from the year 1 to the year 9999.

use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Date {
    days: i32, // from 0001-01-01, which is day 1
}

pub fn is_leap(y: i32) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

pub fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if is_leap(y) => 29,
        _ => 28,
    }
}

fn days_before_year(y: i32) -> i32 {
    let y = y - 1;
    y * 365 + y / 4 - y / 100 + y / 400
}

fn days_before_month(y: i32, m: u32) -> i32 {
    (1..m).map(|k| days_in_month(y, k) as i32).sum()
}

pub const MIN_DAYS: i32 = 1;
pub const MAX_DAYS: i32 = 3652059; // 9999-12-31

impl Date {
    /// The day, or why there is none, as the calendar says.
    pub fn new(y: i64, m: i64, d: i64) -> Result<Date, String> {
        if !(1..=9999).contains(&y) {
            return Err(format!("year {} is out of range", y));
        }
        if !(1..=12).contains(&m) {
            return Err("month must be in 1..12".to_string());
        }
        if d < 1 || d > days_in_month(y as i32, m as u32) as i64 {
            return Err("day is out of range for month".to_string());
        }
        let (y, m) = (y as i32, m as u32);
        Ok(Date { days: days_before_year(y) + days_before_month(y, m) + d as i32 })
    }

    pub fn ymd(y: i32, m: u32, d: u32) -> Date {
        Date::new(y as i64, m as i64, d as i64).expect("a day of the calendar")
    }

    pub fn from_days(days: i32) -> Option<Date> {
        if (MIN_DAYS..=MAX_DAYS).contains(&days) {
            Some(Date { days })
        } else {
            None
        }
    }

    pub fn days(&self) -> i32 {
        self.days
    }

    /// Read as YYYY-MM-DD.
    pub fn parse(text: &str) -> Result<Date, String> {
        let b = text.as_bytes();
        let ok = b.len() == 10 && b[4] == b'-' && b[7] == b'-'
            && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
        if !ok {
            return Err(format!("Invalid isoformat string: {}", crate::text::repr(text)));
        }
        let n = |s: &str| s.parse::<i64>().unwrap();
        Date::new(n(&text[0..4]), n(&text[5..7]), n(&text[8..10]))
    }

    pub fn to_ymd(&self) -> (i32, u32, u32) {
        // from the ordinal: years of 400, 100, 4 and 1
        let mut n = self.days - 1;
        let n400 = n / 146097;
        n %= 146097;
        let mut n100 = n / 36524;
        n %= 36524;
        let n4 = n / 1461;
        n %= 1461;
        let mut n1 = n / 365;
        n %= 365;
        let mut year = n400 * 400 + n100 * 100 + n4 * 4 + n1 + 1;
        if n1 == 4 || n100 == 4 {
            // the last day of a leap year
            year -= 1;
            return (year, 12, 31);
        }
        let _ = (&mut n100, &mut n1);
        let mut month = 1;
        while n >= days_in_month(year, month) as i32 {
            n -= days_in_month(year, month) as i32;
            month += 1;
        }
        (year, month, n as u32 + 1)
    }

    pub fn year(&self) -> i32 {
        self.to_ymd().0
    }

    pub fn month(&self) -> u32 {
        self.to_ymd().1
    }

    pub fn day(&self) -> u32 {
        self.to_ymd().2
    }

    /// 1 for Monday to 7 for Sunday.
    pub fn isoweekday(&self) -> u32 {
        ((self.days + 6) % 7 + 1) as u32
    }

    pub fn plus_days(&self, n: i64) -> Result<Date, String> {
        let days = self.days as i64 + n;
        if days < MIN_DAYS as i64 || days > MAX_DAYS as i64 {
            return Err("date value out of range".to_string());
        }
        Ok(Date { days: days as i32 })
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (y, m, d) = self.to_ymd();
        write!(f, "{:04}-{:02}-{:02}", y, m, d)
    }
}

/// Today, by the clock of this machine, in UTC.
pub fn today() -> Date {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Date::ymd(1970, 1, 1).plus_days((secs / 86400) as i64).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar() {
        for (y, m, d) in [(1, 1, 1), (2026, 11, 2), (2024, 2, 29), (2000, 12, 31), (1900, 3, 1), (9999, 12, 31)] {
            let day = Date::ymd(y, m, d);
            assert_eq!(day.to_ymd(), (y, m, d));
        }
        assert_eq!(Date::ymd(2026, 11, 2).isoweekday(), 1);
        assert_eq!(Date::ymd(2026, 11, 15).isoweekday(), 7);
        assert_eq!(Date::parse("2026-13-01").unwrap_err(), "month must be in 1..12");
        assert_eq!(Date::parse("2026-02-30").unwrap_err(), "day is out of range for month");
        assert_eq!(Date::parse("0000-01-01").unwrap_err(), "year 0 is out of range");
        let mut d = Date::ymd(1999, 1, 1);
        for _ in 0..3000 {
            let (y, m, dd) = d.to_ymd();
            assert_eq!(Date::ymd(y, m, dd), d);
            d = d.plus_days(1).unwrap();
        }
    }
}
