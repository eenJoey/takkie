use laravel::time::{ToSpan, ZonedDateTime, civil::Date};

pub const TIMEZONE: &str = "Europe/Amsterdam";

pub fn now() -> laravel::Result<ZonedDateTime> {
    Ok(laravel::now().in_tz(TIMEZONE)?)
}

pub fn date() -> laravel::Result<Date> {
    Ok(now()?.date())
}

const MONTHS: [&str; 12] = [
    "januari",
    "februari",
    "maart",
    "april",
    "mei",
    "juni",
    "juli",
    "augustus",
    "september",
    "oktober",
    "november",
    "december",
];
const DAYS: [&str; 7] = [
    "maandag",
    "dinsdag",
    "woensdag",
    "donderdag",
    "vrijdag",
    "zaterdag",
    "zondag",
];

pub fn month_name(date: Date) -> &'static str {
    MONTHS[date.month() as usize - 1]
}

fn month_short(date: Date) -> &'static str {
    match date.month() {
        3 => "mrt",
        _ => &month_name(date)[..3],
    }
}

pub fn day_name(date: Date) -> &'static str {
    DAYS[date.weekday().to_monday_zero_offset() as usize]
}

/// `3 nov.`, maar `3 mei`
pub fn short_date(date: Date) -> String {
    let dot = if date.month() == 5 { "" } else { "." };

    format!("{} {}{dot}", date.day(), month_short(date))
}

/// `dinsdag 3 november`
pub fn long_date(date: Date) -> String {
    format!("{} {} {}", day_name(date), date.day(), month_name(date))
}

pub fn monday_of(date: Date) -> laravel::Result<Date> {
    Ok(date.checked_sub(i32::from(date.weekday().to_monday_zero_offset()).days())?)
}
