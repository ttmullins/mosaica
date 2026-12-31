//! Signing in to Ravelry, so that PDFs in the person's own Ravelry library can come straight in.
//!
//! Ravelry only hands out PDFs through OAuth. The person makes an OAuth 2.1 key for themselves,
//! approves it once in their browser, and Ravelry sends the browser back to this computer.
use crate::ravelry::{API, base64, encode, safe_link, text};
use crate::store::{read_json, settings_path, write_json};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const PORT: u16 = 38117;
/// Has to be entered on Ravelry exactly like this.
pub const REDIRECT: &str = "http://localhost:38117/ravelry";
pub const AUTH: &str = "https://auth.ravelry.com";
const MAX_PDF: u64 = 150 << 20;

#[derive(Clone, PartialEq)]
pub struct Site {
    pub api: String,
    pub auth: String,
}
impl Default for Site {
    fn default() -> Self {
        Self { api: API.into(), auth: AUTH.into() }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Account {
    id: String,
    secret: String,
    /// Swapped for a new one on every use, so it is saved each time.
    refresh: String,
    #[serde(skip)]
    access: Option<(String, Instant)>,
    #[serde(skip)]
    site: Site,
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub id: u64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Files(Vec<File>),
    /// For sale, and not in the library.
    NotOwned,
    /// Kept on the designer's own site, or not as a PDF.
    Elsewhere,
}

enum Fail {
    Status(u16),
    Other(String),
}
impl Fail {
    fn explain(self) -> String {
        match self {
            Fail::Status(429) => "Ravelry's daily limit for downloads was reached. Try again tomorrow, or download it in your browser.".into(),
            Fail::Status(401 | 403) => "Ravelry did not allow that. Sign in again under Direct downloads.".into(),
            Fail::Status(404) => "Ravelry no longer has that.".into(),
            Fail::Status(c) => format!("Ravelry is having trouble (code {c}). Try again shortly."),
            Fail::Other(e) => e,
        }
    }
}

enum Body<'a> {
    None,
    Form(&'a [(&'a str, &'a str)]),
    Json(Value),
}

fn send(url: &str, auth: Option<&str>, body: Option<Body>, limit: u64, secs: u64) -> Result<Vec<u8>, Fail> {
    if !safe_link(url) {
        return Err(Fail::Other("That address is not secure, so it was not opened.".into()));
    }
    let wait = Some(Duration::from_secs(secs));
    let answer = match body {
        None => {
            let mut r = ureq::get(url).config().timeout_global(wait).build();
            if let Some(a) = auth {
                r = r.header("Authorization", a);
            }
            r.call()
        }
        Some(b) => {
            let mut r = ureq::post(url).config().timeout_global(wait).build();
            if let Some(a) = auth {
                r = r.header("Authorization", a);
            }
            let (kind, data) = match b {
                Body::None => ("application/x-www-form-urlencoded", String::new()),
                Body::Form(f) => ("application/x-www-form-urlencoded", f.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&")),
                Body::Json(v) => ("application/json", v.to_string()),
            };
            r.header("Content-Type", kind).send(data.as_bytes())
        }
    };
    match answer {
        Ok(mut a) => a.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| Fail::Other(format!("The download was interrupted: {e}"))),
        Err(ureq::Error::StatusCode(c)) => Err(Fail::Status(c)),
        Err(_) => Err(Fail::Other("Could not reach Ravelry. Check your internet connection.".into())),
    }
}

fn json_of(b: Result<Vec<u8>, Fail>) -> Result<Value, Fail> {
    serde_json::from_slice(&b?).map_err(|_| Fail::Other("Ravelry sent something unexpected. Try again shortly.".into()))
}

/// Random text that is safe in an address.
fn secret_word() -> Result<String, String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|e| format!("This computer could not make a random number: {e}"))?;
    Ok(url_base64(&b))
}
fn url_base64(b: &[u8]) -> String {
    base64(b).replace('+', "-").replace('/', "_").trim_end_matches('=').into()
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(if b[i] == b'+' { b' ' } else { b[i] }));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A sign-in that is waiting for the browser to come back.
pub struct SignIn {
    /// Page to open in the browser.
    pub visit: String,
    state: String,
    verifier: String,
    doors: Vec<TcpListener>,
    id: String,
    secret: String,
    site: Site,
}

impl SignIn {
    pub fn start(site: Site, id: &str, secret: &str) -> Result<Self, String> {
        let (state, verifier) = (secret_word()?, secret_word()?);
        // Browsers may take "localhost" either way. Only this computer can knock on these.
        let mut doors = vec![TcpListener::bind(("127.0.0.1", PORT)).map_err(|_| "Another sign-in is still waiting. Close other Mosaica windows and try again.".to_string())?];
        doors.extend(TcpListener::bind(("::1", PORT)));
        for d in &doors {
            d.set_nonblocking(true).map_err(|e| e.to_string())?;
        }
        let challenge = url_base64(&Sha256::digest(verifier.as_bytes()));
        let visit = format!(
            "{}/oauth2/auth?response_type=code&client_id={}&redirect_uri={}&scope={}&state={state}&code_challenge={challenge}&code_challenge_method=S256",
            site.auth, encode(id), encode(REDIRECT), encode("offline_access library-pdf")
        );
        Ok(Self { visit, state, verifier, doors, id: id.into(), secret: secret.into(), site })
    }

    /// Wait for the person to approve, for at most `patience`.
    pub fn finish(self, patience: Duration, stop: &AtomicBool) -> Result<Account, String> {
        let a = self.finish_unsaved(patience, stop)?;
        a.save()?;
        Ok(a)
    }

    fn finish_unsaved(self, patience: Duration, stop: &AtomicBool) -> Result<Account, String> {
        let end = Instant::now() + patience;
        let code = loop {
            if stop.load(Ordering::Relaxed) {
                return Err("Sign-in was stopped.".into());
            }
            if Instant::now() > end {
                return Err("Nothing came back from Ravelry. Check that the redirect address on Ravelry matches exactly, then try again.".into());
            }
            match self.doors.iter().find_map(|d| d.accept().ok()) {
                Some((s, _)) => {
                    if let Some(r) = self.greet(s) {
                        break r?;
                    }
                }
                None => std::thread::sleep(Duration::from_millis(60)),
            }
        };
        let mut a = Account { id: self.id, secret: self.secret, refresh: String::new(), access: None, site: self.site };
        a.trade(&[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", REDIRECT), ("code_verifier", &self.verifier)]).map_err(|f| match f {
            Fail::Status(400 | 401 | 403) => "Ravelry did not accept the client ID and secret. Check both, and that the key is of the OAuth 2.1 kind.".into(),
            f => f.explain(),
        })?;
        if a.refresh.is_empty() {
            return Err("Ravelry did not allow Mosaica to stay signed in. Try again.".into());
        }
        Ok(a)
    }

    /// Answer the browser. `None` when the request was something else, such as the tab's icon.
    fn greet(&self, mut s: TcpStream) -> Option<Result<String, String>> {
        s.set_nonblocking(false).ok()?;
        s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        let (mut got, mut b) = (vec![], [0u8; 2048]);
        while got.len() < 16_384 && !got.windows(4).any(|w| w == b"\r\n\r\n") {
            match s.read(&mut b) {
                Ok(n) if n > 0 => got.extend(&b[..n]),
                _ => break,
            }
        }
        let line = String::from_utf8_lossy(&got).lines().next().unwrap_or("").to_string();
        let query = line.strip_prefix("GET /ravelry?").and_then(|l| l.split(' ').next()).map(str::to_string);
        let field = |k: &str| query.as_ref()?.split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == k).map(|p| decode(p.1));
        // Anything without our own random word did not come from this sign-in.
        let ours = field("state").as_deref() == Some(self.state.as_str());
        let (code, said) = if ours { ("200 OK", if field("code").is_some() { "Signed in. You can close this tab and go back to Mosaica." } else { "Sign-in was not completed. You can close this tab." }) } else { ("404 Not Found", "Nothing here.") };
        let page = format!("<!doctype html><meta charset=utf-8><title>Mosaica</title><p style=\"font:18px sans-serif;margin:3em\">{said}</p>");
        let _ = write!(s, "HTTP/1.1 {code}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
        if !ours {
            return None;
        }
        Some(field("code").ok_or_else(|| match field("error").as_deref() {
            Some("access_denied") => "You did not allow Mosaica on Ravelry, so nothing was set up.".into(),
            Some("invalid_scope") => "Ravelry does not let this key download PDFs. Check that it is of the OAuth 2.1 kind.".into(),
            _ => "Ravelry did not complete the sign-in. Check the redirect address and try again.".into(),
        }))
    }
}

impl Account {
    fn path() -> PathBuf {
        settings_path().with_file_name("ravelry-account.json")
    }
    pub fn load(site: Site) -> Option<Self> {
        read_json::<Self>(&Self::path()).ok().map(|a| Self { site, ..a })
    }
    fn save(&self) -> Result<(), String> {
        write_json(&Self::path(), self)
    }
    pub fn forget() -> Result<(), String> {
        match std::fs::remove_file(Self::path()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Could not remove the Ravelry sign-in: {e}")),
            _ => Ok(()),
        }
    }

    fn trade(&mut self, form: &[(&str, &str)]) -> Result<(), Fail> {
        let auth = format!("Basic {}", base64(format!("{}:{}", encode(&self.id), encode(&self.secret)).as_bytes()));
        let v = json_of(send(&format!("{}/oauth2/token", self.site.auth), Some(&auth), Some(Body::Form(form)), 1 << 20, 25))?;
        let token = text(&v["access_token"]).ok_or(Fail::Other("Ravelry sent something unexpected. Try again shortly.".into()))?;
        let lasts = v["expires_in"].as_u64().unwrap_or(600).saturating_sub(60);
        self.access = Some((token, Instant::now() + Duration::from_secs(lasts)));
        if let Some(r) = text(&v["refresh_token"]) {
            self.refresh = r;
        }
        Ok(())
    }

    fn token(&mut self) -> Result<String, String> {
        if let Some((t, until)) = &self.access && Instant::now() < *until {
            return Ok(t.clone());
        }
        let old = self.refresh.clone();
        self.trade(&[("grant_type", "refresh_token"), ("refresh_token", &old)]).map_err(|f| match f {
            Fail::Status(400 | 401 | 403) => "Ravelry signed Mosaica out. Sign in again under Direct downloads.".into(),
            f => f.explain(),
        })?;
        #[cfg(not(test))]
        self.save()?;
        Ok(self.access.as_ref().unwrap().0.clone())
    }

    fn call(&mut self, path: &str, body: Option<Value>, post: bool) -> Result<Value, String> {
        let url = format!("{}{path}", self.site.api);
        for again in [true, false] {
            let auth = format!("Bearer {}", self.token()?);
            let b = post.then(|| body.clone().map_or(Body::None, Body::Json));
            match json_of(send(&url, Some(&auth), b, 8 << 20, 25)) {
                // PDF permission can run out early; one fresh token settles it.
                Err(Fail::Status(401)) if again => self.access = None,
                r => return r.map_err(Fail::explain),
            }
        }
        unreachable!()
    }

    /// The PDFs of a pattern. A free one hosted by Ravelry is first added to the person's library,
    /// which is how Ravelry gives access to its file.
    pub fn find(&mut self, pattern: u64) -> Result<Found, String> {
        let v = self.call(&format!("/patterns/{pattern}.json"), None, false)?;
        let p = &v["pattern"];
        let files = |v: &Value| -> Vec<File> {
            v["volume"]["volume_attachments"].as_array().into_iter().flatten()
                .filter(|a| a["content_type"].as_str().is_none_or(|t| t.contains("pdf")))
                .filter_map(|a| Some(File { id: a["product_attachment_id"].as_u64()?, name: text(&a["filename"]).unwrap_or_else(|| "pattern.pdf".into()) }))
                .collect()
        };
        let mut out: Vec<File> = vec![];
        for id in p["volumes_in_library"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
            for f in files(&self.call(&format!("/volumes/{id}.json"), None, false)?) {
                if !out.contains(&f) {
                    out.push(f);
                }
            }
        }
        let (free, hosted) = (p["free"].as_bool() == Some(true), p["ravelry_download"].as_bool() == Some(true));
        if out.is_empty() && free && hosted {
            out = files(&self.call("/volumes/create.json", Some(json!({ "pattern_id": pattern })), true)?);
        }
        Ok(if !out.is_empty() { Found::Files(out) } else if hosted && !free { Found::NotOwned } else { Found::Elsewhere })
    }

    /// Save a PDF to a folder, never over another file.
    pub fn download(&mut self, f: &File, dir: &Path) -> Result<PathBuf, String> {
        let v = self.call(&format!("/product_attachments/{}/generate_download_link.json", f.id), None, true)?;
        let url = text(&v["download_link"]["url"]).ok_or("Ravelry did not give a link for that file. Try again shortly.")?;
        // The link itself is the permission, so the sign-in is not sent along.
        let b = send(&url, None, None, MAX_PDF, 240).map_err(Fail::explain)?;
        if !b.windows(5).take(1024).any(|w| w == b"%PDF-") {
            return Err("Ravelry sent something that is not a PDF. Try downloading it in your browser.".into());
        }
        let stem: String = f.name.trim_end_matches(".pdf").trim_end_matches(".PDF").chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '_' }).take(100).collect();
        let stem = if stem.trim().is_empty() { "pattern" } else { stem.trim() };
        for n in 1..1000 {
            let path = dir.join(if n == 1 { format!("{stem}.pdf") } else { format!("{stem} ({n}).pdf") });
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut o) => return o.write_all(&b).map(|()| path).map_err(|e| format!("Could not save the PDF: {e}")),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if std::fs::read(&path).is_ok_and(|old| old == b) {
                        return Ok(path);
                    }
                }
                Err(e) => return Err(format!("Could not save the PDF: {e}")),
            }
        }
        Err("Could not save the PDF.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ravelry::pretend::{CLIENT, SECRET, serve};

    /// One test, because only one sign-in at a time can wait at the fixed address.
    #[test]
    fn signing_in_and_fetching_pdfs() {
        let dir = std::env::temp_dir().join(format!("mosaica-account-{}", crate::pattern::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (base, log) = serve();
        let site = Site { api: base.clone(), auth: base };
        let go = AtomicBool::new(false);
        let enter = |secret: &str, visit: fn(&str)| {
            let s = SignIn::start(site.clone(), CLIENT, secret).unwrap();
            let url = s.visit.clone();
            assert!(url.contains("redirect_uri=http%3A%2F%2Flocalhost%3A38117%2Fravelry&scope=offline_access%20library-pdf&"), "{url}");
            std::thread::spawn(move || visit(&url));
            // Saving goes beside the settings, so tests stop short of that.
            s.finish_unsaved(Duration::from_secs(20), &go)
        };
        let browser = |url: &str| {
            // Strangers, icons and answers to some other sign-in are ignored.
            for p in ["favicon.ico", "ravelry?code=evil&state=guess", "ravelry?error=access_denied"] {
                assert!(matches!(ureq::get(format!("http://127.0.0.1:{PORT}/{p}")).call(), Err(ureq::Error::StatusCode(404))));
            }
            ureq::get(url).call().unwrap();
        };
        let deny = |url: &str| {
            let state = url.split("state=").nth(1).unwrap().split('&').next().unwrap();
            ureq::get(format!("http://127.0.0.1:{PORT}/ravelry?error=access_denied&state={state}")).call().unwrap();
        };
        assert!(enter(SECRET, deny).err().unwrap().contains("did not allow"));
        assert!(enter("wrong", browser).err().unwrap().contains("client ID and secret"));
        let mut a = enter(SECRET, browser).unwrap();

        assert_eq!(a.find(4).unwrap(), Found::Elsewhere);
        assert_eq!(a.find(5).unwrap(), Found::NotOwned);
        assert!(matches!(a.find(6).unwrap(), Found::Files(f) if f.len() == 2));
        let Found::Files(f) = a.find(3).unwrap() else { panic!() };
        // The permission runs out: the next call gets a new one by itself.
        a.access.as_mut().unwrap().0 = "stale".into();
        let p = a.download(&f[0], &dir).unwrap();
        assert_eq!(p.file_name().unwrap(), "Blanket_ 3.pdf");
        assert!(a.refresh == "refresh-2" && std::fs::read(&p).unwrap().starts_with(b"%PDF"));
        std::fs::write(&p, "mine").unwrap();
        assert_eq!(a.download(&f[0], &dir).unwrap().file_name().unwrap(), "Blanket_ 3 (2).pdf");
        assert_eq!(std::fs::read(&p).unwrap(), b"mine", "nothing is written over");
        assert!(log.lock().unwrap().iter().filter(|l| l.starts_with("/files/")).all(|l| l.ends_with('|')), "the sign-in must not travel with file requests");

        let s = SignIn::start(site, CLIENT, SECRET).unwrap();
        assert!(s.finish_unsaved(Duration::from_millis(100), &go).err().unwrap().contains("Nothing came back"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
