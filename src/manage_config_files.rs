use jiff::tz::TimeZone;
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt::Formatter;
use std::fs;
use std::path::PathBuf;
use std::string::String;

use crate::BarChoices;
use crate::Config;
use crate::Margin;
use crate::SizingMode;

const DEFAULT_TOML: &str = include_str!("tomls/default.toml");
const CONFIG_TOML: &str = include_str!("tomls/config.toml");

pub fn deserialize_timezone<'a, D>(deserializer: D) -> Result<TimeZone, D::Error>
where
    D: Deserializer<'a>,
{
    let tz_str = String::deserialize(deserializer)?;
    if tz_str.eq_ignore_ascii_case("system") || tz_str.eq_ignore_ascii_case("local") {
        return Ok(TimeZone::system());
    }
    TimeZone::get(&tz_str).map_err(|error| serde::de::Error::custom(error.to_string()))
}
impl Default for Config {
    fn default() -> Self {
        Self {
            bars: [
                BarChoices::SecondsInMinute,
                BarChoices::MinutesInHour,
                BarChoices::HoursInDay,
                BarChoices::DaysInWeek,
                BarChoices::DaysInMonth,
                BarChoices::MonthsInYear,
            ]
            .to_vec(),
            scale_margin: Margin::Relative(0.15),
            timezone: TimeZone::system(),
            show_labels: true,
            show_values: true,
            show_chrononyms: true,
            sizing_mode: SizingMode::Scale,

            bar_filled_symbol: '█',
            bar_filled_colour: "#FFFFFF".to_string(),
            bar_empty_symbol: '░',
            bar_empty_colour: "#777777".to_string(),
            text_colour: "#A0A0A0".to_string(),

            show_keybinds: true,
        }
    }
}

pub fn get_config_path() -> Option<PathBuf> {
    let mut path = dirs::config_dir()?;
    path.push("ltnc-rs");
    Some(path)
}
pub fn parse_config(content: String) -> Config {
    match toml::from_str(&content) {
        Ok(parsed) => parsed,
        Err(parse_error) => {
            println!("Failed to parse config.toml: {parse_error}");
            println!("Using the default config.");
            Config::default()
        }
    }
}

pub fn load_or_create_config() -> Config {
    let Some(dir) = get_config_path() else {
        println!("Failed to find config directory.");
        println!("Using the default config.");
        return Config::default();
    };

    let config_path = dir.join("config.toml");
    let default_toml_path = dir.join("default.toml");

    // Ensure the config directory exists
    if !dir.exists() {
        if let Err(error) = fs::create_dir_all(&dir) {
            println!("Error creating config directory: {error}");
            println!("Using the default config.");
            return Config::default();
        }
        println!("Created config directory: {}", dir.display());
    }

    // Overwrite the default.toml every time
    let _ = fs::write(&default_toml_path, DEFAULT_TOML);

    // Confirm config.toml exists
    if !config_path.exists() {
        let _ = fs::write(&config_path, CONFIG_TOML);
    }

    match fs::read_to_string(&config_path) {
        Ok(content) => parse_config(content),
        Err(read_error) => {
            println!("Failed to read config.toml: {read_error}");
            println!("Attempting to write default.toml in the config path.");
            let _ = fs::write(&default_toml_path, DEFAULT_TOML);
            println!("Using the default config.");
            Config::default()
        }
    }
}

struct MarginVisitor;
impl<'de> Visitor<'de> for MarginVisitor {
    type Value = Margin;

    fn expecting(&self, formatter: &mut Formatter<'_>) -> Result<(), std::fmt::Error> {
        formatter.write_str("An integer for a fixed margin, a float value or percentage string for a scaling margin")
    }

    // Integer
    fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        Ok(Margin::Fixed(v as usize))
    }

    fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        if v < 0 {
            return Err(E::custom("Margin cannot be negative"));
        }
        Ok(Margin::Fixed(v as usize))
    }

    // Float
    fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        if !(0.0..=1.0).contains(&v) {
            return Err(E::custom("Relative margin must be between 0.0 and 1.0"));
        }
        Ok(Margin::Relative(v))
    }

    // String percentage
    fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        if let Some(stripped) = v.strip_suffix('%') {
            let val: f64 = stripped.trim().parse().map_err(E::custom)?;
            if !(0.0..=100.0).contains(&val) {
                return Err(E::custom("Percentage must be between 0 and 100"));
            }
            Ok(Margin::Relative(val / 100.0))
        } else {
            Err(E::custom(
                "Expected percentage string ending with '%' (e.g. 20%)",
            ))
        }
    }
}

impl<'de> Deserialize<'de> for Margin {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(MarginVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_consistent_default_and_toml() {
        let default_toml_config: Config = toml::from_str(DEFAULT_TOML).unwrap();
        let config_toml_config: Config = toml::from_str(CONFIG_TOML).unwrap();
        assert_eq!(Config::default(), default_toml_config);
        assert_eq!(Config::default(), config_toml_config)
    }

    #[test]
    fn check_config_toml_format() {
        fn strip_comment_lines_and_empty_lines(input: &str) -> String {
            input
                .lines()
                .filter(|line| {
                    let trimmed = line.trim();
                    !trimmed.is_empty() && !trimmed.starts_with('#')
                })
                .collect::<Vec<&str>>()
                .join("\n")
        }
        assert_eq!(
            CONFIG_TOML,
            strip_comment_lines_and_empty_lines(DEFAULT_TOML) + "\n"
        )
    }
}
