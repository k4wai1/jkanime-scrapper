use crate::error::Error;
use std::time::{SystemTime, UNIX_EPOCH};

pub const BASE: &str = "https://jkanime.net";

pub enum EpisodeSpec {
    Numbers(Vec<u32>),
    All,
}

pub fn parse_episode_spec(input: &str) -> Result<EpisodeSpec, Error> {
    let raw = input.trim().to_ascii_lowercase();
    if raw.is_empty() {
        return Err(Error::argument(
            "--ep requiere un episodio (5), rango (1-12), lista (1,3,5) o all",
        ));
    }
    if raw == "all" || raw == "todos" || raw == "*" {
        return Ok(EpisodeSpec::All);
    }
    let mut numbers = Vec::new();
    for part in raw.split(',') {
        let piece = part.trim();
        if piece.is_empty() {
            continue;
        }
        if let Some((start, end)) = piece.split_once('-') {
            let start = parse_number(start)?;
            let end = parse_number(end)?;
            if end < start {
                return Err(Error::argument(format!("rango inválido: {piece}")));
            }
            if end - start > 10_000 {
                return Err(Error::argument(format!("rango demasiado grande: {piece}")));
            }
            numbers.extend(start..=end);
        } else {
            numbers.push(parse_number(piece)?);
        }
    }
    numbers.sort_unstable();
    numbers.dedup();
    if numbers.is_empty() {
        return Err(Error::argument("no se indicó ningún episodio válido"));
    }
    Ok(EpisodeSpec::Numbers(numbers))
}

fn parse_number(value: &str) -> Result<u32, Error> {
    let value = value.trim();
    let n: u32 = value
        .parse()
        .map_err(|_| Error::argument(format!("número de episodio inválido: {value}")))?;
    if n == 0 {
        return Err(Error::argument("el episodio 0 no existe"));
    }
    Ok(n)
}

pub fn absolute(url: &str) -> String {
    if url.starts_with("http://") || url.starts_with("https://") {
        url.to_string()
    } else if url.starts_with("//") {
        format!("https:{url}")
    } else if url.starts_with('/') {
        format!("{BASE}{url}")
    } else {
        format!("{BASE}/{url}")
    }
}

pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    rest.split(['/', '?', '#']).next().unwrap_or("").to_string()
}

pub fn slug_from_url(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let mut segments = rest.split(['/', '?', '#']).filter(|s| !s.is_empty());
    let mut first = segments.next().unwrap_or("");
    if first.contains('.') {
        first = segments.next().unwrap_or("");
    }
    first.to_string()
}

pub fn target_slug(target: &str) -> Result<String, Error> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err(Error::argument("falta el slug o la URL del anime"));
    }
    let slug = slug_from_url(trimmed);
    if slug.is_empty() {
        return Err(Error::argument(format!("slug inválido: {target}")));
    }
    let slug = slug.trim_end_matches('/');
    if slug.contains('/')
        || slug.contains('?')
        || slug.contains('#')
        || slug.contains(char::is_whitespace)
    {
        return Err(Error::argument(format!("slug inválido: {target}")));
    }
    Ok(slug.to_string())
}

pub fn encode_path_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        let keep = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push_str(&format!("{byte:02X}"));
        }
    }
    out
}

pub fn sanitize_filename(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_space = false;
    for ch in input.chars() {
        let hazard =
            ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|');
        let ch = if hazard { '-' } else { ch };
        if ch.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    let trimmed: String = out
        .trim_matches(|c: char| c == '.' || c == ' ' || c == '-')
        .to_string();
    let mut limited: String = trimmed.chars().take(120).collect();
    while limited.ends_with(' ') || limited.ends_with('.') || limited.ends_with('-') {
        limited.pop();
    }
    if limited.is_empty() {
        "anime".to_string()
    } else {
        limited
    }
}

pub fn episode_filename(title: &str, number: u32) -> String {
    format!("{} - Episodio {:02}.mp4", sanitize_filename(title), number)
}

pub fn extension_of(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let name = path.rsplit('/').next().unwrap_or("");
    let (_, ext) = name.rsplit_once('.')?;
    if ext.is_empty() || ext.len() > 5 {
        None
    } else {
        Some(ext.to_ascii_lowercase())
    }
}

pub fn parse_last_number(text: &str) -> Option<u32> {
    let digits: String = text
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse().ok()
}

pub fn current_year() -> u32 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    civil_from_days(days).0
}

fn civil_from_days(z: i64) -> (u32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year as u32, m as u32, d as u32)
}

pub fn shell_join(program: &str, args: &[String]) -> String {
    let mut parts = Vec::with_capacity(args.len() + 1);
    parts.push(shell_quote(program));
    for arg in args {
        parts.push(shell_quote(arg));
    }
    parts.join(" ")
}

fn shell_quote(value: &str) -> String {
    if !value.is_empty()
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '-' | '_' | '.' | '/' | ':' | '=' | ',' | '@' | '%' | '+')
        })
    {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_single_episode() {
        match parse_episode_spec("5").unwrap() {
            EpisodeSpec::Numbers(n) => assert_eq!(n, vec![5]),
            _ => panic!("esperaba lista"),
        }
    }

    #[test]
    fn parse_range_and_list() {
        match parse_episode_spec("1-3, 7").unwrap() {
            EpisodeSpec::Numbers(n) => assert_eq!(n, vec![1, 2, 3, 7]),
            _ => panic!("esperaba lista"),
        }
    }

    #[test]
    fn parse_all() {
        assert!(matches!(
            parse_episode_spec("all").unwrap(),
            EpisodeSpec::All
        ));
    }

    #[test]
    fn reject_inverted_range() {
        assert!(parse_episode_spec("9-2").is_err());
    }

    #[test]
    fn sanitize_dangerous_filename() {
        assert_eq!(
            sanitize_filename("One Piece: /Rey/ <de> los \"Piratas\""),
            "One Piece- -Rey- -de- los -Piratas"
        );
    }

    #[test]
    fn episode_file_name_pads() {
        assert_eq!(episode_filename("Bleach", 7), "Bleach - Episodio 07.mp4");
        assert_eq!(
            episode_filename("One Piece", 1180),
            "One Piece - Episodio 1180.mp4"
        );
    }

    #[test]
    fn slug_from_any_target() {
        assert_eq!(
            slug_from_url("https://jkanime.net/one-piece/1/"),
            "one-piece"
        );
        assert_eq!(slug_from_url("one-piece"), "one-piece");
        assert_eq!(slug_from_url("jkanime.net/one-piece/"), "one-piece");
    }

    #[test]
    fn encode_search_query() {
        assert_eq!(encode_path_segment("one piece"), "one%20piece");
        assert_eq!(encode_path_segment("k-on"), "k-on");
    }

    #[test]
    fn year_is_plausible() {
        assert!(current_year() >= 2025);
    }
}
