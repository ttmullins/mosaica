//! Looking through Ravelry's pattern database with a read-only key from ravelry.com/pro/developer.
//!
//! Ravelry gives listings, photos and links, not the charts themselves. Patterns are still
//! downloaded or bought on Ravelry or the designer's own site, and then imported.
use crate::store::{read_json, settings_path, write_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

pub const API: &str = "https://api.ravelry.com";
pub const KEYS_PAGE: &str = "https://www.ravelry.com/pro/developer";
const MAX_JSON: u64 = 8 << 20;
const MAX_PHOTO: u64 = 12 << 20;
pub const PAGE_SIZE: usize = 48;

/// The user name and password Ravelry issues for one app. Not the account's own password.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub user: String,
    pub password: String,
}
impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(hidden)")
    }
}
impl Key {
    /// Beside the settings on this computer, never in the folder that may be synced or shared.
    fn path() -> PathBuf {
        settings_path().with_file_name("ravelry-key.json")
    }
    pub fn load() -> Option<Self> {
        read_json(&Self::path()).ok()
    }
    pub fn save(&self) -> Result<(), String> {
        write_json(&Self::path(), self)
    }
    pub fn forget() -> Result<(), String> {
        match std::fs::remove_file(Self::path()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Could not remove the Ravelry key: {e}")),
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Best,
    Hot,
    Popular,
    Favorites,
    Newest,
    Rating,
}
impl Sort {
    pub const ALL: [Sort; 6] = [Sort::Best, Sort::Hot, Sort::Popular, Sort::Favorites, Sort::Newest, Sort::Rating];
    pub fn label(self) -> &'static str {
        match self {
            Sort::Best => "Best match",
            Sort::Hot => "Hot right now",
            Sort::Popular => "Most popular",
            Sort::Favorites => "Most favorites",
            Sort::Newest => "Newest",
            Sort::Rating => "Rating",
        }
    }
    fn word(self) -> &'static str {
        match self {
            Sort::Best => "best",
            Sort::Hot => "recently-popular",
            Sort::Popular => "popularity",
            Sort::Favorites => "favorites",
            Sort::Newest => "date",
            Sort::Rating => "rating",
        }
    }
}

/// What a pattern makes, by Ravelry's own categories.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Makes {
    #[default]
    Blankets,
    Pillows,
    Wall,
    Bags,
    Hats,
    Scarves,
    Anything,
}
impl Makes {
    pub const ALL: [Makes; 7] = [Makes::Blankets, Makes::Pillows, Makes::Wall, Makes::Bags, Makes::Hats, Makes::Scarves, Makes::Anything];
    pub fn label(self) -> &'static str {
        match self {
            Makes::Blankets => "Blankets",
            Makes::Pillows => "Pillows",
            Makes::Wall => "Wall hangings",
            Makes::Bags => "Bags",
            Makes::Hats => "Hats",
            Makes::Scarves => "Scarves",
            Makes::Anything => "Everything",
        }
    }
    fn word(self) -> &'static str {
        match self {
            Makes::Blankets => "blanket",
            Makes::Pillows => "pillow",
            Makes::Wall => "wallhanging",
            Makes::Bags => "bag",
            Makes::Hats => "hat",
            Makes::Scarves => "scarf",
            Makes::Anything => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    pub words: String,
    pub makes: Makes,
    /// Tagged by Ravelry as mosaic crochet, which finds far more than searching for the word.
    pub mosaic: bool,
    /// Must mention "overlay", as opposed to the inset kind.
    pub overlay: bool,
    pub free: bool,
    /// The PDF is on Ravelry itself.
    pub hosted: bool,
    pub sort: Sort,
    pub page: usize,
}

impl Default for Query {
    fn default() -> Self {
        Self { words: String::new(), makes: Makes::Blankets, mosaic: true, overlay: false, free: false, hosted: false, sort: Sort::Popular, page: 1 }
    }
}
impl Query {
    /// Search terms as Ravelry's site and its app door both understand them.
    pub fn terms(&self) -> String {
        let mut words: Vec<&str> = self.words.split_whitespace().collect();
        if self.overlay && !words.iter().any(|w| w.eq_ignore_ascii_case("overlay")) {
            words.push("overlay");
        }
        let mut out = "craft=crochet".to_string();
        let mut add = |k: &str, v: &str| if !v.is_empty() { out += &format!("&{k}={v}") };
        add("query", &encode(&words.join(" ")));
        add("pa", if self.mosaic { "mosaic" } else { "" });
        add("pc", self.makes.word());
        add("availability", match (self.free, self.hosted) { (true, true) => "free%2Bravelry", (true, false) => "free", (false, true) => "ravelry", _ => "" });
        add("sort", self.sort.word());
        out
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub id: u64,
    pub name: String,
    pub designer: String,
    pub free: bool,
    pub photo: Option<String>,
    permalink: String,
}
impl Listing {
    pub fn web_page(&self) -> String {
        format!("https://www.ravelry.com/patterns/library/{}", self.permalink)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Results {
    pub patterns: Vec<Listing>,
    pub total: usize,
    pub page: usize,
    pub pages: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub listing: Listing,
    pub photos: Vec<String>,
    /// Label and value, only those Ravelry knows.
    pub facts: Vec<(&'static str, String)>,
    pub notes: String,
    /// Where to download or buy it.
    pub get: Option<String>,
}

#[derive(Clone)]
pub struct Client {
    pub base: String,
    pub key: Key,
}

pub(crate) fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub(crate) fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    data.chunks(3)
        .flat_map(|c| {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            (0..4).map(move |i| if i <= c.len() { A[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' })
        })
        .collect()
}

/// Encrypted addresses only; plain ones just for this computer, which the tests use.
pub(crate) fn safe_link(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://127.0.0.1:")
}

fn fetch(url: &str, key: Option<&Key>, limit: u64) -> Result<Vec<u8>, String> {
    if !safe_link(url) {
        return Err("That address is not secure, so it was not opened.".into());
    }
    let mut r = ureq::get(url).config().timeout_global(Some(Duration::from_secs(25))).build();
    if let Some(k) = key {
        r = r.header("Authorization", format!("Basic {}", base64(format!("{}:{}", k.user, k.password).as_bytes())));
    }
    match r.call() {
        Ok(mut a) => a.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| format!("The download was interrupted: {e}")),
        Err(ureq::Error::StatusCode(401 | 403)) => Err("Ravelry did not accept the key. Check both parts, or make a new read-only key.".into()),
        Err(ureq::Error::StatusCode(404)) => Err("Ravelry no longer has that.".into()),
        Err(ureq::Error::StatusCode(429)) => Err("Ravelry asked us to slow down. Wait a minute and try again.".into()),
        Err(ureq::Error::StatusCode(c)) => Err(format!("Ravelry is having trouble (code {c}). Try again shortly.")),
        Err(_) => Err("Could not reach Ravelry. Check your internet connection.".into()),
    }
}

// Ravelry leaves out or nulls many fields, and sends some numbers as text, so nothing is assumed.
pub(crate) fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())
}
fn whole(v: &Value) -> usize {
    number(v).map_or(0, |n| n.max(0.0) as usize)
}
fn link(v: &Value) -> Option<String> {
    text(v).filter(|u| safe_link(u))
}
fn photo(v: &Value, sizes: &[&str]) -> Option<String> {
    sizes.iter().find_map(|s| link(&v[*s]))
}

fn listing(v: &Value) -> Option<Listing> {
    let id = v["id"].as_u64()?;
    let who = |k: &str| text(&v[k]["name"]);
    let permalink: String = text(&v["permalink"]).unwrap_or_else(|| id.to_string()).chars().filter(|c| c.is_ascii_alphanumeric() || "-_".contains(*c)).collect();
    Some(Listing {
        id,
        name: text(&v["name"]).unwrap_or_else(|| "Untitled".into()),
        designer: who("designer").or_else(|| who("pattern_author")).unwrap_or_default(),
        free: v["free"].as_bool().unwrap_or(false),
        photo: photo(&v["first_photo"], &["small2_url", "small_url", "medium_url", "square_url"]),
        permalink,
    })
}

/// Notes arrive as Markdown. Keep the words, drop most of the marks.
fn plain_notes(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("](") {
        let Some(end) = rest[i..].find(')') else { break };
        let head = &rest[..i];
        match head.rfind('[') {
            Some(j) => {
                out += head[..j].trim_end_matches('!');
                out += &head[j + 1..];
            }
            None => out += head,
        }
        rest = &rest[i + end + 1..];
    }
    out += rest;
    let lines: Vec<String> = out.replace("**", "").replace("__", "").lines().map(|l| l.trim().trim_start_matches('#').trim().to_string()).collect();
    let mut out = String::new();
    for l in lines {
        if !(l.is_empty() && (out.is_empty() || out.ends_with("\n\n"))) {
            out += &l;
            out.push('\n');
        }
    }
    out.trim_end().to_string()
}

impl Client {
    pub fn new(key: Key) -> Self {
        Self { base: API.into(), key }
    }

    fn json(&self, path: &str) -> Result<Value, String> {
        let b = fetch(&format!("{}{path}", self.base), Some(&self.key), MAX_JSON)?;
        serde_json::from_slice(&b).map_err(|_| "Ravelry sent something unexpected. Try again shortly.".into())
    }

    pub fn search(&self, q: &Query) -> Result<Results, String> {
        let v = self.json(&format!("/patterns/search.json?{}&page={}&page_size={PAGE_SIZE}", q.terms(), q.page.max(1)))?;
        let list = v["patterns"].as_array().ok_or("Ravelry sent something unexpected. Try again shortly.")?;
        let p = &v["paginator"];
        Ok(Results {
            patterns: list.iter().filter_map(listing).collect(),
            total: whole(&p["results"]).max(list.len()),
            page: whole(&p["page"]).max(1),
            pages: whole(&p["page_count"]).max(whole(&p["last_page"])).max(1),
        })
    }

    pub fn details(&self, id: u64) -> Result<Details, String> {
        let v = self.json(&format!("/patterns/{id}.json"))?;
        let p = &v["pattern"];
        let l = listing(p).ok_or("Ravelry sent something unexpected. Try again shortly.")?;
        let mut facts = vec![];
        let price = text(&p["price"]).filter(|_| !l.free).map(|n| format!("{n} {}", text(&p["currency"]).unwrap_or_default()).trim().to_string());
        let rating = number(&p["rating_average"]).filter(|_| whole(&p["rating_count"]) > 0).map(|r| format!("{r:.1} of 5 from {} people", whole(&p["rating_count"])));
        let yards = (whole(&p["yardage"]), whole(&p["yardage_max"]));
        let yards = match yards {
            (0, _) => None,
            (a, b) if b > a => Some(format!("{a} to {b} yards")),
            (a, _) => Some(format!("{a} yards")),
        };
        let some = |n: usize| (n > 0).then(|| n.to_string());
        let hooks = p["pattern_needle_sizes"].as_array().map(|a| a.iter().filter_map(|h| text(&h["name"])).collect::<Vec<_>>().join(", ")).filter(|s| !s.is_empty());
        for (label, value) in [
            ("Price", if l.free { Some("Free".into()) } else { price }),
            ("Rating", rating),
            ("Yarn", text(&p["yarn_weight"]["name"]).or_else(|| text(&p["yarn_weight_description"]))),
            ("Yarn needed", yards.or_else(|| text(&p["yardage_description"]))),
            ("Hook", hooks),
            ("Sizes", text(&p["sizes_available"])),
            ("Projects", some(whole(&p["projects_count"]))),
            ("Favorites", some(whole(&p["favorites_count"]))),
        ] {
            if let Some(v) = value {
                facts.push((label, v));
            }
        }
        let photos = p["photos"].as_array().map(|a| a.iter().filter_map(|x| photo(x, &["medium2_url", "medium_url", "small2_url"])).take(12).collect()).unwrap_or_default();
        Ok(Details { photos, facts, notes: plain_notes(&text(&p["notes"]).unwrap_or_default()), get: link(&p["download_location"]["url"]), listing: l })
    }
}

/// Photos are public, so the key is never sent with them.
pub fn picture(url: &str) -> Result<image::RgbaImage, String> {
    let b = fetch(url, None, MAX_PHOTO)?;
    let mut r = image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(6000), Some(6000));
    r.limits(limits);
    let i = r.decode().map_err(|e| e.to_string())?;
    Ok(if i.width().max(i.height()) > 900 { i.resize(900, 900, image::imageops::FilterType::Triangle) } else { i }.to_rgba8())
}

/// The newest PDF saved to a folder since a moment, so a download can be picked up in one click.
pub fn new_pdf(dir: &std::path::Path, since: SystemTime) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")))
        .filter_map(|e| Some((e.metadata().ok().filter(|m| m.is_file() && m.len() > 0)?.modified().ok()?, e.path())))
        .filter(|(t, _)| *t >= since)
        .max()
        .map(|p| p.1)
}

/// A pretend Ravelry for tests here and in `tests/`.
#[doc(hidden)]
pub mod pretend {
    use serde_json::json;
    use sha2::Digest;
    use std::collections::HashSet;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::sync::{Arc, Mutex};

    pub const USER: &str = "read-test";
    pub const PASSWORD: &str = "made-up";
    pub const CLIENT: &str = "client-test";
    pub const SECRET: &str = "secret/made+up";

    fn basic(a: &str, b: &str) -> String {
        format!("Basic {}", super::base64(format!("{a}:{b}").as_bytes()))
    }
    fn field(s: &str, k: &str) -> String {
        s.split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == k).map_or(String::new(), |p| p.1.to_string())
    }

    /// Serves until the program ends. Returns the address and a log of `path|authorization`.
    ///
    /// Patterns: even ones are free. 3 is paid and owned, 4 is kept on another site, 5 is paid and
    /// not owned, 6 has two files. Signing in follows the real rules: the code only works with the
    /// matching secret word, and a refresh token works once.
    pub fn serve() -> (String, Arc<Mutex<Vec<String>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let log = Arc::new(Mutex::new(vec![]));
        let (b, seen) = (base.clone(), log.clone());
        std::thread::spawn(move || {
            let (mut challenge, mut turn, mut owned) = (String::new(), 0, HashSet::from([3u64]));
            for mut s in l.incoming().flatten() {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let (mut first, mut auth, mut size) = (String::new(), String::new(), 0);
                let _ = r.read_line(&mut first);
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                        break;
                    }
                    let (k, v) = line.split_once(':').unwrap_or(("", ""));
                    match k.to_lowercase().as_str() {
                        "authorization" => auth = v.trim().into(),
                        "content-length" => size = v.trim().parse().unwrap_or(0),
                        _ => {}
                    }
                }
                let mut body = vec![0; size];
                let _ = r.read_exact(&mut body);
                let body = String::from_utf8_lossy(&body).into_owned();
                let (method, path) = (first.split(' ').next().unwrap_or("").to_string(), first.split(' ').nth(1).unwrap_or("").to_string());
                seen.lock().unwrap().push(format!("{path}|{auth}"));
                let signed = turn > 0 && auth == format!("Bearer access-{turn}");
                let known = auth == basic(USER, PASSWORD) || signed;
                let number = |p: &str| -> u64 { p.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0) };
                let ok = |v: serde_json::Value| ("200 OK", v.to_string().into_bytes());
                let no = |c: &'static str| (c, br#"{"error":"no"}"#.to_vec());
                let mut go = String::new();
                let (code, out): (&str, Vec<u8>) = if let Some(q) = path.strip_prefix("/oauth2/auth?") {
                    challenge = field(q, "code_challenge");
                    go = format!("Location: http://localhost:38117/ravelry?code=code-1&state={}\r\n", field(q, "state"));
                    ("302 Found", vec![])
                } else if path == "/oauth2/token" {
                    let verified = super::base64(&sha2::Sha256::digest(field(&body, "code_verifier").as_bytes())).replace('+', "-").replace('/', "_").trim_end_matches('=') == challenge;
                    let good = match field(&body, "grant_type").as_str() {
                        "authorization_code" => field(&body, "code") == "code-1" && verified,
                        _ => turn > 0 && field(&body, "refresh_token") == format!("refresh-{turn}"),
                    };
                    if auth != basic(CLIENT, "secret%2Fmade%2Bup") {
                        no("401 Unauthorized")
                    } else if !good {
                        no("400 Bad Request")
                    } else {
                        turn += 1;
                        ok(json!({"access_token": format!("access-{turn}"), "refresh_token": format!("refresh-{turn}"), "expires_in": 3600}))
                    }
                } else if path.starts_with("/files/") {
                    ("200 OK", crate::pdf::export(&crate::library::design("trellis").pattern(crate::pattern::Kind::Square), false, Default::default()))
                } else if path.starts_with("/photo") {
                    let n = path.bytes().map(u32::from).sum::<u32>();
                    let i = image::RgbImage::from_fn(320, 240, |x, y| if (x / 20 + y / 20 + n) % 3 == 0 { image::Rgb([20, 90, 110]) } else { image::Rgb([240, 225, 200 - (n % 90) as u8]) });
                    let mut v = std::io::Cursor::new(vec![]);
                    i.write_to(&mut v, image::ImageFormat::Png).unwrap();
                    ("200 OK", v.into_inner())
                } else if !known {
                    no("401 Unauthorized")
                } else if path.starts_with("/patterns/search.json") {
                    let page = if path.contains("page=2&") { 2 } else { 1 };
                    let list: Vec<_> = (1..=12).map(|i| i + 12 * (page - 1)).map(|i| json!({
                        "id": i, "name": format!("Test Blanket {i}"), "permalink": format!("test-blanket-{i}"), "free": i % 2 == 0,
                        "designer": {"name": format!("Designer {}", i % 3)},
                        "first_photo": if i % 5 == 0 { json!(null) } else { json!({"small2_url": format!("{b}/photo/{i}.png")}) },
                    })).collect();
                    ok(json!({"patterns": list, "paginator": {"page": page, "page_count": 2, "results": 24, "page_size": 12, "last_page": 2}}))
                } else if path.starts_with("/patterns/") {
                    let id = number(&path);
                    ok(json!({"pattern": {
                        "id": id, "name": format!("Test Blanket {id}"), "permalink": format!("test-blanket-{id}"), "free": id % 2 == 0,
                        "price": 6.5, "currency": "USD", "pattern_author": {"name": "Designer 1"}, "rating_average": "4.75", "rating_count": 8,
                        "yardage": 1200, "yardage_max": null, "yarn_weight": {"name": "Worsted"}, "pattern_needle_sizes": [{"name": "5.0 mm (H)"}],
                        "photos": [{"medium2_url": format!("{b}/photo/a.png")}, {"medium2_url": format!("{b}/photo/b.png")}],
                        "notes": "## About\r\n\r\n\r\nA **bold** design. See [my site](https://example.com/x) for help.",
                        "ravelry_download": id != 4, "volumes_in_library": if signed && owned.contains(&id) { json!([900 + id]) } else { json!([]) },
                        "download_location": {"url": "https://www.ravelry.com/dl/test", "free": id % 2 == 0, "type": "ravelry"},
                    }}))
                } else if signed && (path == "/volumes/create.json" && method == "POST" || path.starts_with("/volumes/9")) {
                    let id = if method == "POST" { number(&body) } else { number(&path) - 900 };
                    owned.insert(id);
                    let mut files = vec![json!({"product_attachment_id": id * 10, "filename": format!("Blanket: {id}.pdf"), "content_type": "application/pdf"})];
                    if id == 6 {
                        files.push(json!({"product_attachment_id": 61, "filename": "Left-handed.pdf", "content_type": "application/pdf"}));
                    }
                    ok(json!({"volume": {"id": 900 + id, "volume_attachments": files}}))
                } else if signed && method == "POST" && path.starts_with("/product_attachments/") {
                    ok(json!({"download_link": {"url": format!("{b}/files/{}.pdf", number(&path))}}))
                } else {
                    no("404 Not Found")
                };
                let _ = write!(s, "HTTP/1.1 {code}\r\n{go}Content-Length: {}\r\nConnection: close\r\n\r\n", out.len());
                let _ = s.write_all(&out);
            }
        });
        (base, log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client() -> (Client, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let (base, log) = pretend::serve();
        (Client { base, key: Key { user: pretend::USER.into(), password: pretend::PASSWORD.into() } }, log)
    }

    #[test]
    fn searching_sends_the_right_question_and_reads_the_answer() {
        assert_eq!([base64(b""), base64(b"a"), base64(b"ab"), base64(b"abc")], ["", "YQ==", "YWI=", "YWJj"]);
        let (c, log) = client();
        let r = c.search(&Query { words: " no\u{eb}l & x=1 ".into(), free: true, hosted: true, overlay: true, sort: Sort::Hot, page: 2, ..Default::default() }).unwrap();
        assert_eq!((r.patterns.len(), r.total, r.page, r.pages), (12, 24, 2, 2));
        assert_eq!(r.patterns[0].name, "Test Blanket 13");
        assert!(!r.patterns[0].free && r.patterns[1].free && r.patterns[2].photo.is_none());
        assert_eq!(r.patterns[0].web_page(), "https://www.ravelry.com/patterns/library/test-blanket-13");
        assert!(log.lock().unwrap()[0].starts_with("/patterns/search.json?craft=crochet&query=no%C3%ABl%20%26%20x%3D1%20overlay&pa=mosaic&pc=blanket&availability=free%2Bravelry&sort=recently-popular&page=2&page_size=48|Basic "));
        picture(r.patterns[0].photo.as_ref().unwrap()).unwrap();
        assert!(log.lock().unwrap()[1].ends_with('|'), "the key must not travel with photo requests");
    }

    #[test]
    fn details_cope_with_missing_and_mixed_fields() {
        let (c, _) = client();
        let d = c.details(7).unwrap();
        assert_eq!(d.photos.len(), 2);
        assert_eq!(d.listing.designer, "Designer 1");
        assert!(d.facts.contains(&("Price", "6.5 USD".into())) && d.facts.contains(&("Rating", "4.8 of 5 from 8 people".into())) && d.facts.contains(&("Yarn needed", "1200 yards".into())), "{:?}", d.facts);
        assert_eq!(d.notes, "About\n\nA bold design. See my site for help.");
        assert_eq!(d.get.as_deref(), Some("https://www.ravelry.com/dl/test"));
        assert_eq!(plain_notes("a](b) [c](d"), "a [c](d");
        assert_eq!(listing(&serde_json::json!({"id": 3, "permalink": "../x?y", "first_photo": {"small_url": "javascript:1"}})).unwrap(), Listing { id: 3, name: "Untitled".into(), permalink: "xy".into(), ..Default::default() });
    }

    #[test]
    fn a_wrong_key_is_explained_and_never_printed() {
        let (mut c, _) = client();
        c.key.password = "nope".into();
        assert!(c.search(&Query::default()).unwrap_err().contains("did not accept"));
        assert!(!format!("{:?}", c.key).contains("nope"));
        assert!(fetch("http://example.com/", Some(&c.key), 10).unwrap_err().contains("not secure"));
    }

    #[test]
    fn only_fresh_pdfs_are_offered() {
        let dir = std::env::temp_dir().join(format!("mosaica-dl-{}", crate::pattern::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.pdf"), "x").unwrap();
        std::fs::write(dir.join("b.txt"), "x").unwrap();
        let hour = Duration::from_secs(3600);
        assert_eq!(new_pdf(&dir, SystemTime::now() - hour), Some(dir.join("a.pdf")));
        assert_eq!(new_pdf(&dir, SystemTime::now() + hour), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Talks to the real site, so it only runs when asked: `cargo test real_ravelry -- --ignored`.
    /// `RAVELRY_PHOTO` can name a photo to load as well.
    #[test]
    #[ignore]
    fn real_ravelry_refuses_a_made_up_key() {
        let c = Client::new(Key { user: "read-none".into(), password: "none".into() });
        let e = c.search(&Query::default()).unwrap_err();
        assert!(e.contains("did not accept"), "{e}");
        if let Ok(u) = std::env::var("RAVELRY_PHOTO") {
            let i = picture(&u).unwrap();
            println!("photo {} x {}", i.width(), i.height());
        }
    }
}
