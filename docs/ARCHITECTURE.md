# Arquitectura

`jkanime-scrapper` es un binario síncrono. No hay runtime asíncrono ni navegador embebido: el flujo transforma HTML/JSON en llamadas HTTP y, en la fase de descarga, usa **hilos nativos** (`std::thread::scope`) para bajar segmentos o rangos en paralelo. `ffmpeg` solo remuxea en local; `wget` queda como fallback de MP4.

## Diagrama de flujo

```
                 ┌──────────────────────────────────────────────┐
                 │                    CLI (clap)                │
                 │  global: --json --delay-ms --timeout -v       │
                 │  search | year | schedule | info | download   │
                 └───────────────────────┬──────────────────────┘
                                         │
                                         ▼
                 ┌──────────────────────────────────────────────┐
                 │              Client (ureq)                    │
                 │  jar de cookies por host · cabeceras navegador│
                 │  rate limit (--delay-ms) · reintentos/backoff │
                 └───────────────────────┬──────────────────────┘
                                         │ HTML / JSON
                                         ▼
                 ┌──────────────────────────────────────────────┐
                 │            Parser (scraper + regex)           │
                 │  búsqueda · directorio · horario · ficha      │
                 │  ajax episodios · CSRF                        │
                 └───────────────────────┬──────────────────────┘
                                         │ modelos (models.rs)
                                         ▼
                 ┌──────────────────────────────────────────────┐
                 │         Extractor (reproductores)             │
                 │  parse_players → order_players                │
                 │  iframe jkplayer → atob/loadSource/.mp4/.m3u8 │
                 └───────────────────────┬──────────────────────┘
                                         │ StreamInfo { url, kind }
                                         ▼
                 ┌──────────────────────────────────────────────┐
                 │      Parallel (std::thread::scope)            │
                 │  HLS: parse_playlist → best_variant →         │
                 │       N hilos bajan .ts → concatenar          │
                 │  MP4: HEAD → N×4 rangos Range: bytes=...      │
                 └───────────────────────┬──────────────────────┘
                                         │ archivo concatenado
                                         ▼
                 ┌──────────────────────────────────────────────┐
                 │          Downloader (procesos)                │
                 │  HLS → remux_plan: ffmpeg -c copy (LOCAL)     │
                 │  MP4 → rangos paralelos (o wget fallback)     │
                 │  fallback HLS → ffmpeg_plan sobre URL         │
                 └──────────────────────────────────────────────┘
```

`main.rs` es el orquestador: interpreta el subcomando, construye el `Client`, llama al parser/extractor, y para `download` decide entre descarga paralela (`parallel.rs`) y remux local (`downloader.rs`). Los módulos de soporte (`models`, `util`, `error`) son hojas reutilizables; `parser`/`extractor` consumen `models`/`util`, `client` consume `util`/`error`, y `parallel`/`downloader` reutilizan el `Client` y `USER_AGENT`.

## Módulos y responsabilidades

| Módulo | Responsabilidad |
|--------|-----------------|
| `src/main.rs` | Despacho de subcomandos, orquestación (`enrich_info`, `download_episode` con la resolución de stream por reproductor, `resolve_all`), formateo de texto y JSON, códigos de salida. |
| `src/cli.rs` | Definición de la CLI con `clap` derive: opciones globales y subcomandos. |
| `src/models.rs` | Structs `Serialize`/`Deserialize` de la salida y de las respuestas JSON (búsqueda, año, horario, ficha, episodios, descarga). |
| `src/client.rs` | Cliente HTTP `ureq`: agente con timeout/redirects, jar de cookies por host (`Mutex`, `Send+Sync`), cabeceras de navegador, rate limit y reintentos. Expone `download_to_file`, `head_info` (`HeadInfo { length, ranges }`) y `content_type`. |
| `src/parser.rs` | Extracción con `scraper`/`regex`: búsqueda, directorio (paginator JSON incrustado, `short_title`/`base64_id`), horario, ficha (incluye `related_titles`, `trailer`, `votes`), episodios AJAX (`image`, `timestamp`) y token CSRF. |
| `src/extractor.rs` | Parseo de `video[n]`/`#btn-show-n`, orden por prioridad, decodificación base64 (`atob`), `loadSource`, `file:`, `<source>` y URLs `.m3u8`/`.mp4`. |
| `src/parallel.rs` | `parse_playlist` (`#EXT-X-STREAM-INF`/`RESOLUTION=` y segmentos), `best_variant` (mayor resolución), `download_segments` (N hilos → concat) y `download_ranges` (`N×4` rangos `Range: bytes=...` → concat), todo con `std::thread::scope`. |
| `src/downloader.rs` | Planes `wget`/`ffmpeg`: `wget_plan`, `ffmpeg_plan` (fallback HLS con red), `remux_plan` (remux local `-c copy -movflags +faststart`) y `probe_resolution` (`ffprobe`); verificación de binarios y ejecución con captura de stderr. |
| `src/util.rs` | Constantes (`BASE`), slug/URL, codificación de segmentos, sanitización de nombres, spec de episodios, año actual, quoting de shell. |
| `src/error.rs` | Enum `Error` tipado, `Display`, conversiones desde `io`/`serde_json`/`ureq`. |

## Endpoints y selectores

| Operación | Método y URL | Extracción |
|-----------|--------------|-----------|
| Búsqueda | `GET https://jkanime.net/buscar/<query>` (opcional `?p=N`) | `div.anime__item`; enlace `a[href]`; título `h5 a`; imagen `.anime__item__pic[data-setbg]`; `li.anime` = tipo; primer `li` = estado. |
| Directorio | `GET https://jkanime.net/directorio?fecha=YYYY&p=N[&estado=emision\|finalizados\|estrenos]` | JSON tipo Laravel paginator incrustado en `<script>` con `current_page`, `last_page`, `total`, `data[]` (`title`, `short_title`, `base64_id`, `slug`, `url`, `image`, `synopsis`, `studios`, `tipo`, `estado`, `id`). |
| Horario | `GET https://jkanime.net/horario` | `div.semana` por día; `h2` = día; `div.box.img` con `title`/`href`/`img`; `span` → "Último capítulo: N"; `time` = actualización relativa. |
| Ficha | `GET https://jkanime.net/<slug>/` | `.anime_info h3` (título), `.anime_info p.scroll` (sinopsis), `.anime_pic img` (portada), `div.anime_data li` (Tipo, Generos, Studios, Temporada, Demografia, Idiomas, Episodios, Duracion, Emitido, Estado, Calidad, Puntuación), `.alternativost` (títulos alternativos), `.temporadas_tab` (títulos relacionados), `.anime_trailer iframe[src]` (tráiler de YouTube), `.votar .vot` (votos), `#uep` (último episodio), `#guardar-anime[data-anime]` (id). |
| Episodios | `POST https://jkanime.net/ajax/episodes/<anime_id>/<pagina>` | Form `_token=<csrf>`; cabecera `X-Requested-With: XMLHttpRequest`; cookie de sesión. Respuesta JSON `{current_page,last_page,total,data:[{id,number,title,image,timestamp}]}` (16 por página). |
| Episodio | `GET https://jkanime.net/<slug>/<ep>/` | Variable JS `video[n]` con iframes `https://jkanime.net/jkplayer/<player>?...` y botones `#btn-show-n` con el nombre del reproductor. |
| Reproductor | `GET <iframe jkplayer>` | URL HLS/MP4 dentro de `atob('...')`, `hls.loadSource('...')`, `file:`/`src:`/`url:`, `<source src>` o URL literal `.m3u8`/`.mp4`. |

Sin token CSRF o sin cookie de sesión, `/ajax/episodes` responde **405/419**.

## Flujo de resolución de reproductor

1. `parse_players` lee `video[N] = '<iframe ... src="...">'` y los botones `#btn-show-N` (nombre legible). Descarta iframes con marcadores `{...}` sin expandir. Deriva `path` del segmento tras `jkplayer/` (p. ej. `tengu`, `um`, `umv`).
2. `order_players` ordena según `--player` (por defecto `desu,nozomi,yu,magi`): coincidencia por nombre o `path` normalizado (sin acentos); los no listados se añaden al final.
3. Para cada reproductor en orden:
   - Si el iframe **no** contiene `/jkplayer/`, se marca como "reproductor externo no soportado" y se continúa.
   - Se hace `GET` del iframe con `Referer` del episodio.
   - `extract_stream` recopila candidatos y devuelve el primero válido. **Prioridad**: un `.mp4` se devuelve inmediatamente; un `.m3u8` se guarda como mejor candidato y solo se usa si no aparece un `.mp4`.
4. Si la extracción falla, se acumula `reproductor: motivo` y se prueba el siguiente. Si la **descarga** falla (403/404 del CDN, archivo vacío), se elimina el parcial y también se pasa al siguiente reproductor. Solo se devuelve error cuando se agotan todos.

### Cadena de prioridad de candidatos

`atob(...)` → `loadSource(...)` → `file|src|url:` → `<source src>` → URL literal `.m3u8/.mp4`, deduplicando. Cada candidato se normaliza (`\/` → `/`, `\u002F` → `/`, entidades HTML) y debe empezar por `http`.

## Cookies, CSRF, rate limit y reintentos

- **Cookies**: `CookieJar` con `Mutex<BTreeMap<host, BTreeMap<nombre, valor>>>`. El `Mutex` (antes `RefCell`) hace el `Client` `Send+Sync` para compartir el `Agent` entre los hilos de descarga. Almacena cada `Set-Cookie` (primer par, descarta atributos); elimina la cookie si `Max-Age=0` o valor vacío. `header_for(host)` aplica cookies del host exacto o de sufijos `.host` (para CDN/subdominios). El `Cookie` se adjunta automáticamente a cada petición.
- **CSRF**: `parse_csrf` extrae `content` del `<meta name="csrf-token">` de la ficha. Se envía como `_token` en el `POST` de episodios. El enriquecimiento de `info` y `download --ep all` solo consulta AJAX si existen **id y token**.
- **Cabeceras de navegador**: `User-Agent` de Chrome, `Accept`, `Accept-Language` (`es-ES`), `Upgrade-Insecure-Requests`, y `Sec-Fetch-*` distintos para GET (`document`/`navigate`) y POST (`empty`/`cors`/`same-origin`). El POST añade `X-Requested-With: XMLHttpRequest`.
- **Rate limit**: `wait_delay` duerme lo que falte hasta `--delay-ms` (800 ms por defecto) desde la última petición. `--delay-ms 0` lo desactiva.
- **Reintentos**: hasta 3 intentos por petición; en los reintentos espera `800 ms × intento`. Reintenta en `429`, `5xx` y errores de transporte; otros `4xx` fallan de inmediato. Los errores HTTP incluyen hasta 180 caracteres del cuerpo.
- **Redirects**: máximo 8. Timeout total `max(--timeout, 5 s)`, timeout de conexión 15 s.

## Descarga paralela (HLS y MP4)

La fase de descarga no usa `--delay-ms` (ese retardo es solo para *scraping*). `--connections <N>` (1..32, 8 por defecto) fija el paralelismo.

### HLS → N hilos → concatenar → remux local

1. `client.get` descarga el `.m3u8`. `parallel::parse_playlist(playlist, base_url)` extrae variantes (`#EXT-X-STREAM-INF` con `RESOLUTION=`) y segmentos (`.ts`, `.m4s`, `.seg`, `/segments/`), deduplicando y resolviendo URLs relativas/absolutas.
2. Si hay variantes, `best_variant` elige la de **mayor resolución** (ancho×alto) y se descarga su playlist para obtener los segmentos; si no hay variantes, se usa la **rendición única**.
3. `parallel::download_segments` crea un directorio temporal, reparte los segmentos con un `AtomicUsize` entre `N` hilos (`std::thread::scope`) y cada hilo llama a `client.download_to_file` (GET con `Referer`/`Origin`/`Cookie`). Los fallos se recogen como `(índice, Error)` en un `Mutex` y se pasan a `fetch_with_retries`; solo tras agotar los reintentos se aborta y se limpia el temporal.
4. `concatenate` une los `part_000000000…` **en orden** al `.ts` combinado.
5. `downloader::remux_plan(input_ts, output_mp4)` ejecuta un `ffmpeg -i <ts> -c copy -movflags +faststart <mp4>` **local**, sin red. `ffmpeg` nunca reencodifica.
6. Si la descarga paralela falla, se cae a `downloader::ffmpeg_plan` sobre la URL original (fallback con red).

### MP4 → rangos HTTP → concatenar (o wget)

1. `client.head_info(url, referer)` hace `HEAD` y devuelve `HeadInfo { length, ranges }` a partir de `Content-Length` y `Accept-Ranges: bytes`.
2. Si `ranges && length > 0`, `parallel::download_ranges` divide el archivo en `N×4` rangos, los baja en paralelo con `Range: bytes=inicio-fin` y los concatena **directamente** al `.mp4` (sin remux).
3. Si no hay rangos (o falla la descarga por rangos), se usa `wget --continue --tries=5` con las cabeceras habituales.

### Reintentos parciales y timeout

`fetch_parts` devuelve los `(índice, Error)` de los fragmentos o rangos que fallaron. `fetch_with_retries` reintenta **solo esos**, no todo el episodio:

- Hasta 3 rondas de reintento sobre el conjunto pendiente.
- El paralelismo baja en cada ronda: `N → 4 → 1` conexiones (`retry_connections = 4` en la primera ronda, `1` después).
- Pausa de `1500 ms × ronda` entre rondas.
- Aviso en stderr: `N fragmentos fallidos (...); reintentando con X conexiones`.
- Si tras las rondas siguen fallando, se devuelve el error y el llamador cae al fallback (`ffmpeg` sobre la URL original en HLS, `wget` en MP4).

Además, `client.download_to_file` fija un **timeout de 180 s por petición** (antes heredaba los 60 s globales): con muchas conexiones concurrentes un segmento podía agotar el timeout.

Motivo real: en la primera prueba con `--connections 16`, 105/395 segmentos bajaron a 62 MB/45 s, pero un segmento dio `timed out reading response` y el episodio entero cayó al fallback secuencial de `ffmpeg` (~60 KB/s). Con reintentos parciales solo se repite el fragmento afectado.

### Cliente compartido entre hilos

`Client` expone `download_to_file(url, referer, range, path)` y `head_info`. Para poder compartirlo entre hilos, el jar de cookies y el registro de la última petición usan `Mutex` en vez de `RefCell`, de modo que `Client` es `Send+Sync` y el `ureq::Agent` subyacente se reutiliza en todas las conexiones.

### Cifras medidas

En `Kamiina Botan` ep. 1: secuencial con `wget`/`ffmpeg` **2,1 MB en 35 s (~60 KB/s)**; con **16 conexiones** `62 MB en 45 s (~1,4 MB/s)` y 105/395 segmentos, unas **20×** más rápido.

## Resolución real y decisión de no reencodificar

La versión 0.4.0 **elimina** `--quality` y toda reencodificación. El objetivo es mostrar solo lo que existe:

- `resolution` se toma de `RESOLUTION=` de la variante elegida del máster HLS; si la playlist no declara variantes, `downloader::probe_resolution` ejecuta `ffprobe -show_entries stream=width,height` sobre la rendición única y devuelve `ancho x alto` (máximo si hay varias).
- Si `ffprobe` no está o falla, `resolution` se omite: no se fabrica un valor.
- Si el sitio solo ofrece 1080p, se descarga 1080p y se reporta `1920x1080`. No se convierte a 720p ni se inventa una variante inexistente.
- El JSON de descarga usa `resolution: Option<String>`, `segments: Option<usize>` (fragmentos HLS o rangos MP4) y `connections: Option<usize>`; ya no existen `quality`, `source_height` ni `transcoded`.

> Caso verificado: `Kamiina Botan, Yoeru Sugata wa Yuri no Hana` (slug `kamiina-botan-yoeru-sugata-wa-yuri-no-hana`, id 4672) sirve un HLS de **una sola rendición 1920×1080**, sin `#EXT-X-STREAM-INF` ni `RESOLUTION=`; su playlist de Desu tiene **395 segmentos** y no hay variante 720p.

## Modelo de errores

`Error` (en `src/error.rs`) es un enum tipado:

| Variante | Uso |
|----------|-----|
| `Http(String)` | Errores de red/transporte. |
| `Status { url, code, body }` | Respuesta HTTP no exitosa (cuerpo recortado). |
| `Parse(String)` | HTML/selector/regex inesperado. |
| `Json(String)` | Respuesta JSON inválida. |
| `Io(std::io::Error)` | E/S local (crear dirs, leer archivos). |
| `MissingBinary(&'static str)` | `wget`/`ffmpeg` ausente en `PATH`. |
| `NotFound(String)` | Ficha/episodio no encontrado. |
| `Argument(String)` | Argumento inválido (spec de episodios, slug). |
| `Process { program, code, stderr }` | Proceso externo con código de salida no cero (últimas 4 líneas de stderr, máx. 400 caracteres). |

`main` imprime `error: <mensaje>` a stderr y sale con código **1**. Una descarga con fallos parciales sale con **2**; éxito con **0**. Los errores por episodio se registran en `EpisodeDownload.error` y no abortan el lote.

## Presupuesto de memoria

- Sin Chromium/Playwright/Fantoccini ni `tokio`: sin heap de motor JS ni pool de hilos async.
- `std::thread::scope` crea como máximo `--connections` hilos (1..32); un `ureq::Agent` reutilizado y un jar de cookies pequeño en memoria.
- Las respuestas HTML se mantienen como `String` solo durante el parseo; los hilos escriben cada segmento/rango a archivos temporales, no a memoria. El video no se acumula en el heap del binario.
- Los procesos `ffmpeg`/`wget` son externos. `base64` decodifica solo el payload del iframe (pequeño).
- Objetivo de diseño: **< 15 MB RSS**. Medición release 2026-12-13 para los comandos de scraping: **9.6 MB** de pico (`info`), **6.5 MB** (`search`) y **6.6 MB** (`schedule`). El perfil `release` prioriza tamaño (`opt-level = "z"`, LTO, `strip`, `panic = "abort"`).
