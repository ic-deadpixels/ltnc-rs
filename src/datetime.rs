use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use std::time::Duration;

use crate::BarChoices;

pub fn get_datetime(timezone: &TimeZone) -> ZonedDateTime {
    let now = Timestamp::now();
    now.to_zoned_datetime(timezone.clone())
}

pub fn get_chrononyms(timezone: &TimeZone) -> String {
    let time = get_datetime(timezone);
    time.strftime("%A %B").to_string()
}

pub fn get_bar_progress(bar: &BarChoices, timezone: &TimeZone) -> u32 {
    match bar {
        BarChoices::SecondsInMinute => get_datetime(timezone).second(),
        BarChoices::MinutesInHour => get_datetime(timezone).minute(),
        BarChoices::HoursInDay => get_datetime(timezone).hour(),
        BarChoices::DaysInWeek => get_datetime(timezone).weekday().to_sunday_one_offset(),
        BarChoices::DaysInMonth => get_datetime(timezone).day(),
        BarChoices::MonthsInYear => get_datetime(timezone).month(),
    }
    .try_into()
    .unwrap()
}

pub fn get_bar_interval_length(bar: &BarChoices, timezone: &TimeZone) -> u32 {
    match bar {
        BarChoices::SecondsInMinute => 60,
        BarChoices::MinutesInHour => 60,
        BarChoices::HoursInDay => 24,
        BarChoices::DaysInWeek => 7,
        BarChoices::DaysInMonth => get_datetime(timezone).days_in_month().try_into().unwrap(),
        BarChoices::MonthsInYear => 12,
    }
}
pub fn get_bar_label(bar: &BarChoices) -> String {
    match bar {
        BarChoices::SecondsInMinute => "s/m",
        BarChoices::MinutesInHour => "m/h",
        BarChoices::HoursInDay => "h/d",
        BarChoices::DaysInWeek => "d/w",
        BarChoices::DaysInMonth => "d/m",
        BarChoices::MonthsInYear => "m/y",
    }
    .to_string()
}
/// Uses dynamic recalculation to find the time to wait before the clock needs to be updated again
pub fn time_until_update(bars: &[BarChoices]) -> Duration {
    let now = Timestamp::now().to_zoned_datetime(TimeZone::system()); // timezone shouldn't matter?
    let nanos_remaining = 1_000_000_000 - now.nanosecond() as u32;

    // Find the longest time until it has to update next running normally
    if bars.contains(&BarChoices::SecondsInMinute) {
        return Duration::new(0, nanos_remaining);
    }
    if bars.contains(&BarChoices::MinutesInHour) {
        let secs_remaining = (59 - now.second()) as u64;
        return Duration::new(secs_remaining, nanos_remaining);
    }
    if bars.contains(&BarChoices::HoursInDay) {
        let secs_remaining = ((59 - now.minute()) * 60 + (59 - now.second())) as u64;
        return Duration::new(secs_remaining, nanos_remaining);
    }
    // Days or Months, update every 00:00:00
    let secs_remaining = ((23 - now.hour() as u32) * 3600
        + (59 - now.minute() as u32) * 60
        + (59 - now.second() as u32)) as u64;
    Duration::new(secs_remaining, nanos_remaining)
}
