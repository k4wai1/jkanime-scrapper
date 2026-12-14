# Changelog

Todos los cambios relevantes de este proyecto se documentan aquí. El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el versionado [SemVer](https://semver.org/lang/es/).

## [Unreleased]

### Added

- Workflow `.github/workflows/release.yml` (matriz Debian/Alpine x86_64 y aarch64 en paralelo, tarballs + SHA256 + GitHub Release en tags `v*`).
- `docs/RELEASES.md`.

## [0.4.0] — 2026-12-14

Cambio de rumbo: se elimina la reencodificación y se apuesta por descarga paralela y metadatos reales.

### Added

- **`download --connections <N>`**: conexiones paralelas entre 1 y 32 (8 por defecto) para usar toda la red.
- **`src/parallel.rs`**: `parse_playlist` (`#EXT-X-STREAM-INF`/`RESOLUTION=` y segmentos), `best_variant` (mayor resolución), `download_segments` y `download_ranges` con `std::thread::scope` (sin `tokio`).
- **HLS paralelo**: N hilos bajan los `.ts` a temporales, se concatenan en orden y un `ffmpeg -c copy -movflags +faststart` **local** los remuxea a MP4; fallback a `ffmpeg` sobre la URL original.
- **MP4 por rangos**: `HEAD` para `Content-Length`/`Accept-Ranges`; si hay rangos, `connections×4` descargas `Range: bytes=...` en paralelo concatenadas al `.mp4`; si no, `wget --continue --tries=5`.
- **Reintentos parciales**: `fetch_parts` devuelve los índices fallidos y `fetch_with_retries` reintenta solo esos fragmentos/rangos (no todo el episodio) en hasta 3 rondas, bajando de `N → 4 → 1` conexiones y con pausas de 1,5 s × ronda; avisa por stderr `N fragmentos fallidos (...); reintentando con X conexiones`.
- **Cliente compartido**: `download_to_file`, `head_info` (`HeadInfo { length, ranges }`) y jar de cookies con `Mutex` para que `Client` sea `Send+Sync`.
- **JSON de descarga**: `resolution` (`Option<String>`, p. ej. `"1920x1080"`), `segments` (`Option<usize>`) y `connections` (`Option<usize>`).
- **Metadatos**: `AnimeSummary.short_title`/`base64_id`; `AnimeInfo.related_titles` (desde `.temporadas_tab`), `trailer` (YouTube) y `votes`; `EpisodeRef.image_file`/`timestamp`.
- **Tests**: 3 nuevos en `src/parallel.rs` (variantes/variante máxima, segmentos, resolución de URLs). Suite total: **29 tests**.

### Changed

- `ffmpeg` pasa a usarse solo como **remux local** (`-c copy`), salvo el fallback de HLS sobre la URL original.
- Los segmentos y rangos de descarga **no** aplican `--delay-ms` (ese retardo es de scraping).

### Removed

- `--quality`, `ffmpeg_quality_plan`, `probe_height` y los campos `quality`/`source_height`/`transcoded`.
- Toda reencodificación: ya no se fabrica 720p desde 1080p ni se inventan resoluciones.

### Notes

- `Kamiina Botan, Yoeru Sugata wa Yuri no Hana` (slug `kamiina-botan-yoeru-sugata-wa-yuri-no-hana`) sirve un HLS de **una sola rendición 1920×1080**, sin variantes 720p; su playlist de Desu tiene **395 segmentos**.
- Medición real en ese episodio: secuencial **2,1 MB en 35 s (~60 KB/s)**; con **16 conexiones** **62 MB en 45 s (~1,4 MB/s)** y 105/395 segmentos, unas **20×** más rápido. La descarga completa con 8 conexiones entregó un MP4 válido de **240 MB**, H.264 1920×1080 + AAC y 23:40.
- Licencia cambiada a **GPL-3.0-or-later**; texto completo en `LICENSE`.

## [0.3.0] — 2026-12-14

### Añadido

- **`download --quality <ALTURA>`**: altura objetivo entre 240 y 4320 (p. ej. `--quality 720`). Detecta la altura de la fuente y reencodifica solo si es superior.
- **`downloader::probe_height`**: sondea la altura real del stream con `ffprobe` y las mismas cabeceras (`User-Agent`, `Referer`, `Origin`, `Cookie`), tomando el máximo si hay varias rendiciones.
- **`downloader::ffmpeg_quality_plan`**: plan de reencodificación con `-vf scale=-2:<altura> -c:v libx264 -preset veryfast -crf 20 -c:a copy -movflags +faststart`.
- **Sufijo de calidad** en el nombre: `<Título> - Episodio NN - <altura>p.mp4` cuando se reencodifica; sin sufijo cuando se conserva la fuente.
- **Campos JSON** en `EpisodeDownload`: `quality` (valor solicitado con `--quality`), `source_height` (altura detectada, opcional) y `transcoded` (bool, siempre presente).
- **Test** `ffmpeg_quality_plan_scales_to_target_height` en `src/downloader.rs`.

### Notes

- El HLS de `Kamiina Botan, Yoeru Sugata wa Yuri no Hana` (slug `kamiina-botan-yoeru-sugata-wa-yuri-no-hana`) es de **una sola rendición 1080p**: sin `#EXT-X-STREAM-INF` ni `RESOLUTION=`. No hay variante 720p en el sitio; `--quality 720` reencodifica desde 1080p.
- Se verificó una **muestra de 10 s** del comando generado con `-t 10`: produjo un MP4 H.264 **1280×720 + AAC** de 10,009 s (comprobado con `ffprobe`). La descarga completa en 1080p a la velocidad observada del CDN tardaría horas; por eso la verificación se hizo con muestra acotada.
- En este anime, el reproductor **Tengu** inyecta URLs de imágenes de `tiktokcdn.com` en su playlist; el reproductor **Desu** (prioridad por defecto) entrega los segmentos reales de `ducvomes.com`.

## [0.2.0] — 2026-12-13

Primera versión pública con el conjunto completo de capacidades de scraping y descarga.

### Añadido

- **CLI `jkanime`** (crate `jkanime-scrapper`) con subcomandos `search`, `year`, `schedule`, `info` y `download`.
- **Opciones globales**: `--json` (stdout limpio, logs a stderr), `--delay-ms` (800 ms por defecto), `--timeout` (60 s por defecto, mínimo 5 s) y `-v`/`-vv` repetible.
- **Búsqueda** de animes por nombre (`--page` se envía por compatibilidad; el sitio devuelve una sola página de resultados).
- **Directorio por año** (`year [YYYY]`) con filtro de estado (`--status emision|finalizado|estrenos`, tolerante a sinónimos) y paginación.
- **Horario semanal** (`schedule`) con día, último capítulo y actualización relativa.
- **Ficha completa** (`info <slug-o-url>`) con sinopsis, géneros, estudios, temporada, demografía, idiomas, duración, emisión, estado, calidad, puntuación, títulos alternativos, id y rango de episodios.
- **Descarga** (`download <slug-o-url> --ep <SPEC>`) con especificación `5`, `1-12`, `1,3,5` o `all` (también `todos`/`*`).
- **Resolución de reproductores `jkplayer`**: parseo de `video[n]` y `#btn-show-n`, prioridad configurable con `--player` (por defecto `desu,nozomi,yu,magi`), decodificación `atob`/base64, `loadSource`, `file:`/`src:`/`url:` y `<source>`.
- **Preferencia MP4 sobre HLS** y clasificación por `Content-Type` cuando la extensión es desconocida.
- **Descarga HLS con `ffmpeg -c copy`** (remux sin recodificar) y **MP4 con `wget --continue --tries=5`**, con fallback automático a `ffmpeg` si `wget` falla.
- **Cadena de fallback por reproductor**: si la extracción o la descarga fallan, se elimina el archivo parcial y se prueba el siguiente reproductor de la prioridad.
- **Cabeceras requeridas** en descargas: `User-Agent`, `Referer`, `Origin` y `Cookie`.
- **Portada opcional** con `--with-cover` (`<Título> - Portada.<ext>`).
- **Modo `--dry-run`** que imprime la URL resuelta y el comando sin descargar.
- **Cliente HTTP síncrono** (`ureq` + rustls + gzip): jar de cookies por host, cabeceras de navegador, rate limit y reintentos con backoff para `429`/`5xx`/transporte.
- **Sesión y CSRF**: token del `<meta name="csrf-token">` y cookie de sesión para `POST /ajax/episodes/<id>/<página>`.
- **Errores tipados** (`Error`) con códigos de salida `0` (éxito), `1` (error) y `2` (descarga con fallos parciales).
- **Tests unitarios** con fixtures en `util`, `parser`, `extractor` y `downloader` (spec de episodios, sanitización, búsqueda, paginator, horario, ficha, CSRF, episodios, reproductores, streams y planes de descarga).
- **Perfil `release`** optimizado por tamaño: `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`.

### Notas de rendimiento

- Sin navegador headless ni runtime asíncrono: no se usa Chromium/Playwright/Fantoccini ni `tokio`.
- Objetivo de memoria: **< 15 MB RSS**; medido en release (2026-12-13, binario final): **9.6 MB** (`info`), **6.5 MB** (`search`) y **6.6 MB** (`schedule`), binario `strip` de ~4 MB. El video se descarga en procesos externos.
