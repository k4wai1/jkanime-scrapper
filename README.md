# jkanime

CLI ligero en Rust para consultar el catálogo de [jkanime.net](https://jkanime.net) y descargar episodios sin navegador headless. El binario se llama `jkanime` (crate `jkanime-scrapper` v0.4.0).

El programa hace scraping con `ureq` + `scraper`/`regex`, resuelve los reproductores internos `jkplayer` decodificando el `atob(...)`/`loadSource(...)` del iframe y descarga en **paralelo** con hilos nativos: los segmentos HLS o los rangos HTTP de un MP4 se bajan con N conexiones simultáneas y luego `ffmpeg` solo **remuxea localmente** (nunca reencodifica). No usa Chromium, Playwright, Fantoccini ni `tokio`; el consumo de memoria se mantiene por debajo de ~15 MB RSS.

## Características

- **Búsqueda** de animes por nombre (el sitio devuelve todos los resultados en una sola página; `--page` se envía pero actualmente no cambia la lista).
- **Directorio** filtrado por año y estado (`emision`, `finalizados`, `estrenos`).
- **Horario** semanal de emisión (el sitio no publica la hora exacta).
- **Ficha** completa: sinopsis, géneros, estudios, temporada, demografía, idiomas, duración, emisión, estado, calidad declarada, puntuación, títulos alternativos, títulos relacionados, tráiler, votos y rango de episodios.
- **Descarga** de uno, varios, un rango o todos los episodios (`5`, `1-12`, `1,3,5`, `all`), eligiendo el reproductor por prioridad.
- **Descarga paralela** con `--connections <N>` (1..32, 8 por defecto): segmentos HLS y rangos HTTP de MP4 en N hilos nativos.
- **Resolución real** expuesta en el JSON (`resolution`, p. ej. `1920x1080`): se toma de `RESOLUTION=` del máster HLS o de `ffprobe` sobre la rendición única. No se inventa ni se reconvierte nada.
- **Portada** opcional junto a los episodios (`--with-cover`).
- **Salida JSON limpia** en stdout con `--json` (logs a stderr), apta para pipes.
- **Control de cortesía**: espera configurable entre peticiones de scraping (`--delay-ms`) y reintentos con backoff.
- **Modo `--dry-run`**: muestra la resolución real, el número de conexiones y fragmentos, y el comando, sin descargar.

## Requisitos

| Requisito | Detalle |
|-----------|---------|
| Rust | 1.80 o superior (`rust-version = "1.80"`, edición 2021) |
| `wget` | Fallback de descarga MP4 cuando el servidor no admite rangos |
| `ffmpeg` / `ffprobe` | `ffmpeg` remuxea localmente HLS a MP4 (o sirve de fallback); `ffprobe` detecta la resolución real cuando la playlist no la declara |
| Red | Acceso HTTPS a `jkanime.net` y a los CDN de video |

`wget` se verifica al inicio de `download` (se usa como fallback de MP4). `ffmpeg` es necesario para el remux local de HLS y para los fallbacks. `ffprobe` se usa para reportar la resolución real; si no está disponible, `resolution` se omite y no se inventa ningún valor.

## Compilación e instalación

```bash
cargo build --release
```

El binario queda en `target/release/jkanime`. Para instalarlo en el `PATH`:

```bash
cargo install --path .
# o
install -m 755 target/release/jkanime ~/.local/bin/jkanime
```

El perfil `release` usa `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = true` y `panic = "abort"` para reducir tamaño y consumo.

## Releases y compilaciones en la nube

El proyecto también se compila en GitHub Actions y se publica en [Releases](https://github.com/k4wai1/jkanime-scrapper/releases) como tarballs con su `SHA256`. Repositorio: <https://github.com/k4wai1/jkanime-scrapper>.

| Plataforma | Target | Método |
|------------|--------|--------|
| `debian-x86_64` | `x86_64-unknown-linux-gnu` | Nativo (glibc) |
| `debian-aarch64` | `aarch64-unknown-linux-gnu` | Cross (glibc) |
| `alpine-x86_64` | `x86_64-unknown-linux-musl` | Nativo (musl estático) |
| `alpine-aarch64` | `aarch64-unknown-linux-musl` | Cross (musl estático) |

Verifica la descarga con `sha256sum -c jkanime-<tag>-<plataforma>-<arch>.tar.gz.sha256`. Detalle de disparadores, contenidos, `workflow_dispatch` y etiquetado en [`docs/RELEASES.md`](docs/RELEASES.md).

## Subcomandos

| Subcomando | Descripción | Opciones |
|------------|-------------|----------|
| `search <QUERY>` | Busca animes por nombre | `--page N` (1 por defecto) |
| `year [YEAR]` | Lista el directorio por año (año actual por defecto) | `--status emision\|finalizado\|estrenos`, `--page N` |
| `schedule` | Programación semanal de emisión | — |
| `info <TARGET>` | Ficha completa de un anime (slug o URL) | — |
| `download <TARGET>` | Resuelve y descarga episodios | `--ep SPEC`, `-o DIR`, `--player LISTA`, `--connections N`, `--dry-run`, `--with-cover` |

Opciones globales:

| Opción | Valor por defecto | Descripción |
|--------|-------------------|-------------|
| `--json` | desactivado | JSON en stdout; logs a stderr |
| `--delay-ms <MS>` | `800` | Espera entre peticiones de scraping |
| `--timeout <SECS>` | `60` | Timeout por petición HTTP (mínimo 5 s) |
| `-v`, `-vv` | desactivado | Log de diagnóstico en stderr (repetible) |

`TARGET` acepta un slug (`one-piece`) o una URL (`https://jkanime.net/one-piece/`).

La especificación de episodios (`--ep`) acepta:

- un número: `5`
- un rango: `1-12`
- una lista combinable: `1,3,5`
- `all` (o `todos`, `*`)

> Nota: `--player` es la **prioridad** de reproductores, no una lista cerrada. Por defecto `desu,nozomi,yu,magi`; los reproductores no listados se prueban igualmente al final. Si un reproductor no expone stream o la descarga falla, se borra el parcial y se prueba el siguiente automáticamente.

`--connections <N>` acepta un entero entre **1 y 32** (8 por defecto) y controla el paralelismo de la fase de descarga:

- **HLS**: elige la variante de mayor resolución del máster (`best_variant`) o usa la rendición única, y baja todos los segmentos en N hilos; luego los concatena en orden y `ffmpeg -c copy -movflags +faststart` remuxea el `.ts` temporal a MP4 **en local**.
- **MP4 directo**: consulta `Content-Length`/`Accept-Ranges` con `HEAD`. Si el servidor admite rangos, divide el archivo en `N×4` rangos y los baja en paralelo con `Range: bytes=...`, concatenándolos al `.mp4`; si no, usa `wget --continue --tries=5`.
- Los segmentos y rangos **no** aplican `--delay-ms`: es fase de descarga, no de scraping.

La resolución que se reporta es la **real**: se lee `RESOLUTION=` del máster HLS si existe o se sondea la rendición única con `ffprobe`. **No hay reencodificación**: si el sitio solo tiene 1080p y pides 720p, se descarga 1080p y se reporta `1920x1080`; no se fabrica ni se reconvierte ninguna resolución.

> **Limitación del sitio** (caso real): `Kamiina Botan, Yoeru Sugata wa Yuri no Hana` (`kamiina-botan-yoeru-sugata-wa-yuri-no-hana`, id 4672) sirve un HLS de **una sola rendición 1920×1080**, sin `#EXT-X-STREAM-INF` ni `RESOLUTION=`, y su playlist de Desu tiene **395 segmentos**. No existe variante 720p. Con `--connections 16` se midieron **62 MB en 45 s (~1,4 MB/s)** frente a **2,1 MB en 35 s (~60 KB/s)** con descarga secuencial (unas 20× más rápido).

## Ejemplos de uso

```bash
# Buscar
jkanime search "one piece"
jkanime search "frieren" --page 2

# Directorio por año y estado
jkanime year
jkanime year 2026 --status emision
jkanime year 2025 --status finalizados --page 2

# Horario semanal
jkanime schedule

# Ficha (slug o URL)
jkanime info one-piece
jkanime info https://jkanime.net/one-piece/

# Descargar un episodio
jkanime download one-piece --ep 5 -o ./OnePiece

# Descargar un rango y la portada
jkanime download one-piece --ep 1-12 -o ./OnePiece --with-cover

# Descargar con 16 conexiones paralelas
jkanime download one-piece --ep 1 --connections 16 -o ./OnePiece

# Ver resolucion real, conexiones, fragmentos y comando sin descargar
jkanime download one-piece --ep all --dry-run

# Forzar prioridad de reproductor y salida JSON
jkanime --json download one-piece --ep 1 --player magi,desu
```

## Ejemplos de salida JSON (recortados)

Búsqueda (`jkanime --json search "one piece"`):

```json
{
  "query": "one piece",
  "page": 1,
  "count": 2,
  "items": [
    {
      "title": "One Piece",
      "slug": "one-piece",
      "url": "https://jkanime.net/one-piece/",
      "type": "Serie",
      "status": "En emision",
      "image": "https://cdn.jkdesa.com/assets/images/animes/image/one-piece.jpg"
    }
  ]
}
```

Directorio (`jkanime --json year 2026`) añade los campos del JSON incrustado, entre ellos `short_title` y `base64_id`:

```json
{
  "year": 2026,
  "page": 1,
  "last_page": 11,
  "total": 323,
  "items": [
    {
      "title": "Fool Night",
      "short_title": "Fool Night",
      "base64_id": "NTE1Ng==",
      "slug": "fool-night",
      "url": "https://jkanime.net/fool-night/",
      "type": "ONA",
      "status": "Concluido",
      "image": "https://cdn/x.jpg"
    }
  ]
}
```

Ficha (`jkanime --json info one-piece`):

```json
{
  "id": 201,
  "title": "One Piece",
  "slug": "one-piece",
  "url": "https://jkanime.net/one-piece/",
  "type": "Serie",
  "status": "En emision",
  "genres": ["Accion", "Aventura"],
  "studios": ["Toei Animation"],
  "related_titles": [
    { "title": "One Piece Film: Red", "url": "https://jkanime.net/one-piece-film-red/", "kind": "Película" }
  ],
  "trailer": "https://www.youtube.com/embed/XXXX",
  "votes": "1234",
  "episodes_total": 1180,
  "episode_pages": 74,
  "first_episode": { "number": 1, "id": 4989, "title": "One Piece 1", "url": "https://jkanime.net/one-piece/1", "image_file": "1.jpg" },
  "last_episode": { "number": 1180, "url": "https://jkanime.net/one-piece/1180" }
}
```

`related_titles` sale de `.temporadas_tab`, `trailer` del iframe de YouTube (si existe) y `votes` del recuento en `.votar .vot`. En `first_episode`/`last_episode`, `image_file` y `timestamp` provienen del AJAX de episodios cuando están disponibles; la URL completa de la miniatura no se fabrica.

Descarga con conexiones (`jkanime --json download kamiina-botan-yoeru-sugata-wa-yuri-no-hana --ep 1 --connections 16 --dry-run`):

```json
{
  "title": "Kamiina Botan, Yoeru Sugata wa Yuri no Hana",
  "slug": "kamiina-botan-yoeru-sugata-wa-yuri-no-hana",
  "directory": ".",
  "dry_run": true,
  "downloaded": 1,
  "failed": 0,
  "episodes": [
    {
      "number": 1,
      "player": "Desu",
      "stream": "https://.../....m3u8",
      "kind": "hls",
      "resolution": "1920x1080",
      "segments": 395,
      "connections": 16,
      "output": "Kamiina Botan, Yoeru Sugata wa Yuri no Hana - Episodio 01.mp4",
      "status": "dry-run",
      "command": "ffmpeg -hide_banner -loglevel warning -nostdin -y -i '/tmp/.jkanime-<pid>-1.ts' -c copy -movflags +faststart '... - Episodio 01.mp4'"
    }
  ]
}
```

`resolution` es la resolución real detectada, `segments` el número de fragmentos HLS (o de rangos en MP4) y `connections` el paralelismo solicitado. En HLS, `command` es solo el **remux local** del `.ts` temporal; no hay reencodificación ni sufijo de calidad en el nombre.

Los campos `Option` vacíos se omiten del JSON (`skip_serializing_if`). La salida JSON completa se emite con `serde_json::to_string_pretty`.

> Matiz de `--dry-run`: sin `--json` el comando planificado se imprime en stdout (o en stderr con `-v`, junto al reproductor y la URL del stream). Con `--json` nunca se mezcla texto: el plan queda solo en el campo `command`.

## Arquitectura (resumen)

```
CLI (clap) → Client (HTTP + cookies + rate limit) → Parser (HTML/JSON) → Extractor (reproductores → stream)
          → Parallel (segmentos/rangos en N hilos → concat) → Downloader (remux local / wget)
```

- `main.rs` orquesta el flujo y formatea la salida.
- `client.rs` centraliza HTTP, jar de cookies por host, cabeceras de navegador, reintentos y espera; expone `download_to_file` y `head_info`.
- `parser.rs` extrae búsqueda, directorio, horario, ficha, episodios, CSRF y metadatos adicionales.
- `extractor.rs` resuelve los reproductores `jkplayer` y prioriza `.mp4` sobre `.m3u8`.
- `parallel.rs` parsea playlists HLS, elige la mejor variante y descarga segmentos/rangos con `std::thread::scope`.
- `downloader.rs` construye y ejecuta los planes de `wget`/`ffmpeg` (remux local con `-c copy`).

Detalle completo en [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## Rendimiento y memoria

- Sin navegador headless ni runtime asíncrono: no hay Chromium/Playwright/Fantoccini ni `tokio`.
- Dependencias mínimas: `clap`, `serde`/`serde_json`, `regex`, `scraper`, `ureq` (rustls + gzip), `base64`.
- Objetivo: **< 15 MB RSS** durante la ejecución. Medido en release sobre Linux x86_64 (2026-12-13, binario final): **9.6 MB** de pico en `info`, **6.5 MB** en `search` y **6.6 MB** en `schedule`; binario `strip` de ~4 MB. La descarga la hacen procesos externos (`wget`/`ffmpeg`) y los hilos escriben a archivos temporales, por lo que el binario no acumula el video en memoria.
- **Descarga paralela**: en `Kamiina Botan` ep. 1 se pasó de **2,1 MB en 35 s (~60 KB/s)** con `wget`/`ffmpeg` secuencial a **62 MB en 45 s (~1,4 MB/s)** con 16 conexiones (105/395 segmentos), unas **20× más rápido**.
- `release` optimizado por tamaño (`opt-level = "z"`, LTO, `strip`, `panic = "abort"`).
- El ritmo de *scraping* se controla con `--delay-ms` (800 ms por defecto); los segmentos de descarga no aplican ese retardo.

## Solución de problemas

| Síntoma | Causa probable | Solución |
|---------|----------------|----------|
| `HTTP 405`/`HTTP 419` en `/ajax/episodes` | Falta el token CSRF, la cookie de sesión o la cabecera `X-Requested-With` | Repite el comando; el cliente guarda cookies y envía el token del `<meta name="csrf-token">`. Si persiste, espera unos minutos y reintenta con un `--delay-ms` mayor. |
| `HTTP 429` o `HTTP 5xx` | Rate limit o WAF del sitio | Aumenta `--delay-ms` (p. ej. `--delay-ms 2000`), reduce el lote de episodios y evita ráfagas. |
| `binario requerido no encontrado en PATH: ffmpeg` | HLS o fallback sin `ffmpeg` | Instala `ffmpeg`. El remux local de HLS y el fallback lo necesitan. |
| `binario requerido no encontrado en PATH: wget` | Fallback MP4 sin `wget` | Instala `wget`; `download` lo exige al iniciar. |
| `resolution` ausente o `desconocida` | La playlist no declara `RESOLUTION=` y `ffprobe` no pudo leerla | Instala `ffprobe`; el programa no inventa resoluciones. |
| `descarga paralela falló (...) ; usando ffmpeg...` | Un segmento HLS falló o el CDN rechazó una petición | Es un aviso: se reintenta con `ffmpeg` sobre la URL original. Reduce `--connections` si el CDN limita la concurrencia. |
| `descarga por rangos falló (...) ; usando wget` | El `HEAD` indicó rangos pero algún rango falló | Es un aviso: se reintenta con `wget`. Verifica que el CDN siga soportando `Accept-Ranges`. |
| Descarga vacía o corrupta | El CDN cambió a otro formato/URL | Usa `--dry-run` para ver la resolución, los fragmentos y el comando, y prueba otro reproductor con `--player`. |
| `todos los reproductores fallaron` (campo `error` con `reproductor: motivo`) | Ningún reproductor dio stream o el CDN rechazó la descarga | Cambia la prioridad con `--player`; revisa con `-v`. |
| `el directorio no contiene el bloque JSON de resultados` | Cambió el HTML o el filtro no tiene resultados | Verifica `--status`/año; el parser espera el paginator Laravel incrustado. |
| `error de parsing ... ¿slug incorrecto?` | Slug/URL inválidos | Usa el slug exacto que devuelve `search`. |

### Descarga paralela (HLS y MP4)

Los CDN actuales (`tengu.playmudos.com`, `nika.playmudos.com`) entregan **HLS** (`.m3u8`), no MP4 progresivo:

- **HLS**: se lee el máster, se elige la variante de mayor resolución (`best_variant`) o la rendición única, y se bajan los `.ts` con `--connections` hilos a archivos temporales. Después se concatenan en orden y se remuxean a MP4 con un `ffmpeg -c copy -movflags +faststart` **local**. `ffmpeg` nunca reencodifica; si la descarga paralela falla, se cae a `ffmpeg` sobre la URL original.
- **MP4 directo**: un `HEAD` decide. Si hay `Content-Length` y `Accept-Ranges: bytes`, se divide en `connections×4` rangos y se bajan en paralelo con `Range: bytes=...`, concatenándolos al `.mp4`. Si no, se usa `wget --continue --tries=5`.

**Reintentos parciales**: si algún fragmento o rango falla, no se repite todo el episodio. `fetch_parts` devuelve los índices fallidos y `fetch_with_retries` reintenta **solo esos**, en hasta 3 rondas, reduciendo el paralelismo (16→4→1 conexiones) y con pausas de 1,5 s × ronda. Se muestra en stderr `N fragmentos fallidos (...); reintentando con X conexiones`. Cada petición de descarga usa un timeout de **180 s** (antes heredaba 60 s y una lectura lenta podía agotarlo con muchas conexiones).

### Resolución real (sin reencodificar)

El campo `resolution` del JSON refleja la resolución **real** del stream: `RESOLUTION=` del máster HLS si existe, o lo que devuelva `ffprobe` sobre la rendición única. No se fabrican resoluciones ni se reencodifica. Si el sitio solo tiene 1080p, se descarga 1080p y se reporta `1920x1080`.

Caso verificado: `Kamiina Botan, Yoeru Sugata wa Yuri no Hana` sirve un HLS de **una sola rendición 1920×1080**, sin variantes 720p; su playlist de Desu tiene **395 segmentos**. Con 16 conexiones se obtuvieron **62 MB en 45 s** (105/395 segmentos) frente a **2,1 MB en 35 s** en secuencial. Usa `--dry-run` para ver la resolución y el número de fragmentos antes de descargar.

### Cookies y sesión

El cliente mantiene un jar por host e imita cabeceras de navegador (User-Agent, `Accept-Language`, `Sec-Fetch-*`). Para la lista de episodios es necesario el par cookie de sesión + token CSRF obtenido de la ficha; sin ambos, el sitio responde 405/419.

## Aviso legal y ético

Esta herramienta es solo para **uso personal y educativo**. Respeta los Términos de Servicio de jkanime.net y los derechos de autor de las obras: no redistribuyas el contenido descargado, no lo uses comercialmente y no sobrecargues el sitio. Ajusta `--delay-ms` para un uso cortés y consulta la legalidad de descargar contenido en tu jurisdicción. El autor no se responsabiliza del mal uso.

## Licencia

GPL-3.0-or-later (GNU General Public License v3.0 o, a tu elección, cualquier versión posterior). El texto completo está en `LICENSE` y también se declara en `Cargo.toml`.
