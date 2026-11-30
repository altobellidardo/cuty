use crate::{ItemAction, LauncherItem};

const MAX_TIMER_SECONDS: u64 = 24 * 60 * 60;

/// Parses natural timer queries such as `timer 5m`, `timer 1h30m`, `timer 25m pomodoro`,
/// `temp 10s`, `temporizador 15m`, or `t 5m tea`.
/// A bare number after the prefix (e.g. `timer 5`) defaults to minutes.
pub fn parse_timer_query(query: &str) -> Option<(u64, Option<String>)> {
    let trimmed = query.trim();
    let lower = trimmed.to_ascii_lowercase();

    let rest = if lower.starts_with("temporizador ") {
        &trimmed["temporizador ".len()..]
    } else if lower.starts_with("timer ") {
        &trimmed["timer ".len()..]
    } else if lower.starts_with("temp ") {
        &trimmed["temp ".len()..]
    } else if lower.starts_with("t ") {
        &trimmed["t ".len()..]
    } else {
        return None;
    };

    let tokens: Vec<&str> = rest.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }

    let mut total_secs: u64 = 0;
    let mut consumed = 0usize;

    for (idx, &tok) in tokens.iter().enumerate() {
        if let Some(secs) = parse_duration_token(tok, idx == 0) {
            total_secs = total_secs.saturating_add(secs);
            consumed += 1;
        } else {
            break;
        }
    }

    if consumed == 0 || total_secs == 0 || total_secs > MAX_TIMER_SECONDS {
        return None;
    }

    let label = if consumed < tokens.len() {
        Some(tokens[consumed..].join(" "))
    } else {
        None
    };

    Some((total_secs, label))
}

/// Parses a single duration token like `5m`, `30s`, `1h30m`, `2m15s`, or bare `5` (minutes when `allow_bare_minutes` is true).
fn parse_duration_token(token: &str, allow_bare_minutes: bool) -> Option<u64> {
    if token.is_empty() {
        return None;
    }

    if token.bytes().all(|b| b.is_ascii_digit()) {
        if !allow_bare_minutes {
            return None;
        }
        let mins = token.parse::<u64>().ok()?;
        return mins.checked_mul(60);
    }

    let mut total: u64 = 0;
    let mut num_start = 0usize;
    let mut has_part = false;
    let bytes = token.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        if i == num_start {
            return None;
        }
        let value = token[num_start..i].parse::<u64>().ok()?;
        let unit_start = i;
        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
            i += 1;
        }
        let unit = &token[unit_start..i];
        let mult = match unit.to_ascii_lowercase().as_str() {
            "h" | "hr" | "hrs" => 3600,
            "m" | "min" | "mins" => 60,
            "s" | "sec" | "secs" | "seg" => 1,
            _ => return None,
        };
        total = total.checked_add(value.checked_mul(mult)?)?;
        has_part = true;
        num_start = i;
    }

    if !has_part || num_start != bytes.len() {
        return None;
    }

    Some(total)
}

/// Formats a remaining countdown duration in milliseconds as `MM:SS` or `H:MM:SS`
/// (rounding up partial seconds so `00:00` only displays once fully elapsed).
pub fn format_countdown(ms: u64) -> String {
    let total_secs = ms.div_ceil(1000);
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

/// Formats an elapsed stopwatch duration in milliseconds as `MM:SS.d` or `H:MM:SS.d`.
pub fn format_stopwatch(ms: u64) -> String {
    let tenths = (ms / 100) % 10;
    let total_secs = ms / 1000;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}.{tenths}")
    } else {
        format!("{mins:02}:{secs:02}.{tenths}")
    }
}

/// Resolves direct timer start queries (`timer 5m coffee`) and Spanish aliases (`temporizador`, `crono`).
pub fn resolve_timer_query(query: &str) -> Option<LauncherItem> {
    if let Some((seconds, label)) = parse_timer_query(query) {
        let formatted = format_countdown(seconds * 1000);
        let title = match &label {
            Some(text) => format!("Start {formatted} Timer · {text}"),
            None => format!("Start {formatted} Timer"),
        };
        return Some(LauncherItem {
            id: format!("timer:start:{seconds}"),
            title,
            subtitle: "Timer · Enter to start".to_owned(),
            aliases: Vec::new(),
            action: ItemAction::StartTimer { seconds, label },
        });
    }

    let lower = query.trim().to_ascii_lowercase();
    if matches!(lower.as_str(), "temporizador" | "temp") {
        return Some(LauncherItem {
            id: "cmd:timer".to_owned(),
            title: "Timer".to_owned(),
            subtitle: "Countdown · e.g. timer 5m".to_owned(),
            aliases: Vec::new(),
            action: ItemAction::OpenTimer,
        });
    }
    if matches!(lower.as_str(), "crono" | "cronometro" | "cronómetro") {
        return Some(LauncherItem {
            id: "cmd:stopwatch".to_owned(),
            title: "Stopwatch".to_owned(),
            subtitle: "Elapsed time & laps".to_owned(),
            aliases: Vec::new(),
            action: ItemAction::OpenStopwatch,
        });
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_compound_and_labeled_timer_queries() {
        assert_eq!(parse_timer_query("timer 5m"), Some((300, None)));
        assert_eq!(parse_timer_query("timer 1h30m"), Some((5400, None)));
        assert_eq!(parse_timer_query("timer 2m 30s"), Some((150, None)));
        assert_eq!(
            parse_timer_query("timer 25m pomodoro"),
            Some((1500, Some("pomodoro".to_owned())))
        );
        assert_eq!(
            parse_timer_query("temporizador 10s cafe"),
            Some((10, Some("cafe".to_owned())))
        );
        assert_eq!(parse_timer_query("t 5"), Some((300, None)));
    }

    #[test]
    fn rejects_invalid_or_zero_timer_queries() {
        assert_eq!(parse_timer_query("timer 0s"), None);
        assert_eq!(parse_timer_query("timer abc"), None);
        assert_eq!(parse_timer_query("timer 999h"), None);
        assert_eq!(parse_timer_query("hello world"), None);
    }

    #[test]
    fn formats_countdown_and_stopwatch_accurately() {
        assert_eq!(format_countdown(0), "00:00");
        assert_eq!(format_countdown(1), "00:01");
        assert_eq!(format_countdown(300_000), "05:00");
        assert_eq!(format_countdown(3_661_000), "1:01:01");

        assert_eq!(format_stopwatch(0), "00:00.0");
        assert_eq!(format_stopwatch(12_450), "00:12.4");
        assert_eq!(format_stopwatch(3_661_900), "1:01:01.9");
    }
}
