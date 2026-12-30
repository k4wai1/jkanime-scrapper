use crate::error::Error;
use crate::models::{
    AltTitle, AnimeInfo, AnimeSummary, EpisodesPage, RelatedTitle, Schedule, ScheduleDay,
    ScheduleEntry,
};
use crate::util::{absolute, parse_last_number, slug_from_url};
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;

fn selector(css: &str) -> Result<Selector, Error> {
    Selector::parse(css).map_err(|_| Error::parse(format!("selector CSS inválido: {css}")))
}

fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn text_of(element: &ElementRef<'_>) -> String {
    normalize(&element.text().collect::<Vec<_>>().join(" "))
}

fn unescape(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn image_from_pic(pic: &ElementRef<'_>) -> Option<String> {
    for attr in ["data-setbg", "data-bg", "data-background"] {
        if let Some(value) = pic.value().attr(attr) {
            let value = value.trim();
            if !value.is_empty() {
                return Some(absolute(&unescape(value)));
            }
        }
    }
    if let Some(style) = pic.value().attr("style") {
        if let Some(start) = style.find("url(") {
            let rest = &style[start + 4..];
            let end = rest.find(')').unwrap_or(rest.len());
            let url = rest[..end].trim().trim_matches(['"', '\'']).trim();
            if !url.is_empty() {
                return Some(absolute(&unescape(url)));
            }
        }
    }
    if let Some(src) = pic.value().attr("src") {
        return Some(absolute(&unescape(src)));
    }
    None
}

pub fn parse_csrf(html: &str) -> Option<String> {
    let re = Regex::new(r#"name="csrf-token"\s+content="([^"]+)""#).ok()?;
    re.captures(html).map(|c| c[1].to_string())
}

pub fn parse_search(html: &str) -> Result<Vec<AnimeSummary>, Error> {
    let doc = Html::parse_document(html);
    let item_sel = selector("div.anime__item")?;
    let anchor_sel = selector("a[href]")?;
    let title_sel = selector("h5 a")?;
    let pic_sel = selector(".anime__item__pic")?;
    let li_sel = selector("li")?;

    let mut items = Vec::new();
    for item in doc.select(&item_sel) {
        let Some(anchor) = item.select(&anchor_sel).next() else {
            continue;
        };
        let Some(href) = anchor.value().attr("href") else {
            continue;
        };
        let url = absolute(href);
        if !url.contains("jkanime.net/") {
            continue;
        }
        let title = item
            .select(&title_sel)
            .next()
            .map(|e| text_of(&e))
            .filter(|t| !t.is_empty())
            .or_else(|| Some(text_of(&anchor)));
        let Some(title) = title else { continue };

        let image = item
            .select(&pic_sel)
            .next()
            .and_then(|pic| image_from_pic(&pic));

        let mut status = None;
        let mut anime_type = None;
        for li in item.select(&li_sel) {
            let value = text_of(&li);
            if value.is_empty() {
                continue;
            }
            if li.value().classes().any(|c| c == "anime") {
                anime_type = Some(value);
            } else if status.is_none() {
                status = Some(value);
            }
        }

        items.push(AnimeSummary {
            title,
            slug: slug_from_url(&url),
            url,
            anime_type,
            status,
            image,
            episodes: None,
            synopsis: None,
            studios: None,
            anime_id: None,
            short_title: None,
            base64_id: None,
        });
    }
    Ok(items)
}

pub fn extract_paginator(html: &str) -> Option<Value> {
    let marker = "{\"current_page\"";
    let mut search_from = 0usize;
    while let Some(offset) = html[search_from..].find(marker) {
        let start = search_from + offset;
        if let Some(end) = matching_brace(html, start) {
            if let Ok(value) = serde_json::from_str::<Value>(&html[start..end]) {
                return Some(value);
            }
        }
        search_from = start + marker.len();
    }
    None
}

fn matching_brace(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for (index, byte) in bytes.iter().enumerate().skip(start) {
        if in_string {
            if escaped {
                escaped = false;
            } else if *byte == b'\\' {
                escaped = true;
            } else if *byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
    }
    None
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn parse_year(html: &str) -> Result<(Vec<AnimeSummary>, u32, u32), Error> {
    let paginator = extract_paginator(html)
        .ok_or_else(|| Error::parse("el directorio no contiene el bloque JSON de resultados"))?;
    let last_page = paginator
        .get("last_page")
        .and_then(Value::as_u64)
        .unwrap_or(1) as u32;
    let total = paginator.get("total").and_then(Value::as_u64).unwrap_or(0) as u32;
    let data = paginator
        .get("data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut items = Vec::with_capacity(data.len());
    for entry in &data {
        let title = string_field(entry, "title")
            .or_else(|| string_field(entry, "short_title"))
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let url = string_field(entry, "url").unwrap_or_else(|| {
            format!(
                "https://jkanime.net/{}/",
                string_field(entry, "slug").unwrap_or_default()
            )
        });
        let slug = string_field(entry, "slug").unwrap_or_else(|| slug_from_url(&url));
        items.push(AnimeSummary {
            title,
            slug,
            url,
            anime_type: string_field(entry, "tipo").or_else(|| string_field(entry, "type")),
            status: string_field(entry, "estado"),
            image: string_field(entry, "image"),
            episodes: entry
                .get("episodes")
                .or_else(|| entry.get("episodios"))
                .and_then(Value::as_u64)
                .map(|n| n as u32),
            synopsis: string_field(entry, "synopsis"),
            studios: string_field(entry, "studios"),
            anime_id: entry.get("id").and_then(Value::as_u64),
            short_title: string_field(entry, "short_title"),
            base64_id: string_field(entry, "base64_id"),
        });
    }
    Ok((items, last_page, total))
}

pub fn parse_schedule(html: &str) -> Result<Schedule, Error> {
    let doc = Html::parse_document(html);
    let season = doc
        .select(&selector("title")?)
        .next()
        .map(|e| text_of(&e))
        .and_then(|title| {
            Regex::new(r"Horario\s+(.+?)\s*\(")
                .ok()
                .and_then(|re| re.captures(&title))
                .map(|c| c[1].trim().to_string())
        });

    let section_sel = selector("div.semana")?;
    let h2_sel = selector("h2")?;
    let entry_sel = selector("div.box.img")?;
    let anchor_sel = selector("a[href]")?;
    let img_sel = selector("img")?;
    let span_sel = selector("span")?;
    let time_sel = selector("time")?;

    let mut days = Vec::new();
    for section in doc.select(&section_sel) {
        let day = section
            .select(&h2_sel)
            .next()
            .map(|e| text_of(&e))
            .unwrap_or_default();
        if day.is_empty() {
            continue;
        }
        let mut items = Vec::new();
        for entry in section.select(&entry_sel) {
            let Some(anchor) = entry.select(&anchor_sel).next() else {
                continue;
            };
            let Some(href) = anchor.value().attr("href") else {
                continue;
            };
            let url = absolute(href);
            let title = entry
                .value()
                .attr("title")
                .map(unescape)
                .filter(|t| !t.trim().is_empty())
                .or_else(|| {
                    entry
                        .select(&img_sel)
                        .next()
                        .and_then(|img| img.value().attr("title"))
                        .map(unescape)
                })
                .unwrap_or_else(|| slug_from_url(&url));
            let image = entry
                .select(&img_sel)
                .next()
                .and_then(|img| img.value().attr("src"))
                .map(|src| absolute(&unescape(src)));
            let last_episode = entry
                .select(&span_sel)
                .next()
                .and_then(|span| parse_last_number(&text_of(&span)));
            let updated = entry
                .select(&time_sel)
                .next()
                .map(|e| text_of(&e))
                .filter(|t| !t.is_empty());
            items.push(ScheduleEntry {
                title: normalize(&title),
                slug: slug_from_url(&url),
                url,
                image,
                last_episode,
                updated,
            });
        }
        if !items.is_empty() {
            days.push(ScheduleDay { day, items });
        }
    }

    let order = [
        "lunes",
        "martes",
        "miércoles",
        "miercoles",
        "jueves",
        "viernes",
        "sábado",
        "sabado",
        "domingo",
    ];
    days.sort_by_key(|day| {
        let key = day.day.to_ascii_lowercase();
        order
            .iter()
            .position(|d| key.starts_with(d))
            .unwrap_or(order.len())
    });

    Ok(Schedule { season, days })
}

pub fn parse_episodes_page(body: &str) -> Result<EpisodesPage, Error> {
    serde_json::from_str::<EpisodesPage>(body).map_err(|e| {
        let head: String = body.chars().take(120).collect();
        Error::Json(format!("respuesta de episodios inválida ({e}): {head}"))
    })
}

pub fn parse_info(html: &str, page_url: &str) -> Result<AnimeInfo, Error> {
    let doc = Html::parse_document(html);
    let mut info = AnimeInfo {
        url: page_url.to_string(),
        slug: slug_from_url(page_url),
        ..Default::default()
    };

    if let Some(guardar) = doc.select(&selector("#guardar-anime[data-anime]")?).next() {
        info.id = guardar
            .value()
            .attr("data-anime")
            .and_then(|v| v.trim().parse().ok());
    }

    if let Some(title) = doc.select(&selector(".anime_info h3")?).next() {
        info.title = text_of(&title);
    }
    if info.title.is_empty() {
        if let Ok(sel) = selector("h1.anime-title") {
            if let Some(title) = doc.select(&sel).next() {
                info.title = text_of(&title);
            }
        }
    }
    if info.title.is_empty() {
        return Err(Error::NotFound(format!(
            "ficha de anime en {page_url} (¿slug incorrecto?)"
        )));
    }

    info.synopsis = doc
        .select(&selector(".anime_info p.scroll")?)
        .next()
        .map(|e| normalize(&e.text().collect::<Vec<_>>().join(" ")))
        .filter(|t| !t.is_empty());
    if info.synopsis.is_none() {
        if let Ok(sel) = selector("p.anime-synopsis") {
            info.synopsis = doc
                .select(&sel)
                .next()
                .map(|e| normalize(&e.text().collect::<Vec<_>>().join(" ")))
                .filter(|t| !t.is_empty());
        }
    }

    info.image = doc
        .select(&selector(".anime_pic img")?)
        .next()
        .and_then(|e| e.value().attr("src"))
        .map(|s| absolute(&unescape(s)));
    if info.image.is_none() {
        if let Ok(movpic) = selector(".movpic img") {
            info.image = doc
                .select(&movpic)
                .next()
                .and_then(|e| e.value().attr("src"))
                .map(|s| absolute(&unescape(s)));
        }
    }

    let data_block = doc.select(&selector("div.anime_data")?).next();
    if let Some(block) = data_block {
        for li in block.select(&selector("li")?) {
            let raw = text_of(&li);
            if raw.is_empty() {
                continue;
            }
            let label = li
                .select(&selector("span")?)
                .next()
                .map(|e| text_of(&e))
                .unwrap_or_default();
            let label_lc = label.trim_end_matches(':').trim().to_ascii_lowercase();
            let links: Vec<String> = li
                .select(&selector("a")?)
                .map(|a| text_of(&a))
                .filter(|t| !t.is_empty())
                .collect();
            let value = raw
                .strip_prefix(&label)
                .unwrap_or(&raw)
                .trim_start_matches([':', ' '])
                .trim()
                .to_string();

            match label_lc.as_str() {
                "tipo" => info.anime_type = Some(value),
                "generos" | "géneros" => {
                    info.genres = if links.is_empty() {
                        split_list(&value)
                    } else {
                        links
                    }
                }
                "studios" | "estudios" => {
                    info.studios = if links.is_empty() {
                        split_list(&value)
                    } else {
                        links
                    }
                }
                "temporada" => {
                    info.season = links.first().cloned().or(Some(value));
                }
                "demografia" | "demografía" => {
                    info.demographics = if links.is_empty() {
                        split_list(&value)
                    } else {
                        links
                    };
                }
                "idiomas" => {
                    info.languages = if links.is_empty() {
                        split_list(&value)
                    } else {
                        links
                    };
                }
                "episodios" => {
                    if let Ok(n) = value.parse::<u32>() {
                        if n > 0 {
                            info.episodes_total = Some(n);
                        }
                    }
                }
                "duracion" | "duración" => info.duration = Some(value).filter(|v| !v.is_empty()),
                "emitido" => info.aired = Some(value).filter(|v| !v.is_empty()),
                "estado" => {
                    let state = li
                        .select(&selector("div")?)
                        .next()
                        .map(|e| text_of(&e))
                        .unwrap_or(value);
                    info.status = Some(state).filter(|v| !v.is_empty());
                }
                "calidad" => info.quality = Some(value).filter(|v| !v.is_empty()),
                "puntuacion" | "puntuación" => info.score = Some(value).filter(|v| !v.is_empty()),
                _ => {}
            }
        }
    }

    info.alternative_titles = parse_alternative_titles(html);
    info.related_titles = parse_related_titles(&doc);

    info.trailer = doc
        .select(&selector(".anime_trailer iframe[src]")?)
        .next()
        .and_then(|e| e.value().attr("src"))
        .map(|src| absolute(&unescape(src)))
        .filter(|src| src.contains("youtube") || src.contains("youtu.be"));
    info.votes = doc
        .select(&selector(".votar .vot")?)
        .next()
        .map(|e| text_of(&e))
        .filter(|t| !t.is_empty());

    if let Some(last) = doc.select(&selector("#uep")?).next() {
        if let Some(href) = last.value().attr("href") {
            let url = absolute(href);
            let number = url
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .and_then(|n| n.parse::<u32>().ok())
                .or_else(|| parse_last_number(&text_of(&last)));
            if let Some(number) = number {
                info.last_episode = Some(crate::models::EpisodeRef {
                    number,
                    id: None,
                    title: Some(text_of(&last)),
                    url,
                    image_file: None,
                    timestamp: None,
                });
            }
        }
    }

    Ok(info)
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_related_titles(doc: &Html) -> Vec<RelatedTitle> {
    let Ok(section) = selector(".temporadas_tab") else {
        return Vec::new();
    };
    let Ok(anchor_sel) = selector("a[href]") else {
        return Vec::new();
    };
    let Some(block) = doc.select(&section).next() else {
        return Vec::new();
    };
    let kind_re = Regex::new(r"\((OVA|ONA|Pel[ií]cula|Serie|Especial)\)\s*$").ok();
    let mut out = Vec::new();
    for anchor in block.select(&anchor_sel) {
        let Some(href) = anchor.value().attr("href") else {
            continue;
        };
        let url = absolute(href);
        if !url.contains("jkanime.net/") {
            continue;
        }
        let raw = text_of(&anchor);
        if raw.is_empty() || out.iter().any(|item: &RelatedTitle| item.url == url) {
            continue;
        }
        let kind = kind_re
            .as_ref()
            .and_then(|re| re.captures(&raw))
            .map(|c| c[1].to_string());
        let title = kind
            .as_ref()
            .map(|k| {
                let suffix = format!("({k})");
                raw.strip_suffix(&suffix).unwrap_or(&raw).trim().to_string()
            })
            .unwrap_or(raw);
        out.push(RelatedTitle { title, url, kind });
    }
    out
}

fn parse_alternative_titles(html: &str) -> Vec<AltTitle> {
    let Some(marker) = html.find("altert alternativost") else {
        return Vec::new();
    };
    let start = html[..marker].rfind('<').unwrap_or(marker);
    let Some(end) = html[marker..].find("</div>").map(|e| marker + e) else {
        return Vec::new();
    };
    let block = &html[start..end];
    let Ok(tag_re) = Regex::new(r"<[^>]+>") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for part in block.split("<b class=\"t\">").skip(1) {
        let Some((label_html, rest)) = part.split_once("</b>") else {
            continue;
        };
        let label = normalize(&unescape(&tag_re.replace_all(label_html, " ")));
        if label.is_empty() {
            continue;
        }
        let chunk = tag_re.replace_all(rest, "\n");
        let mut values = Vec::new();
        for line in chunk.split('\n') {
            let line = normalize(&unescape(line));
            if line.is_empty() || line.eq_ignore_ascii_case(&label) {
                continue;
            }
            if !values.contains(&line) {
                values.push(line);
            }
        }
        if !values.is_empty() {
            out.push(AltTitle { label, values });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH_HTML: &str = r#"
    <div class="row page_directorio">
      <div class="col-lg-2"><div class="anime__item">
        <a href="https://jkanime.net/one-piece/"><div class="g-0 anime__item__pic set-bg" data-setbg="https://cdn.jkdesa.com/assets/images/animes/image/one-piece.jpg"></div></a>
        <div class="anime__item__text"><ul><li>En emision</li><li class="anime">Serie</li></ul>
        <h5><a href="https://jkanime.net/one-piece/">One Piece</a></h5></div>
      </div></div>
    </div>"#;

    #[test]
    fn parses_search_items() {
        let items = parse_search(SEARCH_HTML).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "One Piece");
        assert_eq!(items[0].slug, "one-piece");
        assert_eq!(items[0].status.as_deref(), Some("En emision"));
        assert_eq!(items[0].anime_type.as_deref(), Some("Serie"));
        assert_eq!(
            items[0].image.as_deref(),
            Some("https://cdn.jkdesa.com/assets/images/animes/image/one-piece.jpg")
        );
    }

    #[test]
    fn parses_directory_paginator() {
        let json = serde_json::json!({
            "current_page": 2,
            "last_page": 11,
            "total": 323,
            "data": [{
                "id": 5156,
                "title": "Fool Night",
                "synopsis": "Sinopsis de prueba",
                "image": "https://cdn/x.jpg",
                "studios": "ABC",
                "slug": "fool-night",
                "type": "ONA",
                "status": "finished",
                "url": "https://jkanime.net/fool-night/",
                "estado": "Concluido",
                "tipo": "ONA"
            }]
        });
        let html = format!("<script>var pagination = {json};</script>");
        let (items, last_page, total) = parse_year(&html).unwrap();
        assert_eq!(last_page, 11);
        assert_eq!(total, 323);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Fool Night");
        assert_eq!(items[0].status.as_deref(), Some("Concluido"));
        assert_eq!(items[0].anime_type.as_deref(), Some("ONA"));
    }

    #[test]
    fn parses_schedule_days() {
        let html = r#"
        <title>Horario Temporada Otoño 2026 ( Octubre - Noviembre )</title>
        <div class='box semana'>
          <h2><i class="ti ti-calendar-clock"></i> Lunes</h2>
          <div class="cajas">
            <div title="Fool Night" class='box img'>
              <div class="boxx"><a href="https://jkanime.net/fool-night/"><img src="https://cdn/f.jpg"></a></div>
              <div class="last"><a href="https://jkanime.net/fool-night/"><span>Último capítulo: 10 </span><time>hace 5 días</time></a></div>
            </div>
          </div>
        </div>
        <div class='box semana'>
          <h2><i class="ti"></i> Domingo</h2>
          <div class="cajas">
            <div title="One Piece" class='box img'>
              <div class="boxx"><a href="https://jkanime.net/one-piece/"><img src="https://cdn/o.jpg"></a></div>
              <div class="last"><a href="https://jkanime.net/one-piece/"><span>Último capítulo: 1180 </span><time>hace 2 días</time></a></div>
            </div>
          </div>
        </div>"#;
        let schedule = parse_schedule(html).unwrap();
        assert_eq!(schedule.season.as_deref(), Some("Temporada Otoño 2026"));
        assert_eq!(schedule.days.len(), 2);
        assert_eq!(schedule.days[0].day, "Lunes");
        assert_eq!(schedule.days[0].items[0].last_episode, Some(10));
        assert_eq!(
            schedule.days[0].items[0].updated.as_deref(),
            Some("hace 5 días")
        );
        assert_eq!(schedule.days[1].day, "Domingo");
    }

    const INFO_HTML: &str = r#"
    <div class="anime__details__content">
      <div class="anime_pic pc"><img src="https://cdn/one-piece.jpg"></div>
      <div id="guardar-anime" class="guardar_anime" data-anime="201"></div>
      <div class="col-lg-10"><div class="anime_info">
        <h3>One Piece</h3>
        <p class="scroll">Una historia épica de piratas.</p>
      </div></div>
      <div class="card mt-3 anime_data pc"><div class="card-bod"><ul>
        <li rel="tipo"><span>Tipo:</span> Serie</li>
        <li><span>Generos:</span> <a href="/genero/accion/">Accion</a>, <a href="/genero/aventura/">Aventura</a></li>
        <li><span>Studios:</span> <a href="/studio/18/">Toei Animation</a></li>
        <li><span>Temporada:</span> <a href="/temporada/otono-1999">Otoño 1999</a></li>
        <li><span>Demografia:</span> <a href="/genero/shounen/">Shounen</a></li>
        <li><span>Idiomas:</span> <a href="/idioma/japones">Japones</a></li>
        <li><span>Episodios:</span> 0</li>
        <li><span>Duracion:</span> 24 min. por episodio</li>
        <li><span> Emitido: </span> Miercoles, 20 de Octubre de 1999</li>
        <li><span>Estado:</span> <div class="enemision currently">En emision</div></li>
        <li><span>Calidad:</span> 720p</li>
        <li><span>Puntuación:</span> 8.73</li>
      </ul></div></div>
      <div class="rounded bg-dark mt-2 altert alternativost">
        <h5>Titulos Alternativos</h5>
        <div id="c" class="related_div">
          <b class="t">Sinonimos</b> OP
          <b class="t">Ingles</b> One Piece
          <b class="t">Japones</b> ONE PIECE
        </div>
      </div>
      <div id="proxep"><a href="https://jkanime.net/one-piece/1180/" id="uep">One Piece - 1180</a></div>
    </div>"#;

    #[test]
    fn parses_full_info() {
        let info = parse_info(INFO_HTML, "https://jkanime.net/one-piece/").unwrap();
        assert_eq!(info.title, "One Piece");
        assert_eq!(info.id, Some(201));
        assert_eq!(info.slug, "one-piece");
        assert_eq!(
            info.synopsis.as_deref(),
            Some("Una historia épica de piratas.")
        );
        assert_eq!(info.anime_type.as_deref(), Some("Serie"));
        assert_eq!(info.status.as_deref(), Some("En emision"));
        assert_eq!(info.genres, vec!["Accion", "Aventura"]);
        assert_eq!(info.studios, vec!["Toei Animation"]);
        assert_eq!(info.season.as_deref(), Some("Otoño 1999"));
        assert_eq!(info.languages, vec!["Japones"]);
        assert_eq!(info.duration.as_deref(), Some("24 min. por episodio"));
        assert_eq!(info.score.as_deref(), Some("8.73"));
        assert_eq!(info.last_episode.as_ref().unwrap().number, 1180);
        assert_eq!(info.alternative_titles.len(), 3);
        assert_eq!(info.alternative_titles[0].values, vec!["OP"]);
    }

    #[test]
    fn missing_info_is_not_found() {
        let err =
            parse_info("<html><body>404</body></html>", "https://jkanime.net/nope/").unwrap_err();
        matches!(err, Error::NotFound(_));
    }

    #[test]
    fn extracts_csrf_token() {
        let html = r#"<meta name="csrf-token" content="abc123">"#;
        assert_eq!(parse_csrf(html).as_deref(), Some("abc123"));
    }

    #[test]
    fn parses_episodes_json() {
        let body = r#"{"current_page":1,"last_page":74,"total":1180,"data":[{"id":4989,"number":1,"title":"One Piece 1"}]}"#;
        let page = parse_episodes_page(body).unwrap();
        assert_eq!(page.total, 1180);
        assert_eq!(page.data[0].number, 1);
    }
}
