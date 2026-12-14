use crate::client::USER_AGENT;
use crate::error::Error;
use crate::util::shell_join;
use std::process::{Command, Stdio};

pub const ORIGIN: &str = "https://jkanime.net";

#[derive(Debug, Clone)]
pub struct CommandPlan {
    pub program: String,
    pub args: Vec<String>,
}

impl CommandPlan {
    pub fn shell(&self) -> String {
        shell_join(&self.program, &self.args)
    }
}

pub fn ensure_wget() -> Result<(), Error> {
    ensure_binary("wget", "--version")
}

pub fn ensure_ffmpeg() -> Result<(), Error> {
    ensure_binary("ffmpeg", "-version")
}

fn ensure_binary(bin: &'static str, flag: &str) -> Result<(), Error> {
    let result = Command::new(bin)
        .arg(flag)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match result {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Error::MissingBinary(bin)),
        Err(e) => Err(Error::Io(e)),
    }
}

pub fn wget_plan(url: &str, referer: &str, cookies: &str, output: &str) -> CommandPlan {
    let mut args = vec![
        "--continue".to_string(),
        "--tries=5".to_string(),
        "--timeout=30".to_string(),
        format!("--user-agent={USER_AGENT}"),
        format!("--header=Referer: {referer}"),
        format!("--header=Origin: {ORIGIN}"),
    ];
    if !cookies.is_empty() {
        args.push(format!("--header=Cookie: {cookies}"));
    }
    args.push(format!("--output-document={output}"));
    args.push(url.to_string());
    CommandPlan {
        program: "wget".to_string(),
        args,
    }
}

fn stream_headers(referer: &str, cookies: &str) -> String {
    let mut headers =
        format!("User-Agent: {USER_AGENT}\r\nReferer: {referer}\r\nOrigin: {ORIGIN}\r\n");
    if !cookies.is_empty() {
        headers.push_str(&format!("Cookie: {cookies}\r\n"));
    }
    headers
}

pub fn ffmpeg_plan(url: &str, referer: &str, cookies: &str, output: &str) -> CommandPlan {
    let args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "warning".to_string(),
        "-nostdin".to_string(),
        "-y".to_string(),
        "-headers".to_string(),
        stream_headers(referer, cookies),
        "-i".to_string(),
        url.to_string(),
        "-c".to_string(),
        "copy".to_string(),
        output.to_string(),
    ];
    CommandPlan {
        program: "ffmpeg".to_string(),
        args,
    }
}

pub fn remux_plan(input: &str, output: &str) -> CommandPlan {
    CommandPlan {
        program: "ffmpeg".to_string(),
        args: vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "warning".to_string(),
            "-nostdin".to_string(),
            "-y".to_string(),
            "-i".to_string(),
            input.to_string(),
            "-c".to_string(),
            "copy".to_string(),
            "-movflags".to_string(),
            "+faststart".to_string(),
            output.to_string(),
        ],
    }
}

pub fn probe_resolution(url: &str, referer: &str, cookies: &str) -> Option<String> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-headers",
            &stream_headers(referer, cookies),
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0",
            url,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut best = (0u32, 0u32);
    for line in text.lines() {
        let values: Vec<u32> = line
            .split(|c: char| !c.is_ascii_digit())
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse().ok())
            .collect();
        if values.len() >= 2 && values[0] * values[1] > best.0 * best.1 {
            best = (values[0], values[1]);
        }
    }
    (best.0 > 0 && best.1 > 0).then(|| format!("{}x{}", best.0, best.1))
}

pub fn run(plan: &CommandPlan) -> Result<(), Error> {
    let output = Command::new(&plan.program).args(&plan.args).output()?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stderr: String = stderr
        .lines()
        .filter(|line| !line.trim().is_empty())
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" | ");
    Err(Error::Process {
        program: plan.program.clone(),
        code: output.status.code(),
        stderr: stderr.chars().take(400).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wget_includes_required_flags() {
        let plan = wget_plan(
            "https://cdn/x.mp4",
            "https://jkanime.net/one-piece/1/",
            "session=abc; csrf=xyz",
            "/tmp/One Piece - Episodio 01.mp4",
        );
        assert_eq!(plan.program, "wget");
        assert!(plan.args.iter().any(|a| a == "--continue"));
        assert!(plan.args.iter().any(|a| a == "--tries=5"));
        assert!(plan
            .args
            .iter()
            .any(|a| a == "--header=Referer: https://jkanime.net/one-piece/1/"));
        assert!(plan
            .args
            .iter()
            .any(|a| a == "--header=Origin: https://jkanime.net"));
        assert!(plan
            .args
            .iter()
            .any(|a| a == "--header=Cookie: session=abc; csrf=xyz"));
        assert!(plan
            .args
            .iter()
            .any(|a| *a == format!("--user-agent={USER_AGENT}")));
        assert_eq!(plan.args.last().unwrap(), "https://cdn/x.mp4");
    }

    #[test]
    fn wget_omits_empty_cookie_header() {
        let plan = wget_plan(
            "https://cdn/x.mp4",
            "https://jkanime.net/a/1/",
            "",
            "out.mp4",
        );
        assert!(!plan.args.iter().any(|a| a.starts_with("--header=Cookie")));
    }

    #[test]
    fn ffmpeg_copies_hls_with_headers() {
        let plan = ffmpeg_plan(
            "https://cdn/x.m3u8?st=1",
            "https://jkanime.net/a/1/",
            "",
            "out.mp4",
        );
        assert_eq!(plan.program, "ffmpeg");
        let headers = plan
            .args
            .iter()
            .find(|a| a.contains("Referer: https://jkanime.net/a/1/"))
            .unwrap();
        assert!(headers.contains("Origin: https://jkanime.net"));
        assert!(headers.contains("User-Agent"));
        assert!(plan.args.iter().any(|a| a == "-c"));
        assert!(plan.args.iter().any(|a| a == "copy"));
        assert_eq!(plan.args.last().unwrap(), "out.mp4");
    }

    #[test]
    fn shell_plan_quotes_spaces() {
        let plan = wget_plan(
            "https://cdn/x.mp4",
            "https://jkanime.net/a/1/",
            "",
            "/tmp/My File.mp4",
        );
        let shell = plan.shell();
        assert!(
            shell.contains("'/tmp/My File.mp4'")
                || shell.contains("'--output-document=/tmp/My File.mp4'")
        );
    }
}
