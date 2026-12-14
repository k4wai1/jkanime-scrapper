mod cli;
mod client;
mod downloader;
mod error;
mod extractor;
mod models;
mod parallel;
mod parser;
mod util;

use clap::Parser;
use cli::{Cli, Command};
use client::Client;
use error::Error;
use models::{
    AnimeInfo, AnimeSummary, DownloadReport, EpisodeDownload, EpisodeRef, EpisodesPage, Schedule,
    SearchResults, YearResults,
};
use serde::Serialize;
use std::path::{Path, PathBuf};
use util::{
    current_year, encode_path_segment, episode_filename, extension_of, sanitize_filename,
    target_slug, EpisodeSpec, BASE,
};

fn main() {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => std::process::exit(code),
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    }
}

fn run(cli: Cli) -> Result<i32, Error> {
    let Cli {
        json,
        delay_ms,
        timeout,
        verbose,
        command,
    } = cli;
    let client = Client::new(delay_ms, timeout);
    match command {
        Command::Search { query, page } => cmd_search(&client, &query, page, json),
        Command::Year { year, status, page } => {
            cmd_year(&client, year, status.as_deref(), page, json)
        }
        Command::Schedule => cmd_schedule(&client, json),
        Command::Info { target } => cmd_info(&client, &target, json, verbose > 0),
        Command::Download {
            target,
            ep,
            out,
            player,
            dry_run,
            with_cover,
            connections,
        } => cmd_download(
            &client,
            &target,
            &ep,
            Path::new(&out),
            &player,
            dry_run,
            with_cover,
            connections,
            json,
            verbose > 0,
        ),
    }
}

fn emit_json<T: Serialize>(value: &T) -> Result<(), Error> {
    let text = serde_json::to_string_pretty(value)?;
    println!("{text}");
    Ok(())
}

fn log(verbose: bool, message: impl AsRef<str>) {
    if verbose {
        eprintln!("· {}", message.as_ref());
    }
}

fn cmd_search(client: &Client, query: &str, page: u32, json: bool) -> Result<i32, Error> {
    let mut url = format!("{BASE}/buscar/{}", encode_path_segment(query));
    if page > 1 {
        url.push_str(&format!("?p={page}"));
    }
    let html = client.get(&url, Some(&format!("{BASE}/")))?;
    let items = parser::parse_search(&html)?;
    if json {
        emit_json(&SearchResults {
            query: query.to_string(),
            page,
            count: items.len(),
            items,
        })?;
    } else {
        println!(
            "{} resultado(s) para «{}» (página {page})",
            items.len(),
            query
        );
        for item in &items {
            print_summary_line(item);
        }
    }
    Ok(0)
}

fn normalize_status(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        "emision" | "en emision" | "emisión" | "en emisión" | "airing" => "emision".to_string(),
        "finalizado" | "finalizados" | "finished" | "concluido" => "finalizados".to_string(),
        "estreno" | "estrenos" | "proximo" | "próximo" => "estrenos".to_string(),
        other => other.to_string(),
    }
}

fn cmd_year(
    client: &Client,
    year: Option<u32>,
    status: Option<&str>,
    page: u32,
    json: bool,
) -> Result<i32, Error> {
    let year = year.unwrap_or_else(current_year);
    let status = status.map(normalize_status);
    let mut url = format!("{BASE}/directorio?fecha={year}&p={page}");
    if let Some(status) = &status {
        url.push_str(&format!("&estado={status}"));
    }
    let html = client.get(&url, Some(&format!("{BASE}/directorio")))?;
    let (items, last_page, total) = parser::parse_year(&html)?;
    if json {
        emit_json(&YearResults {
            year,
            status,
            page,
            last_page,
            total,
            items,
        })?;
    } else {
        let filter = status
            .as_deref()
            .map(|s| format!(" · estado {s}"))
            .unwrap_or_default();
        println!("Directorio {year}{filter} · página {page}/{last_page} · {total} animes");
        for item in &items {
            print_summary_line(item);
        }
    }
    Ok(0)
}

fn cmd_schedule(client: &Client, json: bool) -> Result<i32, Error> {
    let html = client.get(&format!("{BASE}/horario"), Some(&format!("{BASE}/")))?;
    let schedule = parser::parse_schedule(&html)?;
    if json {
        emit_json(&schedule)?;
    } else {
        print_schedule(&schedule);
    }
    Ok(0)
}

fn cmd_info(client: &Client, target: &str, json: bool, verbose: bool) -> Result<i32, Error> {
    let slug = target_slug(target)?;
    let url = format!("{BASE}/{slug}/");
    let html = client.get(&url, Some(&format!("{BASE}/")))?;
    let mut info = parser::parse_info(&html, &url)?;
    enrich_info(client, &html, &mut info, &url, verbose);
    if json {
        emit_json(&info)?;
    } else {
        print_info(&info);
    }
    Ok(0)
}

fn enrich_info(client: &Client, html: &str, info: &mut AnimeInfo, url: &str, verbose: bool) {
    let (Some(id), Some(token)) = (info.id, parser::parse_csrf(html)) else {
        return;
    };
    let first = match fetch_episodes(client, id, 1, &token, url) {
        Ok(page) => page,
        Err(error) => {
            log(
                verbose,
                format!("no pude leer la lista de episodios: {error}"),
            );
            return;
        }
    };
    info.episodes_total = Some(first.total);
    info.episode_pages = Some(first.last_page);
    if let Some(entry) = first.data.first() {
        info.first_episode = Some(episode_ref(info, entry));
    }
    let last_entry = if first.last_page > 1 {
        match fetch_episodes(client, id, first.last_page, &token, url) {
            Ok(page) => page.data.last().cloned(),
            Err(error) => {
                log(
                    verbose,
                    format!("no pude leer la última página de episodios: {error}"),
                );
                None
            }
        }
    } else {
        first.data.last().cloned()
    };
    if let Some(entry) = last_entry {
        info.last_episode = Some(episode_ref(info, &entry));
    }
}

fn episode_ref(info: &AnimeInfo, entry: &models::EpisodeEntry) -> EpisodeRef {
    EpisodeRef {
        number: entry.number,
        id: Some(entry.id),
        title: entry.title.clone(),
        url: format!("{BASE}/{}/{}", info.slug, entry.number),
        image_file: entry.image.clone(),
        timestamp: entry.timestamp.clone(),
    }
}

fn fetch_episodes(
    client: &Client,
    id: u64,
    page: u32,
    token: &str,
    referer: &str,
) -> Result<EpisodesPage, Error> {
    let url = format!("{BASE}/ajax/episodes/{id}/{page}");
    let body = client.post_form(&url, Some(referer), &[("_token", token)])?;
    parser::parse_episodes_page(&body)
}

fn print_summary_line(item: &AnimeSummary) {
    let mut meta = Vec::new();
    if let Some(kind) = &item.anime_type {
        meta.push(kind.clone());
    }
    if let Some(status) = &item.status {
        meta.push(status.clone());
    }
    if let Some(episodes) = item.episodes {
        meta.push(format!("{episodes} eps"));
    }
    let meta = if meta.is_empty() {
        String::new()
    } else {
        format!(" [{}]", meta.join(" · "))
    };
    println!("· {}{meta}\n  {}", item.title, item.url);
}

fn print_schedule(schedule: &Schedule) {
    if let Some(season) = &schedule.season {
        println!("{season}");
    }
    for day in &schedule.days {
        println!("\n{} ({} animes)", day.day, day.items.len());
        for item in &day.items {
            let mut extra = Vec::new();
            if let Some(ep) = item.last_episode {
                extra.push(format!("últ. cap. {ep}"));
            }
            if let Some(updated) = &item.updated {
                extra.push(updated.clone());
            }
            let extra = if extra.is_empty() {
                String::new()
            } else {
                format!(" ({})", extra.join(", "))
            };
            println!("  · {}{extra}", item.title);
        }
    }
}

fn print_info(info: &AnimeInfo) {
    println!("{}", info.title);
    println!("  URL:      {}", info.url);
    println!("  Slug:     {}", info.slug);
    if let Some(id) = info.id {
        println!("  ID:       {id}");
    }
    let kind = info.anime_type.clone().unwrap_or_default();
    let status = info.status.clone().unwrap_or_default();
    if !kind.is_empty() || !status.is_empty() {
        println!("  Tipo:     {kind}  |  Estado: {status}");
    }
    if let Some(season) = &info.season {
        println!("  Temporada:{season}");
    }
    if !info.genres.is_empty() {
        println!("  Géneros:  {}", info.genres.join(", "));
    }
    if !info.studios.is_empty() {
        println!("  Estudios: {}", info.studios.join(", "));
    }
    if !info.demographics.is_empty() {
        println!("  Demografía: {}", info.demographics.join(", "));
    }
    if !info.languages.is_empty() {
        println!("  Idiomas:  {}", info.languages.join(", "));
    }
    if let Some(duration) = &info.duration {
        println!("  Duración: {duration}");
    }
    if let Some(aired) = &info.aired {
        println!("  Emitido:  {aired}");
    }
    if let Some(quality) = &info.quality {
        println!("  Calidad:  {quality}");
    }
    if let Some(score) = &info.score {
        println!("  Puntuación: {score}");
    }
    if let Some(votes) = &info.votes {
        println!("  Votos:    {votes}");
    }
    if let Some(trailer) = &info.trailer {
        println!("  Trailer:  {trailer}");
    }
    let mut episodes = Vec::new();
    if let Some(total) = info.episodes_total {
        episodes.push(format!("{total} episodios"));
    }
    if let Some(pages) = info.episode_pages {
        episodes.push(format!("{pages} páginas"));
    }
    if let Some(first) = &info.first_episode {
        episodes.push(format!("primero {}", first.number));
    }
    if let Some(last) = &info.last_episode {
        episodes.push(format!("último {}", last.number));
    }
    if !episodes.is_empty() {
        println!("  Episodios: {}", episodes.join(" · "));
    }
    if let Some(image) = &info.image {
        println!("  Imagen:   {image}");
    }
    if let Some(synopsis) = &info.synopsis {
        println!("\nSinopsis:\n  {synopsis}");
    }
    if !info.alternative_titles.is_empty() {
        println!("\nTítulos alternativos:");
        for title in &info.alternative_titles {
            println!("  {}: {}", title.label, title.values.join(" | "));
        }
    }
    if !info.related_titles.is_empty() {
        println!("\nRelacionados:");
        for title in &info.related_titles {
            let kind = title
                .kind
                .as_ref()
                .map(|k| format!(" [{k}]"))
                .unwrap_or_default();
            println!("  · {}{kind}\n    {}", title.title, title.url);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn cmd_download(
    client: &Client,
    target: &str,
    ep: &str,
    out_dir: &Path,
    prefer: &str,
    dry_run: bool,
    with_cover: bool,
    connections: u32,
    json: bool,
    verbose: bool,
) -> Result<i32, Error> {
    let spec = util::parse_episode_spec(ep)?;
    downloader::ensure_wget()?;
    let slug = target_slug(target)?;
    let anime_url = format!("{BASE}/{slug}/");
    let html = client.get(&anime_url, Some(&format!("{BASE}/")))?;
    let mut info = parser::parse_info(&html, &anime_url)?;
    let numbers = match spec {
        EpisodeSpec::Numbers(numbers) => numbers,
        EpisodeSpec::All => resolve_all(client, &html, &mut info, &anime_url, verbose)?,
    };
    std::fs::create_dir_all(out_dir)?;
    let title = if info.title.is_empty() {
        slug.clone()
    } else {
        info.title.clone()
    };
    let cookies = client.cookie_header("jkanime.net");

    let mut report = DownloadReport {
        title: title.clone(),
        slug: slug.clone(),
        directory: out_dir.to_string_lossy().to_string(),
        dry_run,
        cover: None,
        downloaded: 0,
        failed: 0,
        episodes: Vec::new(),
    };

    for number in numbers {
        if !json {
            eprintln!("Episodio {number}…");
        }
        let episode = download_episode(
            client,
            &slug,
            number,
            &title,
            &anime_url,
            out_dir,
            prefer,
            &cookies,
            dry_run,
            verbose,
            json,
            connections as usize,
        );
        if episode.status == "ok" || episode.status == "dry-run" {
            report.downloaded += 1;
        } else {
            report.failed += 1;
        }
        if let Some(error) = &episode.error {
            eprintln!("  episodio {number}: {error}");
        }
        report.episodes.push(episode);
    }

    if with_cover {
        report.cover = download_cover(&info, &anime_url, out_dir, &cookies, dry_run, verbose);
    }

    if json {
        emit_json(&report)?;
    } else {
        println!(
            "\n{}: {} descargado(s), {} fallido(s) en {}",
            report.title, report.downloaded, report.failed, report.directory
        );
        if let Some(cover) = &report.cover {
            println!("Portada: {cover}");
        }
    }

    Ok(if report.failed > 0 { 2 } else { 0 })
}

fn resolve_all(
    client: &Client,
    html: &str,
    info: &mut AnimeInfo,
    anime_url: &str,
    verbose: bool,
) -> Result<Vec<u32>, Error> {
    if let (Some(id), Some(token)) = (info.id, parser::parse_csrf(html)) {
        if let Ok(first) = fetch_episodes(client, id, 1, &token, anime_url) {
            info.episodes_total = Some(first.total);
            info.episode_pages = Some(first.last_page);
            let mut numbers: Vec<u32> = first.data.iter().map(|e| e.number).collect();
            if first.last_page > 1 {
                if let Ok(last) = fetch_episodes(client, id, first.last_page, &token, anime_url) {
                    numbers.extend(last.data.iter().map(|e| e.number));
                }
            }
            if let (Some(min), Some(max)) = (numbers.iter().min(), numbers.iter().max()) {
                log(verbose, format!("episodios disponibles: {min}..={max}"));
                return Ok((*min..=*max).collect());
            }
        }
    }
    if let Some(total) = info.episodes_total {
        return Ok((1..=total).collect());
    }
    Err(Error::parse(
        "no pude determinar la lista de episodios (usa un rango explícito)",
    ))
}

#[allow(clippy::too_many_arguments)]
fn download_episode(
    client: &Client,
    slug: &str,
    number: u32,
    title: &str,
    anime_url: &str,
    out_dir: &Path,
    prefer: &str,
    cookies: &str,
    dry_run: bool,
    verbose: bool,
    json: bool,
    connections: usize,
) -> EpisodeDownload {
    let mut result = EpisodeDownload {
        number,
        player: None,
        stream: None,
        kind: None,
        resolution: None,
        segments: None,
        connections: Some(connections),
        output: None,
        status: "error".to_string(),
        error: None,
        command: None,
    };
    let episode_url = format!("{BASE}/{slug}/{number}/");
    let episode_html = match client.get(&episode_url, Some(anime_url)) {
        Ok(html) => html,
        Err(error) => {
            result.error = Some(error.to_string());
            return result;
        }
    };
    let players = match extractor::parse_players(&episode_html) {
        Ok(players) => players,
        Err(error) => {
            result.error = Some(error.to_string());
            return result;
        }
    };
    if players.is_empty() {
        result.error = Some(format!("sin reproductores internos en {episode_url}"));
        return result;
    }

    let output_path: PathBuf = out_dir.join(episode_filename(title, number));
    let combined = out_dir.join(format!(".jkanime-{}-{number}.ts", std::process::id()));
    let output = output_path.to_string_lossy().to_string();
    let mut errors: Vec<String> = Vec::new();

    for player in extractor::order_players(&players, prefer) {
        if !player.iframe_url.contains("/jkplayer/") {
            errors.push(format!("{}: reproductor externo no soportado", player.name));
            continue;
        }
        log(
            verbose,
            format!("probando reproductor {} ({})", player.name, player.path),
        );
        let iframe = match client.get(&player.iframe_url, Some(&episode_url)) {
            Ok(iframe) => iframe,
            Err(error) => {
                errors.push(format!("{}: {error}", player.name));
                continue;
            }
        };
        let stream = match extractor::extract_stream(&iframe) {
            Ok(Some(stream)) => stream,
            Ok(None) => {
                errors.push(format!("{}: sin URL .mp4/.m3u8", player.name));
                continue;
            }
            Err(error) => {
                errors.push(format!("{}: {error}", player.name));
                continue;
            }
        };
        let kind = if stream.kind == "unknown" {
            match client.content_type(&stream.url, Some(&player.iframe_url)) {
                Some(content_type) => classify_content_type(&content_type, &stream.url),
                None => "mp4".to_string(),
            }
        } else {
            stream.kind.clone()
        };

        let mut media_url = stream.url.clone();
        let mut declared_resolution: Option<String> = None;
        let mut segment_urls: Vec<String> = Vec::new();
        if kind == "hls" {
            let playlist = match client.get(&media_url, Some(&player.iframe_url)) {
                Ok(playlist) => playlist,
                Err(error) => {
                    errors.push(format!("{}: playlist HLS ilegible ({error})", player.name));
                    continue;
                }
            };
            let (variants, segments) = parallel::parse_playlist(&playlist, &media_url);
            if let Some(best) = parallel::best_variant(&variants) {
                declared_resolution = Some(best.resolution.clone());
                media_url = best.url.clone();
                if let Ok(chosen) = client.get(&media_url, Some(&player.iframe_url)) {
                    segment_urls = parallel::parse_playlist(&chosen, &media_url).1;
                }
            } else {
                segment_urls = segments;
            }
            if segment_urls.is_empty() {
                errors.push(format!("{}: playlist HLS sin segmentos", player.name));
                continue;
            }
        }

        let resolution = declared_resolution
            .or_else(|| downloader::probe_resolution(&media_url, &player.iframe_url, cookies));
        let plan = if kind == "hls" {
            downloader::remux_plan(&combined.to_string_lossy(), &output)
        } else {
            downloader::wget_plan(&media_url, &player.iframe_url, cookies, &output)
        };

        result.player = Some(player.name.clone());
        result.stream = Some(media_url.clone());
        result.kind = Some(kind.clone());
        result.resolution = resolution.clone();
        result.segments = if kind == "hls" {
            Some(segment_urls.len())
        } else {
            None
        };
        result.output = Some(output.clone());

        if dry_run {
            result.status = "dry-run".to_string();
            result.command = Some(plan.shell());
            if verbose {
                eprintln!(
                    "  resolución real: {} | {} conexiones | {} fragmentos",
                    resolution.as_deref().unwrap_or("desconocida"),
                    connections,
                    result.segments.unwrap_or(0)
                );
                eprintln!("  comando: {}", plan.shell());
            } else if !json {
                println!("{}", plan.shell());
            }
            return result;
        }

        let outcome = if kind == "hls" {
            match parallel::download_segments(
                client,
                &segment_urls,
                &player.iframe_url,
                connections,
                &combined,
            ) {
                Ok(count) => {
                    result.segments = Some(count);
                    downloader::run(&plan)
                }
                Err(error) => {
                    eprintln!(
                        "  descarga paralela falló ({error}); usando ffmpeg sobre la URL original"
                    );
                    downloader::ensure_ffmpeg().and_then(|_| {
                        downloader::run(&downloader::ffmpeg_plan(
                            &media_url,
                            &player.iframe_url,
                            cookies,
                            &output,
                        ))
                    })
                }
            }
        } else {
            match client.head_info(&media_url, Some(&player.iframe_url)) {
                Some(info) if info.ranges && info.length > 0 => {
                    match parallel::download_ranges(
                        client,
                        &media_url,
                        &player.iframe_url,
                        info.length,
                        connections,
                        &output_path,
                    ) {
                        Ok(count) => {
                            result.segments = Some(count);
                            Ok(())
                        }
                        Err(error) => {
                            eprintln!("  descarga por rangos falló ({error}); usando wget");
                            downloader::run(&downloader::wget_plan(
                                &media_url,
                                &player.iframe_url,
                                cookies,
                                &output,
                            ))
                        }
                    }
                }
                _ => downloader::run(&downloader::wget_plan(
                    &media_url,
                    &player.iframe_url,
                    cookies,
                    &output,
                )),
            }
        };
        let _ = std::fs::remove_file(&combined);

        match outcome {
            Ok(()) => match std::fs::metadata(&output_path) {
                Ok(metadata) if metadata.len() > 0 => {
                    result.status = "ok".to_string();
                    return result;
                }
                Ok(_) => errors.push(format!("{}: archivo vacío", player.name)),
                Err(error) => {
                    errors.push(format!("{}: no se creó {output} ({error})", player.name))
                }
            },
            Err(error) => errors.push(format!("{}: {error}", player.name)),
        }
        let _ = std::fs::remove_file(&output_path);
    }

    result.status = "error".to_string();
    result.error = Some(errors.join(" | "));
    result
}

fn classify_content_type(content_type: &str, url: &str) -> String {
    let value = content_type.to_ascii_lowercase();
    if value.contains("mpegurl") || value.contains("m3u") {
        return "hls".to_string();
    }
    if value.starts_with("video/") || value.contains("octet-stream") {
        return extractor::kind_of(url).to_string();
    }
    let kind = extractor::kind_of(url);
    if kind == "unknown" {
        "mp4".to_string()
    } else {
        kind.to_string()
    }
}

fn download_cover(
    info: &AnimeInfo,
    anime_url: &str,
    out_dir: &Path,
    cookies: &str,
    dry_run: bool,
    verbose: bool,
) -> Option<String> {
    let image = info.image.as_deref()?;
    let extension = extension_of(image).unwrap_or_else(|| "jpg".to_string());
    let filename = format!("{} - Portada.{extension}", sanitize_filename(&info.title));
    let path = out_dir.join(filename);
    let output = path.to_string_lossy().to_string();
    let plan = downloader::wget_plan(image, anime_url, cookies, &output);
    if dry_run {
        log(verbose, format!("portada: {}", plan.shell()));
        return Some(output);
    }
    match downloader::run(&plan) {
        Ok(()) => Some(output),
        Err(error) => {
            eprintln!("no se pudo descargar la portada: {error}");
            None
        }
    }
}
