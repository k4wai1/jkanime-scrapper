# Releases y compilaciones en la nube

Las versiones de `jkanime` se compilan en GitHub Actions y se publican como *tarballs* junto a su `SHA256`. No es necesario compilar en el VPS ni tener toolchains de otras arquitecturas: la CI lo hace por ti y solo descargas el binario ya empaquetado.

Repositorio: <https://github.com/k4wai1/jkanime-scrapper>
Releases: <https://github.com/k4wai1/jkanime-scrapper/releases>

## Qué dispara la CI

El workflow [`.github/workflows/release.yml`](../.github/workflows/release.yml) se ejecuta en dos supuestos:

- **Push de un tag `v*`** (por ejemplo `v0.4.0`): compila las 4 variantes y, si todas terminan bien, publica un **GitHub Release** con los archivos y notas generadas automáticamente.
- **`workflow_dispatch`** (ejecución manual desde la pestaña *Actions*): compila y sube los *artifacts* del run, pero **no** crea un Release; se usa un nombre `dev-<sha>` para los tarballs.

El workflow declara `permissions: contents: write` (necesario para publicar el Release) y usa `concurrency` para no solapar dos releases del mismo ref.

## Matriz de compilación

Son 4 builds **en paralelo** sobre `ubuntu-24.04`, con `fail-fast: false` (si una variante falla, las demás continúan):

| Plataforma | Target | Método |
|------------|--------|--------|
| `debian-x86_64` | `x86_64-unknown-linux-gnu` | Nativo (`cargo build`) |
| `debian-aarch64` | `aarch64-unknown-linux-gnu` | Cross (`cross build`, contenedor Docker) |
| `alpine-x86_64` | `x86_64-unknown-linux-musl` | Nativo con `musl-tools` (`cargo build`) |
| `alpine-aarch64` | `aarch64-unknown-linux-musl` | Cross (`cross build`, contenedor Docker) |

Cada job instala el target con `dtolnay/rust-toolchain@stable`, cachea con `Swatinem/rust-cache@v2` (clave por target) e instala `taiki-e/install-action@cross` cuando el build es *cross*. La compilación es `cargo build --release --locked` (o `cross build --release --locked`).

## Contenido de cada tarball

Cada archivo se llama `jkanime-<tag>-<plataforma>-<arch>.tar.gz` (por ejemplo `jkanime-v0.4.0-alpine-aarch64.tar.gz`) y contiene un directorio con:

- el binario `jkanime`;
- `LICENSE`;
- `README.md`;
- el directorio `docs/`.

Junto a cada tarball se publica `...tar.gz.sha256` para verificar la integridad.

## Descargar desde Releases

1. Abre <https://github.com/k4wai1/jkanime-scrapper/releases>.
2. Entra en la release de la versión deseada.
3. Descarga el tarball que corresponda a tu sistema y su `.sha256`:

```bash
# Debian/Ubuntu x86_64
wget https://github.com/k4wai1/jkanime-scrapper/releases/download/v0.4.0/jkanime-v0.4.0-debian-x86_64.tar.gz

# Alpine aarch64
wget https://github.com/k4wai1/jkanime-scrapper/releases/download/v0.4.0/jkanime-v0.4.0-alpine-aarch64.tar.gz
```

Extrae e instala:

```bash
tar -xzf jkanime-v0.4.0-debian-x86_64.tar.gz
install -m 755 jkanime-v0.4.0-debian-x86_64/jkanime ~/.local/bin/jkanime
```

## Verificar el SHA256

Junto al tarball se descarga su `.sha256`. Con ambos en el mismo directorio:

```bash
# Descarga también el checksum
wget https://github.com/k4wai1/jkanime-scrapper/releases/download/v0.4.0/jkanime-v0.4.0-debian-x86_64.tar.gz.sha256

# Verifica el contenido: el fichero .sha256 ya incluye el nombre del tarball
sha256sum -c jkanime-v0.4.0-debian-x86_64.tar.gz.sha256
```

Si es correcto verás `jkanime-v0.4.0-debian-x86_64.tar.gz: OK`. También puedes comparar manualmente con `sha256sum jkanime-v0.4.0-debian-x86_64.tar.gz` y contrastarlo con el valor publicado.

## Lanzar un build manual

Desde la web: pestaña **Actions** → workflow **release** → **Run workflow** (elige la rama). Los tarballs quedan como *artifacts* del run (retención de 30 días), con nombre `dev-<sha>` porque no hay tag `v*`.

Desde la CLI de GitHub (si la tienes instalada):

```bash
gh workflow run release.yml
```

> Un `workflow_dispatch` no publica Release; solo compila y adjunta artifacts. Para publicar, usa un tag `v*`.

## Etiquetar una versión

Con los cambios ya en la rama principal:

```bash
git tag v0.4.0
git push origin v0.4.0
```

El push del tag dispara la matriz y, al completarse los 4 builds, el job `release` publica el **GitHub Release** con los tarballs, los `.sha256` y notas autogeneradas (`generate_release_notes: true`). Si algún build falla, el job `release` no se ejecuta (depende de `needs: build`).

## Tiempos y caché

- `Swatinem/rust-cache@v2` cachea registro y artefactos de Cargo **por target**, así que los builds sucesivos son bastante más rápidos; el primer build de cada target paga la compilación completa.
- Los 4 targets corren en paralelo, por lo que el tiempo total lo marca el build más lento (normalmente los *cross* de `aarch64`, que levantan un contenedor Docker).
- Los artifacts de los runs manuales se conservan **30 días**; los de un Release, mientras exista la release.

## Notas

- **Alpine = musl estático**: el binario `*-musl` es estático y no depende de la glibc del sistema; ideal para Alpine y contenedores mínimos.
- **Debian = glibc**: los binarios `*-gnu` enlazan dinámicamente contra glibc; usa una distro con una glibc igual o más reciente que `ubuntu-24.04`.
- **aarch64 vía cross/Docker**: no hace falta hardware ARM; `cross` compila dentro de un contenedor con el *sysroot* adecuado.
- **Sin builds en el VPS**: no compiles las 4 variantes en tu servidor; descarga el tarball publicado o lanza un `workflow_dispatch`. Así evitas instalar toolchains cruzadas y saturar la máquina.
