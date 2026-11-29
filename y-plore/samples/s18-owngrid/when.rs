//! Today, as the date ranges need it. Days are counted from 1601-01-01, a
//! Monday, as a `FILETIME` counts.

use y_plore::model::civil_from_days;
use y_plore::ui::local_minutes;

use crate::groups::When;
use crate::rows::DAY;

/// 1601-01-01 to 1970-01-01.
const TO_1970: i64 = 134_774;

/// The local day of a `FILETIME`.
pub fn local_day(filetime: i64) -> i64 {
    local_minutes(filetime).map_or(0, |minutes| minutes / 1440)
}

/// Now, as a `FILETIME`.
pub fn now() -> i64 {
    let epoch = TO_1970 * DAY;
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(epoch, |since| epoch + (since.as_nanos() / 100) as i64)
}

/// The starts of the ranges around `today`.
fn ranges(today: i64) -> When {
    let (_, month, day) = civil_from_days(today - TO_1970);
    let first = today - (day - 1);
    let length_before = |first: i64| civil_from_days(first - 1 - TO_1970).2;
    let mut january = first;
    for _ in 1..month {
        january -= length_before(january);
    }
    When {
        today,
        month: first,
        last_month: first - length_before(first),
        year: january,
    }
}

pub fn today() -> When {
    ranges(local_day(now()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ranges_of_a_day_in_march() {
        // 2024-03-15: 19 797 days after 1970-01-01.
        let today = 19_797 + TO_1970;
        assert_eq!(civil_from_days(19_797), (2024, 3, 15));
        let found = ranges(today);
        assert_eq!(civil_from_days(found.month - TO_1970), (2024, 3, 1));
        assert_eq!(civil_from_days(found.last_month - TO_1970), (2024, 2, 1));
        assert_eq!(civil_from_days(found.year - TO_1970), (2024, 1, 1));
    }
}
