use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{Error, Result};

pub fn parse_date_day(value: &str) -> Result<i64> {
    let date = value.split('T').next().unwrap_or(value);
    let mut parts = date.split('-');
    let year = parse_part(parts.next(), value)?;
    let month = parse_part(parts.next(), value)?;
    let day = parse_part(parts.next(), value)?;

    if parts.next().is_some() {
        return Err(Error::Time(format!("invalid date: {value}")));
    }

    Ok(days_from_civil(year, month, day))
}

fn parse_part(part: Option<&str>, source: &str) -> Result<i64> {
    part.ok_or_else(|| Error::Time(format!("invalid date: {source}")))?
        .parse::<i64>()
        .map_err(|_| Error::Time(format!("invalid date: {source}")))
}

pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let adjusted_year = year - i64::from(month <= 2);
    let era = adjusted_year.div_euclid(400);
    let year_of_era = adjusted_year - era * 400;
    let shifted_month = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;

    era * 146_097 + day_of_era - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);

    (year, month, day)
}

pub fn utc_days_now() -> Result<i64> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| Error::Time(format!("system clock precedes Unix epoch: {error}")))?;
    i64::try_from(elapsed.as_secs() / 86_400)
        .map_err(|_| Error::Time("system clock exceeds supported range".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_and_release_dates_round_trip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));

        let day = days_from_civil(2018, 10, 2);
        assert_eq!(civil_from_days(day), (2018, 10, 2));
    }
}
