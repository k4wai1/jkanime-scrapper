use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "jkanime",
    version,
    about = "Scraper y descargador CLI ligero para jkanime.net",
    after_help = "Ejemplos:\n  jkanime search \"one piece\"\n  jkanime year 2026 --status emision\n  jkanime info one-piece\n  jkanime download one-piece --ep 1-12 -o ./OnePiece\n  jkanime download one-piece --ep all --dry-run"
)]
pub struct Cli {
    #[arg(
        long,
        global = true,
        help = "Salida JSON limpia en stdout (logs a stderr)"
    )]
    pub json: bool,
    #[arg(
        long,
        global = true,
        default_value_t = 800,
        value_name = "MS",
        help = "Espera entre peticiones de scraping"
    )]
    pub delay_ms: u64,
    #[arg(
        long,
        global = true,
        default_value_t = 60,
        value_name = "SECS",
        help = "Timeout por petición HTTP"
    )]
    pub timeout: u64,
    #[arg(short = 'v', long, global = true, action = clap::ArgAction::Count)]
    pub verbose: u8,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    #[command(about = "Busca animes por nombre")]
    Search {
        query: String,
        #[arg(long, default_value_t = 1)]
        page: u32,
    },
    #[command(about = "Lista el directorio filtrado por año de emisión")]
    Year {
        #[arg(help = "Año a consultar (por defecto el actual)")]
        year: Option<u32>,
        #[arg(long, value_name = "ESTADO", help = "emision | finalizado | estrenos")]
        status: Option<String>,
        #[arg(long, default_value_t = 1)]
        page: u32,
    },
    #[command(about = "Programación semanal de emisión")]
    Schedule,
    #[command(about = "Ficha completa de un anime")]
    Info { target: String },
    #[command(about = "Resuelve el stream de cada episodio y lo descarga con wget/ffmpeg")]
    Download {
        target: String,
        #[arg(long, value_name = "SPEC", help = "5 | 1-12 | 1,3,5 | all")]
        ep: String,
        #[arg(short = 'o', long, default_value = ".", value_name = "DIR")]
        out: String,
        #[arg(
            long,
            default_value = "desu,nozomi,yu,magi",
            value_name = "LISTA",
            help = "Prioridad de reproductores internos"
        )]
        player: String,
        #[arg(long, help = "Solo imprime la URL directa y el comando, sin descargar")]
        dry_run: bool,
        #[arg(long, help = "También descarga la portada del anime")]
        with_cover: bool,
        #[arg(
            long,
            value_name = "N",
            default_value_t = 8,
            value_parser = clap::value_parser!(u32).range(1..=32),
            help = "Conexiones paralelas para descargar segmentos/rangos (usa toda la red)"
        )]
        connections: u32,
    },
}
