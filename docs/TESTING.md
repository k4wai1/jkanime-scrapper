# Pruebas

Las pruebas unitarias viven en cada módulo (`#[cfg(test)] mod tests`) y usan **fixtures HTML/JSON/playlists embebidos**. No tocan la red ni ejecutan `wget`/`ffmpeg`: los planes de descarga se prueban inspeccionando sus argumentos. La suite actual tiene **29 tests** (3 de ellos en `parallel.rs`).

## Ejecutar

```bash
# Toda la suite
cargo test

# Con salida detallada
cargo test -- --nocapture

# Solo un módulo
cargo test parser
cargo test extractor
cargo test downloader
cargo test parallel
cargo test util

# Un test concreto
cargo test parses_full_info
```

> No se requiere conexión a internet. `cargo test` compila y ejecuta los tests; no descarga nada.

## Qué cubre cada grupo

| Módulo | Tests | Qué verifica |
|--------|-------|--------------|
| `util` | `parse_single_episode`, `parse_range_and_list`, `parse_all`, `reject_inverted_range` | Parsing de `--ep`: número, rango, lista combinada, `all` y rechazo de rangos invertidos. |
| `util` | `sanitize_dangerous_filename`, `episode_file_name_pads` | Sanitización de nombres peligrosos y formato `"Título - Episodio NN.mp4"` (padding a 2 dígitos, sin truncar números mayores). |
| `util` | `slug_from_any_target`, `encode_search_query` | Extracción de slug desde slug/URL/dominio y codificación de la query (`%20`). |
| `util` | `year_is_plausible` | `current_year()` devuelve un año ≥ 2025 (usa aritmética de días, sin dependencias). |
| `parser` | `parses_search_items` | `div.anime__item`: título, slug, estado, tipo e imagen `data-setbg`. |
| `parser` | `parses_directory_paginator` | Extracción del paginator Laravel incrustado: `last_page`, `total`, `data[]` con `title`/`estado`/`tipo`. |
| `parser` | `parses_schedule_days` | `div.semana`/`h2`/`div.box.img`, temporada desde `<title>`, último capítulo y `<time>`; orden de días. |
| `parser` | `parses_full_info`, `missing_info_is_not_found` | Ficha completa (id, sinopsis, géneros, estudios, temporada, idiomas, duración, estado, puntuación, `#uep`, títulos alternativos) y `NotFound` cuando falta el título. |
| `parser` | `extracts_csrf_token`, `parses_episodes_json` | Token del `<meta name="csrf-token">` y deserialización de la página de episodios. |
| `extractor` | `parses_players_and_names`, `orders_players_by_preference` | Parseo de `video[n]` + `#btn-show-n` (nombre/path) y orden por `--player` (`desu,nozomi,yu,magi`). |
| `extractor` | `extracts_atob_stream`, `extracts_load_source_stream` | Decodificación base64 de `atob(...)` y `hls.loadSource(...)` → `kind = hls`. |
| `extractor` | `prefers_direct_mp4`, `ignores_unknown_payloads` | Preferencia de `.mp4` directo sobre `.m3u8` y descarte de payloads sin video. |
| `downloader` | `wget_includes_required_flags`, `wget_omits_empty_cookie_header` | `--continue`, `--tries=5`, `Referer`, `Origin`, `User-Agent`, `Cookie` solo si existe. |
| `downloader` | `ffmpeg_copies_hls_with_headers` | `-headers` con `Referer`/`Origin`/`User-Agent`, `-c copy` y salida. |
| `downloader` | `shell_plan_quotes_spaces` | Quoting de rutas con espacios en `CommandPlan::shell()`. |
| `parallel` | `parses_master_variants_and_chooses_best` | Parsea `#EXT-X-STREAM-INF`/`RESOLUTION=`, resuelve la URL de cada variante y `best_variant` elige `1920x1080`. |
| `parallel` | `parses_media_segments_and_ignores_comments` | Extrae solo los segmentos de una playlist de medios (`.ts`) e ignora comentarios y `#EXT-X-ENDLIST`. |
| `parallel` | `resolves_absolute_root_and_relative_urls` | Resolución de URLs `/b/1.ts` (raíz) y `1.ts` (relativa al directorio de la playlist). |

## Verificación manual contra el sitio real (sin descargar)

Usa `--dry-run` para resolver reproductor, stream y comando **sin ejecutar** `wget`/`ffmpeg`. Añade `--json` para validar el contrato de salida. Ajusta `--delay-ms` para no saturar el sitio.

| Paso | Comando | Resultado esperado |
|------|---------|--------------------|
| Compila | `cargo build --release` | Binario en `target/release/jkanime`. |
| Ayuda | `jkanime --help` | Opciones globales y subcomandos listados. |
| Búsqueda | `jkanime search "one piece"` | Lista con título, tipo/estado y URL. |
| Búsqueda JSON | `jkanime --json search "one piece"` | JSON con `query`, `page`, `count`, `items[]`. |
| Búsqueda paginada | `jkanime search "one piece" --page 2` | Misma lista: el sitio actual no pagina la búsqueda (se envía `?p=N`, pero devuelve el mismo resultado). |
| Directorio | `jkanime year 2026 --status emision` | Cabecera con página/total y animes del año. |
| Directorio JSON | `jkanime --json year 2026 --status finalizados` | JSON con `year`, `page`, `last_page`, `total`, `items[]`. |
| Horario | `jkanime schedule` | Días ordenados con último capítulo y actualización. |
| Ficha | `jkanime info one-piece` | Datos, episodios y sinopsis. |
| Ficha JSON | `jkanime --json info one-piece` | JSON con `id`, metadatos y `first_episode`/`last_episode`. |
| Ficha por URL | `jkanime info https://jkanime.net/one-piece/` | Misma salida que por slug. |
| Solo comando | `jkanime download one-piece --ep 1 --dry-run` | Imprime la línea `wget`/`ffmpeg` sin descargar. |
| JSON dry-run | `jkanime --json download one-piece --ep 1 --dry-run` | `episodes[0].status == "dry-run"` con `stream`, `kind`, `resolution`, `segments`, `connections: 8` y `command`. |
| Conexiones 16 | `jkanime --json download kamiina-botan-yoeru-sugata-wa-yuri-no-hana --ep 1 --connections 16 --dry-run` | `resolution: "1920x1080"`, `segments: 395`, `connections: 16`, salida `<Título> - Episodio 01.mp4` (sin sufijo) y `command` con remux local `-c copy`. |
| Velocidad (Kamiina ep. 1) | `jkanime download kamiina-botan-yoeru-sugata-wa-yuri-no-hana --ep 1 --connections 16` frente a la descarga secuencial | Secuencial: **2,1 MB en 35 s (~60 KB/s)**; 16 conexiones: **62 MB en 45 s (~1,4 MB/s)**, 105/395 segmentos. Aproximadamente **20×** más rápido. |
| Prioridad de reproductor | `jkanime download one-piece --ep 1 --dry-run --player magi,desu` | El `player` elegido respeta el orden solicitado. |
| Rango | `jkanime --json download one-piece --ep 1-3 --dry-run` | Tres entradas en `episodes`. |
| `all` | `jkanime --json download one-piece --ep all --dry-run` | `episodes` cubre el rango detectado (puede ser grande). |
| Portada (dry-run) | `jkanime --json download one-piece --ep 1 --dry-run --with-cover` | `cover` con la ruta esperada `<Título> - Portada.<ext>`. |
| Error de slug | `jkanime info slug-que-no-existe` | `error: ...` y código de salida 1. |
| Spec inválida | `jkanime download one-piece --ep 0` | `argumento inválido: el episodio 0 no existe`. |

Notas:

- `download` verifica `wget` al inicio incluso con `--dry-run`; `ffmpeg` es necesario para el remux local de HLS y los fallbacks.
- El `--dry-run` de HLS descarga la playlist y, si no hay `RESOLUTION=` en el máster, ejecuta `ffprobe` sobre la rendición única para reportar `resolution`; no descarga los segmentos. Si `ffprobe` no está disponible, `resolution` se omite.
- El `--dry-run` no lanza los hilos de descarga: solo informa `segments` (fragmentos detectados) y `connections`.
- En `--dry-run` sin `--json`, el comando planificado se imprime en **stdout** (con `-v`, en stderr junto al reproductor y la URL). Con `--json` el stdout es JSON puro y el plan solo aparece en `episodes[].command`.
- Los códigos de salida son: `0` éxito, `1` error, `2` descarga con fallos parciales.
