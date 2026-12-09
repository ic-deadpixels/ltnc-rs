// todo!()
// - account for daylight savings by changing the length of the hours bar
// - sync each instance across multiple terminals. but idk how to do that yet
// - split the load_or_create_config into several functions

mod datetime;
mod manage_config_files;

use crossterm::cursor::{Hide, MoveTo, Show};
use crossterm::event::{Event, EventStream, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal::{Clear, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{execute, terminal};
use datetime::*;
use futures::StreamExt;
use jiff::tz::TimeZone;
use manage_config_files::load_or_create_config;
use serde::{Deserialize, Serialize};
use std::io;
use std::io::Write;
use tokio::select;
use tokio::time::sleep;

use crate::manage_config_files::deserialize_timezone;

const KEYBINDS_STR: &str = "Reload: `r` Exit: `q`/`ctrl-c`";

#[derive(Serialize, Deserialize, Debug, PartialEq)]
enum SizingMode {
    Scale, // the length of the bar is the longest it can be, which is also why we needs horizontal_margin
    Interval, // the length of the bar is the number of increments in that bar's duration (e.g., 60 bc 60 seconds in a minute for the minute bar)
}
#[derive(Debug, Clone, PartialEq)]
enum Margin {
    Fixed(usize),
    Relative(f64),
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    bars: Vec<BarChoices>,
    scale_margin: Margin,
    #[serde(deserialize_with = "deserialize_timezone")]
    timezone: TimeZone,
    show_labels: bool,
    show_values: bool,
    show_chrononyms: bool,
    sizing_mode: SizingMode,
    bar_filled_symbol: char,
    bar_filled_colour: String,
    bar_empty_symbol: char,
    bar_empty_colour: String,
    text_colour: String,
    show_keybinds: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
enum BarChoices {
    SecondsInMinute,
    MinutesInHour,
    HoursInDay,
    DaysInWeek,
    DaysInMonth,
    MonthsInYear,
}

fn enter_alternate_screen() -> Result<(), Box<dyn std::error::Error>> {
    terminal::enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen, Hide)?;
    Ok(())
}
fn exit_alternate_screen() -> Result<(), Box<dyn std::error::Error>> {
    execute!(io::stdout(), LeaveAlternateScreen, Show)?;
    terminal::disable_raw_mode()?;
    Ok(())
}

/// The total number of spaces required for a margin on both sides
fn get_margin_size(config: &Config) -> u32 {
    match config.scale_margin {
        Margin::Fixed(num_spaces) => 2 * num_spaces as u32,
        Margin::Relative(relative_scaler) => {
            let (columns, _) = terminal::size().unwrap();
            let num_spaces = (columns as f64 * relative_scaler).round() as usize;
            2 * num_spaces as u32
        }
    }
}

/// Hex -> ANSI 24-bit truecolour escape sequence
pub fn hex_to_terminal_color(hex: &str) -> Result<String, String> {
    let hex = hex.trim_start_matches('#');

    if hex.chars().count() != 6 {
        return Err("Only hex colour codes of 6 characters (0-F) are supported.".to_string());
    }

    let r = u8::from_str_radix(&hex[0..2], 16)
        .map_err(|error| format!("Failed to parse Red component: {}", error))?;
    let g = u8::from_str_radix(&hex[2..4], 16)
        .map_err(|error| format!("Failed to parse Green component: {}", error))?;
    let b = u8::from_str_radix(&hex[4..6], 16)
        .map_err(|error| format!("Failed to parse Blue component: {}", error))?;

    Ok(format!("\x1b[38;2;{};{};{}m", r, g, b))
}

const ANSI_RESET: &str = "\x1B[0m";
#[derive(Default, Clone)]
struct ColourScheme {
    ansi_text: String,
    ansi_bar_full: String,
    ansi_bar_empty: String,
}
#[derive(Default)]
struct BarTemplate {
    label: String,
    value: String,
    bar_filled: String,
    bar_empty: String,
    bar_colours: ColourScheme,
}
fn get_colour_template(active_config: &Config) -> ColourScheme {
    ColourScheme {
        ansi_text: hex_to_terminal_color(&active_config.text_colour).unwrap_or("".to_string()),
        ansi_bar_full: hex_to_terminal_color(&active_config.bar_filled_colour)
            .unwrap_or("".to_string()),
        ansi_bar_empty: hex_to_terminal_color(&active_config.bar_empty_colour)
            .unwrap_or("".to_string()),
    }
}
fn build_bar(
    bar: &BarChoices,
    colour_config: &ColourScheme,
    active_config: &Config,
    terminal_width: u16,
) -> String {
    // Welcome to the build-a-bar workshop!
    let mut bar_construct = BarTemplate::default();
    bar_construct.bar_colours = colour_config.clone();

    let mut bar_length: u16 = terminal_width;
    if bar_length > 7 + 3 && active_config.show_values {
        bar_length -= 3;
        bar_construct.value = format!("{:02} ", get_bar_progress(bar, &active_config.timezone));
    }
    if bar_length > 7 + 4 && active_config.show_labels {
        bar_length -= 4;
        bar_construct.label = format!("{} ", get_bar_label(bar));
    }
    let max_margin_size = get_margin_size(active_config);
    if bar_length > 7 {
        // Shortening the bar before centring the clock is equivalent to adding a margin
        let total_margin_size = (bar_length - 7).min(max_margin_size.try_into().unwrap());
        bar_length -= total_margin_size;
    }

    let max_length: usize = if get_bar_interval_length(bar, &active_config.timezone)
        > bar_length.try_into().unwrap()
        || active_config.sizing_mode == SizingMode::Scale
    {
        bar_length.into()
    } else {
        get_bar_interval_length(bar, &active_config.timezone)
            .try_into()
            .unwrap()
    };

    let proportion_filled = get_bar_progress(bar, &active_config.timezone) as f64
        / get_bar_interval_length(bar, &active_config.timezone) as f64;

    let length_filled = (proportion_filled * max_length as f64).round() as usize;
    let length_empty = max_length - length_filled;
    bar_construct.bar_filled = active_config
        .bar_filled_symbol
        .to_string()
        .repeat(length_filled);
    bar_construct.bar_empty = active_config
        .bar_empty_symbol
        .to_string()
        .repeat(length_empty);

    format!(
        "{}{}{}{}{}{}{}{}{}{}",
        bar_construct.bar_colours.ansi_text,
        bar_construct.label,
        bar_construct.value,
        ANSI_RESET,
        bar_construct.bar_colours.ansi_bar_full,
        bar_construct.bar_filled,
        ANSI_RESET,
        bar_construct.bar_colours.ansi_bar_empty,
        bar_construct.bar_empty,
        ANSI_RESET,
    )
}

fn width_ignoring_ansis(text: &str) -> usize {
    let mut width = 0;
    let mut text_chars = text.chars().peekable();

    while let Some(char) = text_chars.next() {
        if char == '\x1b' && text_chars.peek() == Some(&'[') {
            text_chars.next();
            if text_chars.by_ref().any(|character| character == 'm') {
                continue;
            }
            break;
        }
        width += 1;
    }
    width
}

fn draw_clock(active_config: &Config, colour_config: &ColourScheme) {
    let (terminal_width, terminal_height) = crossterm::terminal::size().unwrap();

    let mut output: Vec<String> = Vec::new();
    for bar in &active_config.bars {
        output.push(build_bar(bar, colour_config, active_config, terminal_width));
    }
    if active_config.show_chrononyms {
        output.push(format!(
            "{}{}{ANSI_RESET}",
            colour_config.ansi_text,
            get_chrononyms(&active_config.timezone)
        ));
    }
    if active_config.show_keybinds {
        output.push(format!(
            "{}{}{ANSI_RESET}",
            colour_config.ansi_text, KEYBINDS_STR
        ));
    }

    // crop height
    while output.len() > terminal_height.into() {
        output.pop();
    }

    // centre horizontally
    let longest_line_len = output
        .iter()
        .map(|line| width_ignoring_ansis(line))
        .max()
        .unwrap_or(0);
    let left_margin_size = (terminal_width as usize).saturating_sub(longest_line_len) / 2;

    let padding = " ".repeat(left_margin_size);
    output = output
        .into_iter()
        .map(|line| format!("{padding}{line}"))
        .filter(|line| width_ignoring_ansis(line) <= terminal_width as usize)
        .collect();

    execute!(io::stdout(), Clear(terminal::ClearType::All), MoveTo(0, 0)).unwrap();

    // centre vertically
    let num_empty_lines = (terminal_height as usize).saturating_sub(output.len()) / 2;
    print!("{}", "\r\n".repeat(num_empty_lines));

    print!("{}", output.join("\r\n"));
    io::stdout().flush().unwrap();
}

#[tokio::main]
async fn main() {
    restore_terminal_panic_hook();
    let mut active_config = load_or_create_config();
    let mut colour_config = get_colour_template(&active_config);

    enter_alternate_screen().unwrap();
    draw_clock(&active_config, &colour_config);

    let mut events = EventStream::new();

    loop {
        // clock should update on new time
        // clock should update on new terminal size
        // clock should restart on user request
        let delay = time_until_update(&active_config.bars);
        select! {
            _ = sleep(delay) => {
                draw_clock(&active_config, &colour_config);
            }
            maybe_event = events.next() => {
                match maybe_event {
                    Some(Ok(Event::Key(key))) if key.kind == KeyEventKind::Press => {
                        match (key.code, key.modifiers) {
                            (KeyCode::Char('q'), _) | (KeyCode::Char('c'), KeyModifiers::CONTROL) => {
                                break;
                            }
                            (KeyCode::Char('r'), _) => {
                                active_config = load_or_create_config();
                                colour_config = get_colour_template(&active_config);
                                draw_clock(&active_config, &colour_config);
                            }
                            _ => {}
                        }
                    }
                    Some(Ok(Event::Resize(_, _))) => {
                        draw_clock(&active_config, &colour_config);
                    }
                    Some(Err(_)) | None => {
                        break;
                    }
                    _ => {}
                }
            }
        }
    }
    exit_alternate_screen().unwrap();
}

fn restore_terminal_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let _ = exit_alternate_screen();
        default_hook(panic_info);
    }));
}

#[cfg(test)]
mod tests {
    // use super::*;
}
