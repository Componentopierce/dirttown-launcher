//! Bugs and wishes (1.5.21): a player writes a bug report or a wish, and the launcher sends it to a small relay (a
//! Cloudflare Worker, relay/ in the repository). The relay holds the Discord webhook and the optional GitHub token;
//! the launcher holds neither, only the relay's address.
//!
//! The address is set when the launcher is built: DT_FEEDBACK_URL=https://<worker>/report. A build without it has no
//! Bugs and wishes page. For tests the address may also be http://127.0.0.1 or http://localhost (a local stub).
//!
//! What is sent: the kind (bug or wish), the message, the Discord name if given, the launcher's version and the game's
//! build, and, only when the player ticks it, the launcher's report with the game log's last lines (the user's
//! folder, account number and Steam ids that the launcher can find are taken out first).

use serde::Serialize;
use std::io::Read;
use std::time::Duration;

pub const MAX_MESSAGE: usize = 2000;
pub const MIN_MESSAGE: usize = 10;
pub const MAX_CONTACT: usize = 40;
/// The log is cut to its last this many bytes.
pub const MAX_LOG: usize = 48 * 1024;

/// The relay's address this launcher was built with, if any.
pub fn relay() -> Option<&'static str> {
    option_env!("DT_FEEDBACK_URL").map(str::trim).filter(|u| allowed_url(u))
}
/// https anywhere; plain http only to this PC (a test stub).
pub fn allowed_url(u: &str) -> bool {
    u.starts_with("https://") || u.starts_with("http://127.0.0.1:") || u.starts_with("http://localhost:")
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Bug,
    Wish,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub kind: Kind,
    pub message: String,
    /// the player's Discord name, so the reply can find them; empty when not given
    pub contact: String,
    pub launcher: String,
    /// the game's Steam build, or "?" when not known
    pub game: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
}

/// What is wrong with the report before it is sent, in the player's words.
pub fn check(r: &Report) -> Result<(), String> {
    let n = r.message.trim().chars().count();
    if n < MIN_MESSAGE {
        return Err(format!("Write a little more (at least {MIN_MESSAGE} letters)."));
    }
    if n > MAX_MESSAGE {
        return Err(format!("That is {n} letters; the most is {MAX_MESSAGE}."));
    }
    if r.contact.trim().chars().count() > MAX_CONTACT {
        return Err(format!("The Discord name is longer than {MAX_CONTACT} letters."));
    }
    Ok(())
}

/// The last MAX_LOG bytes of a log, cut at a line start.
pub fn tail(log: &str) -> String {
    if log.len() <= MAX_LOG {
        return log.to_string();
    }
    let mut from = log.len() - MAX_LOG;
    while !log.is_char_boundary(from) {
        from += 1;
    }
    let cut = &log[from..];
    let cut = cut.find('\n').map_or(cut, |k| &cut[k + 1..]);
    format!("(the log's first part is left out)\n{cut}")
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(8)).timeout(Duration::from_secs(25)).redirects(0).build()
}

/// Sends the report. Ok is what to tell the player; Err says what went wrong, in plain words. Blocks: call it off the
/// UI thread.
pub fn send(url: &str, r: &Report) -> Result<String, String> {
    if !allowed_url(url) {
        return Err("This launcher's report address is not valid.".to_string());
    }
    check(r)?;
    let mut r = r.clone();
    r.message = r.message.trim().to_string();
    r.contact = r.contact.trim().to_string();
    r.log = r.log.as_deref().map(tail);
    let body = serde_json::to_string(&r).map_err(|x| x.to_string())?;
    let resp = agent().post(url)
        .set("Content-Type", "application/json")
        .set("User-Agent", &format!("DirtTownLauncher/{}", env!("CARGO_PKG_VERSION")))
        .send_string(&body);
    match resp {
        Ok(x) if x.status() == 200 || x.status() == 201 => Ok(match r.kind {
            Kind::Bug => "Sent. Thanks for the report!".to_string(),
            Kind::Wish => "Sent. Thanks for the idea!".to_string(),
        }),
        Ok(x) => Err(format!("The report was not taken (HTTP {}). Try again later.", x.status())),
        Err(ureq::Error::Status(429, _)) => Err("Too many reports from this connection. Wait a few minutes, then send again.".to_string()),
        Err(ureq::Error::Status(code, x)) if (400..500).contains(&code) => {
            // the relay's own words, when it gave a short plain reason
            let mut t = String::new();
            let _ = x.into_reader().take(400).read_to_string(&mut t);
            let why = serde_json::from_str::<serde_json::Value>(&t).ok()
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(|s| s.chars().take(160).collect::<String>()));
            Err(match why {
                Some(w) => format!("The report was not taken: {w}"),
                None => format!("The report was not taken (HTTP {code})."),
            })
        }
        Err(ureq::Error::Status(code, _)) => Err(format!("The report box is not working right now (HTTP {code}). Try again later.")),
        Err(ureq::Error::Transport(_)) => Err("Could not reach the report box. Check your internet, then send again.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn report() -> Report {
        Report { kind: Kind::Bug, message: "  The radio crashes when I spawn it.  ".into(), contact: " digger#1 ".into(), launcher: "1.5.21".into(), game: "27290801".into(), log: None }
    }

    /// A one-shot HTTP server on this PC: answers `status` with `body`, and hands back the request it read.
    fn stub(status: u16, body: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/report", l.local_addr().unwrap().port());
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 8192];
            // read the head, then as much body as Content-Length says
            loop {
                let n = s.read(&mut buf).unwrap();
                req.extend_from_slice(&buf[..n]);
                let t = String::from_utf8_lossy(&req).to_string();
                if let Some(k) = t.find("\r\n\r\n") {
                    let len = t.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap())).unwrap_or(0);
                    if req.len() >= k + 4 + len {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            write!(s, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            String::from_utf8_lossy(&req).to_string()
        });
        (url, h)
    }

    #[test]
    fn checks_the_message_and_the_name() {
        assert!(check(&report()).is_ok());
        assert!(check(&Report { message: "  short   ".into(), ..report() }).unwrap_err().contains("at least"));
        assert!(check(&Report { message: "x".repeat(MAX_MESSAGE + 1), ..report() }).unwrap_err().contains("most"));
        assert!(check(&Report { contact: "y".repeat(MAX_CONTACT + 1), ..report() }).is_err());
        assert!(allowed_url("https://x.workers.dev/report") && allowed_url("http://127.0.0.1:8787/report"));
        assert!(!allowed_url("http://example.com/report") && !allowed_url("ftp://x"));
    }

    #[test]
    fn a_long_log_keeps_its_end() {
        let log: String = (0..20000).map(|i| format!("line {i}\n")).collect();
        let t = tail(&log);
        assert!(t.len() <= MAX_LOG + 64 && t.starts_with("(the log's first part") && t.ends_with("line 19999\n"));
        assert_eq!(tail("short\n"), "short\n");
    }

    #[test]
    fn sends_the_report_to_the_relay_and_reads_its_answer() {
        let (url, h) = stub(200, r#"{"ok":true}"#);
        let r = Report { log: Some("game log line".into()), ..report() };
        assert_eq!(send(&url, &r).unwrap(), "Sent. Thanks for the report!");
        let req = h.join().unwrap();
        assert!(req.starts_with("POST /report HTTP/1.1"));
        let body: serde_json::Value = serde_json::from_str(&req[req.find("\r\n\r\n").unwrap() + 4..]).unwrap();
        assert_eq!(body["kind"], "bug");
        assert_eq!(body["message"], "The radio crashes when I spawn it.");
        assert_eq!(body["contact"], "digger#1");
        assert_eq!(body["game"], "27290801");
        assert_eq!(body["log"], "game log line");
        // no log key unless one is attached
        let (url, h) = stub(200, r#"{"ok":true}"#);
        send(&url, &Report { kind: Kind::Wish, ..report() }).unwrap();
        let req = h.join().unwrap();
        assert!(!req.contains("\"log\"") && req.contains("\"kind\":\"wish\""));
    }

    #[test]
    fn says_why_a_report_was_not_taken() {
        let (url, h) = stub(429, r#"{"ok":false,"error":"slow down"}"#);
        assert!(send(&url, &report()).unwrap_err().starts_with("Too many reports"));
        h.join().unwrap();
        let (url, h) = stub(400, r#"{"ok":false,"error":"message too long"}"#);
        assert_eq!(send(&url, &report()).unwrap_err(), "The report was not taken: message too long");
        h.join().unwrap();
        let (url, h) = stub(502, r#"{"ok":false}"#);
        assert!(send(&url, &report()).unwrap_err().contains("HTTP 502"));
        h.join().unwrap();
        // nothing listening
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(send(&format!("http://127.0.0.1:{port}/report"), &report()).unwrap_err().starts_with("Could not reach"));
        // a short message never leaves the PC
        assert!(send("http://127.0.0.1:9/report", &Report { message: "hi".into(), ..report() }).unwrap_err().contains("at least"));
    }
}
