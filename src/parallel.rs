use crate::client::Client;
use crate::error::Error;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct Variant {
    pub resolution: String,
    pub url: String,
}

type Job = (usize, String, Option<(u64, u64)>);

pub fn parse_playlist(playlist: &str, base_url: &str) -> (Vec<Variant>, Vec<String>) {
    let lines: Vec<&str> = playlist.lines().map(str::trim).collect();
    let mut variants = Vec::new();
    let mut segments = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if line.starts_with("#EXT-X-STREAM-INF") {
            let resolution = line
                .split(',')
                .find_map(|part| part.trim().strip_prefix("RESOLUTION="))
                .unwrap_or("desconocida")
                .to_string();
            if let Some(next) = lines
                .get(index + 1)
                .filter(|l| !l.starts_with('#') && !l.is_empty())
            {
                variants.push(Variant {
                    resolution,
                    url: resolve_url(base_url, next),
                });
            }
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let url = resolve_url(base_url, line);
        if url.contains(".ts")
            || url.contains(".m4s")
            || url.contains(".seg")
            || url.contains("/segments/")
        {
            segments.push(url);
        }
    }
    (variants, dedup(segments))
}

fn dedup(values: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    values
        .into_iter()
        .filter(|value| seen.insert(value.clone()))
        .collect()
}

pub fn best_variant(variants: &[Variant]) -> Option<&Variant> {
    fn pixels(resolution: &str) -> u64 {
        let mut numbers = resolution
            .split(|c: char| !c.is_ascii_digit())
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<u64>().ok());
        let width = numbers.next().unwrap_or(0);
        let height = numbers.next().unwrap_or(0);
        width * height
    }
    variants
        .iter()
        .max_by_key(|variant| pixels(&variant.resolution))
}

fn resolve_url(base: &str, target: &str) -> String {
    if target.starts_with("http://") || target.starts_with("https://") {
        return target.to_string();
    }
    if target.starts_with("//") {
        return format!("https:{target}");
    }
    if target.starts_with('/') {
        if let Some((scheme, rest)) = base.split_once("://") {
            let host = rest.split('/').next().unwrap_or("");
            return format!("{scheme}://{host}{target}");
        }
    }
    let directory = base.rsplit_once('/').map(|(dir, _)| dir).unwrap_or(base);
    format!("{directory}/{target}")
}

fn temp_dir() -> Result<PathBuf, Error> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let dir = std::env::temp_dir().join(format!("jkanime-dl-{}-{nonce}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn fetch_parts(
    client: &Client,
    referer: &str,
    jobs: Vec<Job>,
    connections: usize,
    temp: &Path,
) -> Result<Vec<(usize, Error)>, Error> {
    let next = AtomicUsize::new(0);
    let errors: Mutex<Vec<(usize, Error)>> = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..connections.min(jobs.len()).max(1) {
            let next = &next;
            let errors = &errors;
            let jobs = &jobs;
            scope.spawn(move || loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= jobs.len() {
                    break;
                }
                let (position, url, range) = &jobs[index];
                let path = temp.join(format!("part_{position:09}"));
                if let Err(error) = client.download_to_file(url, Some(referer), *range, &path) {
                    if let Ok(mut guard) = errors.lock() {
                        guard.push((*position, error));
                    }
                    break;
                }
            });
        }
    });
    errors
        .into_inner()
        .map_err(|_| Error::parse("mutex de descarga envenenado"))
}

fn fetch_with_retries(
    client: &Client,
    referer: &str,
    jobs: &[Job],
    connections: usize,
    temp: &Path,
) -> Result<(), Error> {
    let mut pending: Vec<Job> = jobs.to_vec();
    let mut attempt = 0u32;
    loop {
        let failures = fetch_parts(client, referer, pending, connections, temp)?;
        if failures.is_empty() {
            return Ok(());
        }
        attempt += 1;
        let count = failures.len();
        let message = failures[0].1.to_string();
        if attempt > 3 {
            return Err(failures
                .into_iter()
                .next()
                .map(|(_, error)| error)
                .unwrap_or_else(|| Error::parse("fallo de descarga paralela")));
        }
        let retry_connections = if attempt == 1 { 4 } else { 1 };
        eprintln!(
            "  {count} fragmentos fallidos ({message}); reintentando con {retry_connections} conexiones"
        );
        std::thread::sleep(Duration::from_millis(1500 * u64::from(attempt)));
        pending = failures
            .iter()
            .filter_map(|(index, _)| jobs.get(*index).cloned())
            .collect();
    }
}

fn concatenate(parts: &Path, count: usize, output: &Path) -> Result<(), Error> {
    let mut destination = File::create(output)?;
    let mut buffer = vec![0u8; 64 * 1024];
    for index in 0..count {
        let path = parts.join(format!("part_{index:09}"));
        let mut source = File::open(&path)?;
        loop {
            let read = source.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            destination.write_all(&buffer[..read])?;
        }
    }
    destination.flush()?;
    Ok(())
}

pub fn download_segments(
    client: &Client,
    segments: &[String],
    referer: &str,
    connections: usize,
    combined: &Path,
) -> Result<usize, Error> {
    if segments.is_empty() {
        return Err(Error::parse("playlist HLS sin segmentos"));
    }
    let temp = temp_dir()?;
    let jobs: Vec<_> = segments
        .iter()
        .enumerate()
        .map(|(index, url)| (index, url.clone(), None))
        .collect();
    let fetched = fetch_with_retries(client, referer, &jobs, connections, &temp);
    if let Err(error) = fetched {
        let _ = std::fs::remove_dir_all(&temp);
        return Err(error);
    }
    let result = concatenate(&temp, segments.len(), combined);
    let _ = std::fs::remove_dir_all(&temp);
    result.map(|()| segments.len())
}

pub fn download_ranges(
    client: &Client,
    url: &str,
    referer: &str,
    length: u64,
    connections: usize,
    output: &Path,
) -> Result<usize, Error> {
    if length == 0 {
        return Err(Error::parse("el servidor no informó Content-Length"));
    }
    let chunk_count = (connections * 4).max(1) as u64;
    let chunk_size = length.div_ceil(chunk_count);
    let mut ranges = Vec::with_capacity(chunk_count as usize);
    let mut start = 0u64;
    while start < length {
        let end = (start + chunk_size - 1).min(length - 1);
        ranges.push((start, end));
        start = end + 1;
    }
    let temp = temp_dir()?;
    let jobs: Vec<_> = ranges
        .iter()
        .enumerate()
        .map(|(index, range)| (index, url.to_string(), Some(*range)))
        .collect();
    let fetched = fetch_with_retries(client, referer, &jobs, connections, &temp);
    if let Err(error) = fetched {
        let _ = std::fs::remove_dir_all(&temp);
        return Err(error);
    }
    let result = concatenate(&temp, ranges.len(), output);
    let _ = std::fs::remove_dir_all(&temp);
    result.map(|()| ranges.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_master_variants_and_chooses_best() {
        let playlist = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1000000,RESOLUTION=640x360\n360.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=4000000,RESOLUTION=1920x1080\n1080.m3u8\n";
        let (variants, segments) = parse_playlist(playlist, "https://cdn/x/video.m3u8");
        assert_eq!(variants.len(), 2);
        assert!(segments.is_empty());
        assert_eq!(best_variant(&variants).unwrap().resolution, "1920x1080");
        assert_eq!(variants[1].url, "https://cdn/x/1080.m3u8");
    }

    #[test]
    fn parses_media_segments_and_ignores_comments() {
        let playlist =
            "#EXTM3U\n#EXTINF:4.0,\nhttps://cdn/a/1.ts\n#EXTINF:2.0,\nseg2.ts\n#EXT-X-ENDLIST\n";
        let (variants, segments) = parse_playlist(playlist, "https://cdn/a/index.m3u8");
        assert!(variants.is_empty());
        assert_eq!(
            segments,
            vec!["https://cdn/a/1.ts", "https://cdn/a/seg2.ts"]
        );
    }

    #[test]
    fn resolves_absolute_root_and_relative_urls() {
        assert_eq!(
            resolve_url("https://cdn/a/index.m3u8", "/b/1.ts"),
            "https://cdn/b/1.ts"
        );
        assert_eq!(
            resolve_url("https://cdn/a/index.m3u8", "1.ts"),
            "https://cdn/a/1.ts"
        );
    }
}
