//! Pattern catalogs: a list (`index.json`) with one pattern file per design, kept on a website or
//! in a folder. Syncing copies them into the `library` folder, so patterns can be added without a
//! new version of the app and stay available offline.
use crate::pattern::{Pattern, now};
use crate::store::{read_json, safe, write_json};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const INDEX: &str = "index.json";
const FORMAT: u32 = 1;
const MAX_INDEX: u64 = 4 << 20;
const MAX_FILE: u64 = 24 << 20;
const MAX_ITEMS: usize = 5000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    /// Relative to the index.
    pub file: String,
    /// Raise this when a pattern changes and it will be fetched again.
    #[serde(default)]
    pub updated: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Index {
    pub format: u32,
    #[serde(default)]
    pub name: String,
    pub patterns: Vec<Item>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub name: String,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub total: usize,
    pub failed: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Place {
    /// Address of the index.
    Web(String),
    Folder(PathBuf),
}

/// Turn what someone typed into a place to read from. GitHub page addresses are understood.
fn place(source: &str) -> Result<Place, String> {
    let s = source.trim();
    let local = ["http://127.0.0.1", "http://localhost"].iter().any(|p| s.strip_prefix(p).is_some_and(|r| r.is_empty() || r.starts_with([':', '/'])));
    if s.starts_with("https://") || local {
        let mut url = s.split(['?', '#']).next().unwrap_or(s).trim_end_matches('/').to_string();
        if let Some(rest) = url.strip_prefix("https://github.com/") {
            let parts: Vec<&str> = rest.split('/').collect();
            url = match parts[..] {
                [owner, repo] => format!("https://raw.githubusercontent.com/{owner}/{}/HEAD", repo.trim_end_matches(".git")),
                [owner, repo, "tree" | "blob", ref branch @ ..] if !branch.is_empty() => format!("https://raw.githubusercontent.com/{owner}/{repo}/{}", branch.join("/")),
                _ => return Err("That GitHub address is not a repository or a folder in one.".into()),
            };
        }
        if !url.ends_with(".json") {
            url = format!("{url}/{INDEX}");
        }
        return Ok(Place::Web(url));
    }
    if s.starts_with("http://") {
        return Err("The address has to start with https://".into());
    }
    let dir = PathBuf::from(s);
    if !s.is_empty() && dir.is_dir() { Ok(Place::Folder(dir)) } else { Err("That is not a web address or a folder on this computer.".into()) }
}

pub fn check_source(source: &str) -> Result<(), String> {
    place(source).map(|_| ())
}

/// File names in a catalog come from someone else, so only plain relative paths are followed.
fn plain(file: &str) -> bool {
    !file.is_empty()
        && file.len() < 200
        && file.split('/').all(|p| !p.is_empty() && !p.starts_with('.') && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)))
}

fn download(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let r = ureq::get(url).config().timeout_global(Some(Duration::from_secs(30))).build().call();
    match r {
        Ok(r) => r.into_body().into_with_config().limit(limit).read_to_vec().map_err(|e| format!("The download stopped: {e}")),
        Err(ureq::Error::StatusCode(404)) => Err("Nothing was found at that address. A GitHub repository has to be public.".into()),
        Err(ureq::Error::StatusCode(c)) => Err(format!("The website refused the request (code {c}).")),
        Err(e) => Err(format!("Could not reach the website: {e}")),
    }
}

impl Place {
    fn fetch(&self, file: &str, limit: u64) -> Result<Vec<u8>, String> {
        match self {
            Place::Web(index) if file == INDEX => download(index, limit),
            Place::Web(index) => download(&format!("{}/{file}", index.rsplit_once('/').map_or("", |p| p.0)), limit),
            Place::Folder(d) => {
                let path = d.join(file);
                let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
                if size > limit {
                    return Err("The file is too large.".into());
                }
                std::fs::read(path).map_err(|e| e.to_string())
            }
        }
    }

    fn index(&self) -> Result<Index, String> {
        if let Place::Folder(d) = self
            && !d.join(INDEX).exists()
        {
            return listing(d);
        }
        let i: Index = serde_json::from_slice(&self.fetch(INDEX, MAX_INDEX)?).map_err(|e| format!("The catalog's list could not be read: {e}"))?;
        if i.format > FORMAT {
            return Err("This catalog needs a newer version of Mosaica.".into());
        }
        if i.patterns.len() > MAX_ITEMS {
            return Err(format!("This catalog lists more than {MAX_ITEMS} patterns."));
        }
        Ok(i)
    }
}

/// A folder of loose pattern files works as a catalog too.
fn listing(dir: &Path) -> Result<Index, String> {
    let mut patterns = vec![];
    for e in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let file = e.file_name().to_string_lossy().into_owned();
        if !file.to_lowercase().ends_with(".json") {
            continue;
        }
        let updated = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
        patterns.push(Item { id: format!("{}-{:x}", safe(&file), hash(&file) as u32), name: file.clone(), file, updated });
    }
    if patterns.is_empty() {
        return Err("There are no pattern files in that folder.".into());
    }
    Ok(Index { format: FORMAT, name: dir.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()), patterns })
}

/// Stable between versions and computers, unlike the standard hasher.
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Where a source's patterns are kept inside the studio folder.
pub fn cache_dir(root: &Path, source: &str) -> PathBuf {
    root.join("library").join(format!("{:016x}", hash(source.trim())))
}

/// Read a pattern file made by Mosaica and make sure it can be worked.
pub fn parse(bytes: &[u8]) -> Result<Pattern, String> {
    let mut p: Pattern = serde_json::from_slice(bytes).map_err(|e| format!("Not a Mosaica pattern: {e}"))?;
    if !p.sane() {
        return Err("The chart's size or gauge is out of range.".into());
    }
    p.repair();
    Ok(p)
}

/// Bring the local copy of a catalog up to date. Slow: run it off the interface thread.
/// Patterns that fail are skipped and tried again next time.
pub fn sync(source: &str, root: &Path) -> Result<Report, String> {
    let place = place(source)?;
    let index = place.index()?;
    let dir = cache_dir(root, source);
    let have = read_json::<Index>(&dir.join(INDEX)).map(|i| i.patterns).unwrap_or_default();
    let mut report = Report { name: index.name.clone(), ..Default::default() };
    let mut kept: Vec<Item> = vec![];
    let mut names = HashSet::new();
    for item in index.patterns {
        let to = dir.join(format!("{}.json", safe(&item.id)));
        // Two ids may only differ in characters a file name cannot hold.
        if !names.insert(to.clone()) {
            report.failed.push(format!("{}: listed twice", item.name));
            continue;
        }
        let old = have.iter().find(|h| h.id == item.id && to.exists());
        if old.is_some_and(|h| h.updated == item.updated && h.file == item.file) {
            kept.push(item);
            continue;
        }
        let got = if matches!(place, Place::Web(_)) && !plain(&item.file) { Err("its file name is not allowed".into()) } else { place.fetch(&item.file, MAX_FILE) };
        match got.and_then(|b| parse(&b)).and_then(|p| write_json(&to, &p)) {
            Ok(()) => {
                if old.is_some() { report.updated += 1 } else { report.added += 1 }
                kept.push(item);
            }
            Err(e) => {
                report.failed.push(format!("{}: {e}", item.name));
                // Keep an older copy, with its old date so it is fetched next time.
                kept.extend(old.cloned());
            }
        }
    }
    for h in &have {
        if !kept.iter().any(|k| k.id == h.id) && std::fs::remove_file(dir.join(format!("{}.json", safe(&h.id)))).is_ok() {
            report.removed += 1;
        }
    }
    report.total = kept.len();
    write_json(&dir.join(INDEX), &Index { patterns: kept, ..Index { format: FORMAT, name: index.name, patterns: vec![] } })?;
    Ok(report)
}

/// Forget a source and its local copies.
pub fn remove(source: &str, root: &Path) -> Result<(), String> {
    let dir = cache_dir(root, source);
    if dir.exists() { std::fs::remove_dir_all(&dir).map_err(|e| format!("Could not remove its patterns: {e}")) } else { Ok(()) }
}

/// Put a pattern into a catalog folder, ready to share. Publishing the same pattern again
/// replaces it.
pub fn publish(dir: &Path, p: &Pattern) -> Result<(), String> {
    let path = dir.join(INDEX);
    let mut index = if path.exists() {
        read_json::<Index>(&path).map_err(|e| format!("The folder's {INDEX} is not a pattern catalog, so nothing was changed: {e}"))?
    } else {
        Index { format: FORMAT, name: dir.file_name().map_or("Patterns".into(), |n| n.to_string_lossy().into_owned()), patterns: vec![] }
    };
    let mut p = p.clone();
    p.unique_names();
    let id = safe(&p.id);
    let file = format!("{id}.json");
    write_json(&dir.join(&file), &p)?;
    // Always later than the last one, even twice within a second.
    let last = index.patterns.iter().find(|i| i.id == id).map_or(0, |i| i.updated + 1);
    index.patterns.retain(|i| i.id != id);
    index.patterns.push(Item { id, name: p.name.clone(), file, updated: now().max(last) });
    write_json(&path, &index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::{Kind, new_id};
    use crate::store::Store;
    use std::io::{Read, Write};

    fn temp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("mosaica-catalog-{}", new_id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn pattern(seed: u64) -> Pattern {
        crate::library::generate(seed, Kind::Square)
    }

    /// Just enough of a web server to serve a folder.
    fn serve(dir: PathBuf) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut buf = [0; 4096];
                let n = s.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                let file = req.split(' ').nth(1).unwrap_or("/").trim_start_matches('/').to_string();
                let (code, body) = std::fs::read(dir.join(file)).map_or(("404 Not Found", vec![]), |b| ("200 OK", b));
                write!(s, "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                s.write_all(&body).unwrap();
            }
        });
        at
    }

    #[test]
    fn addresses() {
        let web = |s: &str| match place(s) {
            Ok(Place::Web(u)) => u,
            other => panic!("{s}: {other:?}"),
        };
        assert_eq!(web("https://example.com/p/"), "https://example.com/p/index.json");
        assert_eq!(web(" https://example.com/list.json "), "https://example.com/list.json");
        assert_eq!(web("https://github.com/a/b"), "https://raw.githubusercontent.com/a/b/HEAD/index.json");
        assert_eq!(web("https://github.com/a/b/tree/main/catalog"), "https://raw.githubusercontent.com/a/b/main/catalog/index.json");
        for bad in ["", "http://example.com", "http://localhost.evil.com/x", "ftp://x", "C:/no/such/folder"] {
            assert!(place(bad).is_err(), "{bad}");
        }
        assert!(plain("sub/a-1.json"));
        for bad in ["../a.json", "/a.json", "a//b", "https://x/a.json", "a\\b", ".git/x", "a b.json", "a%2e"] {
            assert!(!plain(bad), "{bad}");
        }
    }

    #[test]
    fn web_catalog_adds_updates_and_removes_without_a_rebuild() {
        let (site, root) = (temp(), temp());
        let (mut a, b) = (pattern(1), pattern(2));
        publish(&site, &a).unwrap();
        let url = serve(site.clone());
        let r = sync(&url, &root).unwrap();
        assert_eq!((r.added, r.updated, r.removed, r.total, r.failed.len()), (1, 0, 0, 1, 0));
        let s = Store::open(root.clone());
        assert_eq!(s.catalog.len(), 1);
        assert_eq!(s.catalog[0].rows, a.rows);
        assert!(!s.changed_outside());

        publish(&site, &b).unwrap();
        a.name = "Renamed".into();
        publish(&site, &a).unwrap();
        let r = sync(&url, &root).unwrap();
        assert_eq!((r.added, r.updated, r.total), (1, 1, 2));
        assert!(s.changed_outside());
        assert!(Store::open(root.clone()).catalog.iter().any(|p| p.name == "Renamed"));
        let r = sync(&url, &root).unwrap();
        assert_eq!((r.added, r.updated, r.removed), (0, 0, 0), "nothing is fetched twice");

        let mut i: Index = read_json(&site.join(INDEX)).unwrap();
        i.patterns.retain(|p| p.name == "Renamed");
        i.patterns.push(Item { id: "../../x".into(), name: "Sneaky".into(), file: "../secret.json".into(), updated: 1 });
        i.patterns.push(Item { id: "gone".into(), name: "Gone".into(), file: "gone.json".into(), updated: 1 });
        write_json(&site.join(INDEX), &i).unwrap();
        let r = sync(&url, &root).unwrap();
        assert_eq!((r.removed, r.total, r.failed.len()), (1, 1, 2));

        // A dead or broken site never costs you what you already have.
        std::fs::write(site.join(INDEX), "<html>").unwrap();
        assert!(sync(&url, &root).is_err());
        assert_eq!(Store::open(root.clone()).catalog.len(), 1);
        remove(&url, &root).unwrap();
        assert!(Store::open(root.clone()).catalog.is_empty());
        for d in [site, root] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn loose_files_in_a_folder_work_and_bad_charts_are_repaired_or_refused() {
        let (dir, root) = (temp(), temp());
        let mut p = pattern(3);
        p.rows[0].dc[4] = true;
        std::fs::write(dir.join("my chart (1).json"), serde_json::to_vec(&p).unwrap()).unwrap();
        p.width = 0;
        std::fs::write(dir.join("empty.json"), serde_json::to_vec(&p).unwrap()).unwrap();
        let r = sync(&dir.display().to_string(), &root).unwrap();
        assert_eq!((r.added, r.failed.len()), (1, 1));
        assert!(Store::open(root.clone()).catalog[0].problems().is_empty());
        for d in [dir, root] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }
}
