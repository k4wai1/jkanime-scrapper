use std::fmt;

#[derive(Debug)]
pub enum Error {
    Http(String),
    Status {
        url: String,
        code: u16,
        body: String,
    },
    Parse(String),
    Json(String),
    Io(std::io::Error),
    MissingBinary(&'static str),
    NotFound(String),
    Argument(String),
    Process {
        program: String,
        code: Option<i32>,
        stderr: String,
    },
}

impl Error {
    pub fn parse(msg: impl Into<String>) -> Self {
        Error::Parse(msg.into())
    }

    pub fn argument(msg: impl Into<String>) -> Self {
        Error::Argument(msg.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http(msg) => write!(f, "error de red: {msg}"),
            Error::Status { url, code, body } => {
                if body.is_empty() {
                    write!(f, "HTTP {code} en {url}")
                } else {
                    write!(f, "HTTP {code} en {url}: {body}")
                }
            }
            Error::Parse(msg) => write!(f, "error de parsing: {msg}"),
            Error::Json(msg) => write!(f, "error de JSON: {msg}"),
            Error::Io(e) => write!(f, "error de E/S: {e}"),
            Error::MissingBinary(bin) => {
                write!(f, "binario requerido no encontrado en PATH: {bin}")
            }
            Error::NotFound(what) => write!(f, "no encontrado: {what}"),
            Error::Argument(msg) => write!(f, "argumento inválido: {msg}"),
            Error::Process {
                program,
                code,
                stderr,
            } => {
                write!(f, "{program} terminó con código {code:?}")?;
                if !stderr.is_empty() {
                    write!(f, ": {stderr}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e.to_string())
    }
}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        match e {
            ureq::Error::Status(code, resp) => Error::Status {
                url: resp.get_url().to_string(),
                code,
                body: String::new(),
            },
            ureq::Error::Transport(t) => Error::Http(t.to_string()),
        }
    }
}
