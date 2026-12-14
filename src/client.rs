use crate::error::Error;
use crate::util::{absolute, host_of, BASE};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const ACCEPT: &str =
    "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8";
const ACCEPT_LANGUAGE: &str = "es-ES,es;q=0.9,en;q=0.8";

#[derive(Default)]
struct CookieJar {
    by_host: Mutex<BTreeMap<String, BTreeMap<String, String>>>,
}

impl CookieJar {
    fn store(&self, url: &str, response: &ureq::Response) {
        let host = host_of(url);
        if host.is_empty() {
            return;
        }
        let mut jar = self.by_host.lock().unwrap_or_else(|e| e.into_inner());
        let entry = jar.entry(host).or_default();
        for raw in response.all("set-cookie") {
            let first = raw.split(';').next().unwrap_or("").trim();
            let Some((name, value)) = first.split_once('=') else {
                continue;
            };
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            let expired = raw.to_ascii_lowercase().contains("max-age=0");
            if expired || value.trim().is_empty() {
                entry.remove(name);
            } else {
                entry.insert(name.to_string(), value.trim().to_string());
            }
        }
    }

    fn header_for(&self, host: &str) -> String {
        let jar = self.by_host.lock().unwrap_or_else(|e| e.into_inner());
        let mut pairs: Vec<String> = Vec::new();
        for (cookie_host, cookies) in jar.iter() {
            let applies = host == cookie_host || host.ends_with(&format!(".{cookie_host}"));
            if !applies {
                continue;
            }
            for (name, value) in cookies {
                pairs.push(format!("{name}={value}"));
            }
        }
        pairs.join("; ")
    }

    fn for_host(&self, host: &str) -> String {
        self.header_for(host)
    }
}

#[derive(Debug)]
pub struct HeadInfo {
    pub length: u64,
    pub ranges: bool,
}

pub struct Client {
    agent: ureq::Agent,
    jar: CookieJar,
    delay: Duration,
    last_request: Mutex<Option<Instant>>,
}

impl Client {
    pub fn new(delay_ms: u64, timeout_secs: u64) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(timeout_secs.max(5)))
            .timeout_connect(Duration::from_secs(15))
            .redirects(8)
            .build();
        Client {
            agent,
            jar: CookieJar::default(),
            delay: Duration::from_millis(delay_ms),
            last_request: Mutex::new(None),
        }
    }

    pub fn get(&self, url: &str, referer: Option<&str>) -> Result<String, Error> {
        let (body, _) = self.fetch("GET", url, referer, None)?;
        Ok(body)
    }

    pub fn post_form(
        &self,
        url: &str,
        referer: Option<&str>,
        form: &[(&str, &str)],
    ) -> Result<String, Error> {
        let (body, _) = self.fetch("POST", url, referer, Some(form))?;
        Ok(body)
    }

    pub fn content_type(&self, url: &str, referer: Option<&str>) -> Option<String> {
        let url = absolute(url);
        self.wait_delay();
        let mut request = self
            .agent
            .request("HEAD", &url)
            .set("User-Agent", USER_AGENT)
            .set("Accept", "*/*")
            .set("Accept-Language", ACCEPT_LANGUAGE);
        if let Some(referer) = referer {
            request = request.set("Referer", &absolute(referer));
        }
        if let Ok(response) = request.call() {
            if let Some(value) = response.header("content-type") {
                return Some(value.to_string());
            }
        }
        None
    }

    pub fn head_info(&self, url: &str, referer: Option<&str>) -> Option<HeadInfo> {
        let url = absolute(url);
        let mut request = self
            .agent
            .request("HEAD", &url)
            .set("User-Agent", USER_AGENT)
            .set("Accept", "*/*")
            .set("Accept-Language", ACCEPT_LANGUAGE)
            .set("Origin", BASE);
        if let Some(referer) = referer {
            request = request.set("Referer", &absolute(referer));
        }
        let response = request.call().ok()?;
        let length = response
            .header("content-length")
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(0);
        let ranges = response
            .header("accept-ranges")
            .map(|value| value.to_ascii_lowercase().contains("bytes"))
            .unwrap_or(false);
        Some(HeadInfo { length, ranges })
    }

    pub fn download_to_file(
        &self,
        url: &str,
        referer: Option<&str>,
        range: Option<(u64, u64)>,
        path: &Path,
    ) -> Result<(), Error> {
        let url = absolute(url);
        let mut last_error: Option<Error> = None;
        for attempt in 0..3u32 {
            if attempt > 0 {
                sleep(Duration::from_millis(600 * u64::from(attempt)));
            }
            let mut request = self
                .agent
                .request("GET", &url)
                .set("User-Agent", USER_AGENT)
                .set("Accept", "*/*")
                .set("Accept-Language", ACCEPT_LANGUAGE)
                .set("Origin", BASE)
                .set("Sec-Fetch-Dest", "empty")
                .set("Sec-Fetch-Mode", "no-cors")
                .set("Sec-Fetch-Site", "cross-site")
                .timeout(Duration::from_secs(180));
            if let Some(referer) = referer {
                request = request.set("Referer", &absolute(referer));
            }
            let host = host_of(&url);
            let cookies = self.jar.header_for(&host);
            if !cookies.is_empty() {
                request = request.set("Cookie", &cookies);
            }
            if let Some((start, end)) = range {
                request = request.set("Range", &format!("bytes={start}-{end}"));
            }
            match request.call() {
                Ok(response) => {
                    let mut reader = response.into_reader();
                    let mut file = std::fs::File::create(path)?;
                    let bytes = std::io::copy(&mut reader, &mut file)?;
                    if bytes == 0 {
                        return Err(Error::Http(format!("respuesta vacía en {url}")));
                    }
                    return Ok(());
                }
                Err(ureq::Error::Status(code, response)) => {
                    let status = Error::Status {
                        url: url.clone(),
                        code,
                        body: response
                            .into_string()
                            .unwrap_or_default()
                            .chars()
                            .take(120)
                            .collect(),
                    };
                    if (code == 429 || code >= 500) && attempt < 2 {
                        last_error = Some(status);
                        continue;
                    }
                    return Err(status);
                }
                Err(ureq::Error::Transport(transport)) => {
                    if attempt < 2 {
                        last_error = Some(Error::Http(transport.to_string()));
                        continue;
                    }
                    return Err(Error::Http(transport.to_string()));
                }
            }
        }
        Err(last_error.unwrap_or_else(|| Error::Http(format!("fallo de red en {url}"))))
    }

    pub fn cookie_header(&self, host: &str) -> String {
        self.jar.for_host(host)
    }

    fn fetch(
        &self,
        method: &str,
        url: &str,
        referer: Option<&str>,
        form: Option<&[(&str, &str)]>,
    ) -> Result<(String, Option<String>), Error> {
        let url = absolute(url);
        let mut last_error: Option<Error> = None;
        for attempt in 0..3u32 {
            if attempt > 0 {
                sleep(Duration::from_millis(800 * u64::from(attempt)));
            }
            self.wait_delay();
            let mut request = self
                .agent
                .request(method, &url)
                .set("User-Agent", USER_AGENT)
                .set("Accept", ACCEPT)
                .set("Accept-Language", ACCEPT_LANGUAGE)
                .set("Upgrade-Insecure-Requests", "1");

            request = if method == "POST" {
                request
                    .set("X-Requested-With", "XMLHttpRequest")
                    .set("Sec-Fetch-Dest", "empty")
                    .set("Sec-Fetch-Mode", "cors")
                    .set("Sec-Fetch-Site", "same-origin")
            } else {
                request
                    .set("Sec-Fetch-Dest", "document")
                    .set("Sec-Fetch-Mode", "navigate")
                    .set("Sec-Fetch-Site", "same-origin")
                    .set("Sec-Fetch-User", "?1")
            };

            if let Some(referer) = referer {
                request = request.set("Referer", &absolute(referer));
            }
            let host = host_of(&url);
            let cookies = self.jar.header_for(&host);
            if !cookies.is_empty() {
                request = request.set("Cookie", &cookies);
            }

            let result = match form {
                Some(form) => request.send_form(form),
                None => request.call(),
            };

            match result {
                Ok(response) => {
                    self.jar.store(&url, &response);
                    *self.last_request.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(Instant::now());
                    let content_type = response.header("content-type").map(str::to_string);
                    let body = response
                        .into_string()
                        .map_err(|e| Error::Http(format!("leyendo respuesta de {url}: {e}")))?;
                    return Ok((body, content_type));
                }
                Err(ureq::Error::Status(code, response)) => {
                    *self.last_request.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(Instant::now());
                    if (code == 429 || code >= 500) && attempt < 2 {
                        last_error = Some(Error::Status {
                            url: url.clone(),
                            code,
                            body: String::new(),
                        });
                        continue;
                    }
                    let body = response
                        .into_string()
                        .unwrap_or_default()
                        .replace(['\n', '\r'], " ");
                    let body: String = if body.trim_start().starts_with('<') {
                        String::new()
                    } else {
                        body.chars().take(180).collect()
                    };
                    return Err(Error::Status {
                        url: url.clone(),
                        code,
                        body: body.trim().to_string(),
                    });
                }
                Err(ureq::Error::Transport(transport)) => {
                    *self.last_request.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(Instant::now());
                    if attempt < 2 {
                        last_error = Some(Error::Http(format!("{url}: {}", transport)));
                        continue;
                    }
                    return Err(Error::Http(format!("{url}: {}", transport)));
                }
            }
        }
        Err(last_error.unwrap_or_else(|| Error::Http(format!("fallo de red en {url}"))))
    }

    fn wait_delay(&self) {
        if self.delay.is_zero() {
            return;
        }
        let last = *self.last_request.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(last) = last {
            let elapsed = last.elapsed();
            if elapsed < self.delay {
                sleep(self.delay - elapsed);
            }
        }
    }
}
