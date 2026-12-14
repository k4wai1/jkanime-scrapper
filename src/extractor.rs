use crate::error::Error;
use crate::models::{Player, StreamInfo};
use crate::util::absolute;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use regex::Regex;

fn compile(pattern: &str) -> Result<Regex, Error> {
    Regex::new(pattern).map_err(|e| Error::parse(format!("regex inválido: {e}")))
}

pub fn parse_players(html: &str) -> Result<Vec<Player>, Error> {
    let iframe_re = compile(r#"(?s)video\[(\d+)\]\s*=\s*['"]<iframe[^>]*?src="([^"]+)""#)?;
    let button_re = compile(r#"(?s)id="btn-show-(\d+)"[^>]*>(.*?)</a>"#)?;
    let tag_re = compile(r"<[^>]+>")?;

    let mut names = std::collections::BTreeMap::new();
    for capture in button_re.captures_iter(html) {
        let index: usize = match capture[1].parse() {
            Ok(index) => index,
            Err(_) => continue,
        };
        let label = tag_re.replace_all(&capture[2], " ");
        let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
        if !label.is_empty() {
            names.insert(index, label);
        }
    }

    let mut players = Vec::new();
    for capture in iframe_re.captures_iter(html) {
        let index: usize = match capture[1].parse() {
            Ok(index) => index,
            Err(_) => continue,
        };
        let iframe_url = absolute(&unescape_html(&capture[2]));
        if iframe_url.contains("{") {
            continue;
        }
        let path = iframe_url
            .split("jkplayer/")
            .nth(1)
            .and_then(|rest| rest.split(['?', '#', '/']).next())
            .unwrap_or("")
            .to_ascii_lowercase();
        let name = names.get(&index).cloned().unwrap_or_else(|| path.clone());
        players.push(Player {
            index,
            name,
            path,
            iframe_url,
        });
    }
    players.sort_by_key(|p| p.index);
    Ok(players)
}

pub fn order_players(players: &[Player], preference: &str) -> Vec<Player> {
    let prefs: Vec<String> = preference
        .split(',')
        .map(normalize_player)
        .filter(|p| !p.is_empty())
        .collect();

    let mut ordered = Vec::with_capacity(players.len());
    let mut used = vec![false; players.len()];
    for pref in &prefs {
        for (index, player) in players.iter().enumerate() {
            if used[index] {
                continue;
            }
            if player_matches(player, pref) {
                ordered.push(player.clone());
                used[index] = true;
            }
        }
    }
    for (index, player) in players.iter().enumerate() {
        if !used[index] {
            ordered.push(player.clone());
        }
    }
    ordered
}

fn normalize_player(value: &str) -> String {
    value
        .trim()
        .to_ascii_lowercase()
        .replace('á', "a")
        .replace('é', "e")
        .replace('í', "i")
        .replace('ó', "o")
        .replace('ú', "u")
}

fn player_matches(player: &Player, pref: &str) -> bool {
    normalize_player(&player.name).contains(pref) || normalize_player(&player.path).contains(pref)
}

pub fn extract_stream(html: &str) -> Result<Option<StreamInfo>, Error> {
    let mut candidates: Vec<String> = Vec::new();

    let atob_re = compile(r#"atob\(\s*['"]([^'"]+)['"]\s*\)"#)?;
    let load_source_re = compile(r#"loadSource\(\s*['"]([^'"]+)['"]\s*\)"#)?;
    let file_re = compile(r#"(?i)(?:file|src|url)\s*:\s*['"]([^'"]+)['"]"#)?;
    let source_re = compile(r#"(?i)<source[^>]+src=["']([^"']+)["']"#)?;
    let url_re = compile(r#"https?:\\?/\\?/[^"'\s<>]+\.(?:m3u8|mp4)[^"'\s<>]*"#)?;

    for capture in atob_re.captures_iter(html) {
        let payload: String = capture[1].chars().filter(|c| !c.is_whitespace()).collect();
        if let Some(decoded) = decode_base64(&payload) {
            push_candidate(&mut candidates, &decoded);
        }
    }
    for capture in load_source_re.captures_iter(html) {
        push_candidate(&mut candidates, &capture[1]);
    }
    for capture in file_re.captures_iter(html) {
        push_candidate(&mut candidates, &capture[1]);
    }
    for capture in source_re.captures_iter(html) {
        push_candidate(&mut candidates, &capture[1]);
    }
    for found in url_re.find_iter(html) {
        push_candidate(&mut candidates, found.as_str());
    }

    let mut best: Option<StreamInfo> = None;
    for url in candidates {
        let kind = kind_of(&url);
        if kind == "unknown" {
            continue;
        }
        if kind == "mp4" {
            return Ok(Some(StreamInfo {
                url,
                kind: kind.to_string(),
            }));
        }
        if best.is_none() {
            best = Some(StreamInfo {
                url,
                kind: kind.to_string(),
            });
        }
    }
    Ok(best)
}

fn push_candidate(candidates: &mut Vec<String>, raw: &str) {
    let mut url = unescape_html(raw)
        .replace("\\/", "/")
        .replace("\\u002F", "/")
        .replace("\\u002f", "/");
    url = url.trim().trim_matches(['"', '\'']).to_string();
    if !url.starts_with("http") {
        return;
    }
    if !candidates.contains(&url) {
        candidates.push(url);
    }
}

fn unescape_html(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&#038;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn decode_base64(payload: &str) -> Option<String> {
    let attempts = [
        STANDARD.decode(payload),
        STANDARD_NO_PAD.decode(payload),
        URL_SAFE.decode(payload),
        URL_SAFE_NO_PAD.decode(payload),
    ];
    for bytes in attempts.into_iter().flatten() {
        if let Ok(text) = String::from_utf8(bytes) {
            let text = text.trim().to_string();
            if text.starts_with("http") {
                return Some(text);
            }
        }
    }
    None
}

pub fn kind_of(url: &str) -> &'static str {
    let lower = url.to_ascii_lowercase();
    if lower.contains(".m3u8") {
        "hls"
    } else if lower.contains(".mp4") {
        "mp4"
    } else {
        "unknown"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPISODE_HTML: &str = r##"
    <div class="collapse d-lg-block" id="collapseServers">
      <a id="btn-show-0" data-id="0" class="servers btn-show lg_1 mode_normal" rev="81" rel="" href="#option0">Tengu</a>
      <a id="btn-show-1" data-id="1" class="servers btn-show" rev="80" rel="t0k3n" href="#option1">Desu</a>
      <a id="btn-show-2" data-id="2" class="servers btn-show" rev="74" rel="t0k3n" href="#option2">Magi</a>
    </div>
    <script>
      var video = [];
      video[0] = '<iframe class="player_conte" src="https://jkanime.net/jkplayer/tengu?u=abc&t=def&op=g==" width="{Ancho}" height="{Alto}" scrolling="no" frameborder="0" allowFullScreen="true"></iframe>';
      video[1] = '<iframe class="player_conte" src="https://jkanime.net/jkplayer/um?e=xyz&t=def&op=g==" width="565" height="318" scrolling="no" frameborder="0" allowFullScreen="true"></iframe>';
      video[2] = '<iframe class="player_conte" src="https://jkanime.net/jkplayer/umv?e=zzz&t=def" width="565" height="318" scrolling="no" frameborder="0" allowFullScreen="true"></iframe>';
    </script>"##;

    #[test]
    fn parses_players_and_names() {
        let players = parse_players(EPISODE_HTML).unwrap();
        assert_eq!(players.len(), 3);
        assert_eq!(players[0].name, "Tengu");
        assert_eq!(players[0].path, "tengu");
        assert_eq!(players[1].name, "Desu");
        assert_eq!(players[1].path, "um");
        assert_eq!(players[2].path, "umv");
    }

    #[test]
    fn orders_players_by_preference() {
        let players = parse_players(EPISODE_HTML).unwrap();
        let ordered = order_players(&players, "desu,nozomi,yu,magi");
        assert_eq!(ordered[0].name, "Desu");
        assert_eq!(ordered[1].name, "Magi");
        assert_eq!(ordered[2].name, "Tengu");
    }

    #[test]
    fn extracts_atob_stream() {
        let encoded = STANDARD.encode("https://tengu.playmudos.com/hls/abc.m3u8?st=token&e=123");
        let html = format!("url: atob('{encoded}')");
        let stream = extract_stream(&html).unwrap().unwrap();
        assert_eq!(stream.kind, "hls");
        assert!(stream.url.contains(".m3u8"));
        assert!(stream.url.contains("&e=123"));
    }

    #[test]
    fn extracts_load_source_stream() {
        let html = r#"hls.loadSource( 'https://nika.playmudos.com/onupiesz/x.m3u8?st=1&e=2');"#;
        let stream = extract_stream(html).unwrap().unwrap();
        assert_eq!(stream.kind, "hls");
    }

    #[test]
    fn prefers_direct_mp4() {
        let html = r#"
          var hls = "https://cdn/x.m3u8";
          { file: 'https://cdn/video.mp4?x=1' }
        "#;
        let stream = extract_stream(html).unwrap().unwrap();
        assert_eq!(stream.kind, "mp4");
        assert_eq!(stream.url, "https://cdn/video.mp4?x=1");
    }

    #[test]
    fn ignores_unknown_payloads() {
        let html = r#"<div>sin video</div><script>var x = atob('aHR0cHM6Ly9leGFtcGxlLmNvbS9ub3ZpZGVv')</script>"#;
        assert!(extract_stream(html).unwrap().is_none());
    }
}
