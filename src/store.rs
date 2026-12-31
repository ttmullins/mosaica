//! Files on disk. One JSON file per pattern and project inside a folder the user chooses, so any
//! file-sync service can carry the studio between computers.
use crate::pattern::{Pattern, Source, new_id, now};
use crate::project::Project;
use crate::written::Terms;
use crate::yarn::YarnWeight;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Look {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub look: Look,
    pub left_handed: bool,
    pub terms: Terms,
    pub metric: bool,
    pub weight: YarnWeight,
    /// Scroll wheel, ring remotes and arrow keys move through stitches while following.
    pub ring: bool,
    /// Ring and keys move one stitch at a time instead of one group.
    pub ring_single: bool,
    pub timer: bool,
    pub idle_minutes: u32,
    pub data_dir: Option<PathBuf>,
    /// Pattern catalogs: web addresses or folders.
    pub sources: Vec<String>,
    /// Look for new catalog patterns when the app opens.
    pub check_sources: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            look: Look::System,
            left_handed: false,
            terms: Terms::Us,
            metric: false,
            weight: YarnWeight::Medium,
            ring: false,
            ring_single: false,
            timer: true,
            idle_minutes: 5,
            data_dir: None,
            sources: vec![],
            check_sources: true,
        }
    }
}

pub fn default_data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("MOSAICA_DIR") {
        return d.into();
    }
    directories::UserDirs::new()
        .and_then(|u| u.document_dir().map(|d| d.join("Mosaica")))
        .unwrap_or_else(|| PathBuf::from("Mosaica"))
}

pub fn settings_path() -> PathBuf {
    if let Some(d) = std::env::var_os("MOSAICA_DIR") {
        return PathBuf::from(d).join("settings.json");
    }
    directories::ProjectDirs::from("", "", "Mosaica")
        .map_or_else(|| PathBuf::from("mosaica-settings.json"), |d| d.config_dir().join("settings.json"))
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| e.to_string())
}

/// Write to a neighbour then rename, so a crash never leaves half a file.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let go = || -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
        std::fs::rename(&tmp, path)
    };
    go().map_err(|e| format!("Could not save {}: {e}", path.display()))
}

pub struct Store {
    pub root: PathBuf,
    pub patterns: Vec<Pattern>,
    /// Patterns that came from catalogs, or were dropped into the `library` folder by hand.
    pub catalog: Vec<Pattern>,
    pub projects: Vec<Project>,
    pub favourites: BTreeSet<String>,
    /// Files that could not be read. They are left untouched.
    pub unreadable: Vec<String>,
    seen: HashMap<PathBuf, SystemTime>,
}

fn stamp(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Pattern and project files in a folder. A catalog's own list is not one of them.
fn files(dir: &Path) -> Vec<PathBuf> {
    let Ok(d) = std::fs::read_dir(dir) else { return vec![] };
    d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json") && p.file_name().is_some_and(|n| n != crate::catalog::INDEX)).collect()
}

/// File names come from ids inside synced files, so keep them to safe characters.
pub fn safe(id: &str) -> String {
    let s: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(80).collect();
    if s.is_empty() { "unnamed".into() } else { s }
}

impl Store {
    pub fn open(root: PathBuf) -> Self {
        let mut s = Self { root, patterns: vec![], catalog: vec![], projects: vec![], favourites: BTreeSet::new(), unreadable: vec![], seen: HashMap::new() };
        s.reload();
        s
    }

    fn path(&self, folder: &str, id: &str) -> PathBuf {
        self.root.join(folder).join(format!("{}.json", safe(id)))
    }
    pub fn project_path(&self, id: &str) -> PathBuf {
        self.path("projects", id)
    }

    fn load_folder<T: DeserializeOwned>(&mut self, folder: &str, ok: impl Fn(&T) -> bool) -> Vec<T> {
        let mut out = vec![];
        for path in files(&self.root.join(folder)) {
            let time = stamp(&path);
            match read_json::<T>(&path) {
                Ok(v) if ok(&v) => out.push(v),
                Ok(_) => self.unreadable.push(format!("{}: not a valid chart", path.display())),
                Err(e) => self.unreadable.push(format!("{}: {e}", path.display())),
            }
            if let Some(t) = time {
                self.seen.insert(path, t);
            }
        }
        out
    }

    /// The `library` folder and the folders directly inside it.
    fn library_folders(&self) -> Vec<String> {
        let mut out = vec!["library".to_string()];
        if let Ok(d) = std::fs::read_dir(self.root.join("library")) {
            out.extend(d.flatten().filter(|e| e.path().is_dir()).map(|e| format!("library/{}", e.file_name().to_string_lossy())));
        }
        out
    }

    pub fn reload(&mut self) {
        self.unreadable.clear();
        self.seen.clear();
        self.patterns = self.load_folder("patterns", Pattern::sane);
        self.projects = self.load_folder("projects", |p: &Project| p.pattern.sane());
        self.patterns.iter_mut().for_each(|p| {
            p.repair();
        });
        self.projects.iter_mut().for_each(Project::normalise);
        self.catalog.clear();
        for f in self.library_folders() {
            let from = f.replace(['/', '\\'], "-");
            for mut p in self.load_folder(&f, Pattern::sane) {
                p.repair();
                p.id = format!("{from}-{}", safe(&p.id));
                p.source = Source::Catalog;
                self.catalog.push(p);
            }
        }
        self.favourites = read_json(&self.root.join("favorites.json")).unwrap_or_default();
    }

    /// Has another program (or computer) changed anything since we last read or wrote?
    pub fn changed_outside(&self) -> bool {
        let mut count = 0;
        for f in ["patterns".to_string(), "projects".to_string()].into_iter().chain(self.library_folders()) {
            for p in files(&self.root.join(f)) {
                count += 1;
                if self.seen.get(&p) != stamp(&p).as_ref() {
                    return true;
                }
            }
        }
        count != self.seen.len()
    }

    pub fn save_pattern(&mut self, p: Pattern) -> Result<(), String> {
        let path = self.path("patterns", &p.id);
        write_json(&path, &p)?;
        self.note(path);
        match self.patterns.iter_mut().find(|q| q.id == p.id) {
            Some(q) => *q = p,
            None => self.patterns.push(p),
        }
        Ok(())
    }

    /// Save a project by id. If the file changed on another computer since we read it, that
    /// version is kept as a separate project and its name returned.
    pub fn save_project(&mut self, id: &str) -> Result<Option<String>, String> {
        let path = self.path("projects", id);
        let mut copy_name = None;
        if let (Some(known), Some(disk)) = (self.seen.get(&path), stamp(&path))
            && *known != disk
            && let Ok(mut other) = read_json::<Project>(&path)
        {
            other.normalise();
            other.id = new_id();
            other.name = format!("{} (other computer)", other.name);
            let to = self.path("projects", &other.id);
            write_json(&to, &other)?;
            self.note(to);
            copy_name = Some(other.name.clone());
            self.projects.push(other);
        }
        let Some(p) = self.projects.iter_mut().find(|p| p.id == id) else { return Ok(None) };
        p.updated = now();
        write_json(&path, p)?;
        self.note(path);
        Ok(copy_name)
    }

    fn note(&mut self, path: PathBuf) {
        if let Some(t) = stamp(&path) {
            self.seen.insert(path, t);
        }
    }

    fn trash(&mut self, folder: &str, id: &str) -> Result<(), String> {
        let from = self.path(folder, id);
        let to = self.root.join("trash").join(format!("{folder}-{}.json", safe(id)));
        std::fs::create_dir_all(self.root.join("trash")).map_err(|e| e.to_string())?;
        std::fs::rename(&from, to).map_err(|e| format!("Could not move it to the trash folder: {e}"))?;
        self.seen.remove(&from);
        Ok(())
    }
    pub fn delete_pattern(&mut self, id: &str) -> Result<(), String> {
        self.trash("patterns", id)?;
        self.patterns.retain(|p| p.id != id);
        Ok(())
    }
    pub fn delete_project(&mut self, id: &str) -> Result<(), String> {
        self.trash("projects", id)?;
        self.projects.retain(|p| p.id != id);
        Ok(())
    }

    pub fn toggle_favourite(&mut self, key: &str) -> Result<(), String> {
        if !self.favourites.remove(key) {
            self.favourites.insert(key.into());
        }
        write_json(&self.root.join("favorites.json"), &self.favourites)
    }

    /// Copy a photo into the studio, shrunk to a sensible size. Returns its file name.
    pub fn add_photo(&self, from: &Path) -> Result<String, String> {
        let img = crate::convert::load(from)?;
        let dir = self.root.join("photos");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let name = format!("{}.jpg", new_id());
        image::DynamicImage::ImageRgba8(img).to_rgb8().save(dir.join(&name)).map_err(|e| format!("Could not save the photo: {e}"))?;
        Ok(name)
    }
    /// Path of a stored photo; anything that is not a bare file name is refused.
    pub fn photo(&self, name: &str) -> Option<PathBuf> {
        (Path::new(name).file_name() == Some(name.as_ref())).then(|| self.root.join("photos").join(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::Kind;

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("mosaica-test-{}", new_id()))
    }
    fn sample() -> Project {
        Project::new(crate::library::design("chevron").pattern(Kind::Square))
    }

    #[test]
    fn saves_and_reopens() {
        let root = temp();
        let mut s = Store::open(root.clone());
        let mut j = sample();
        j.count(5);
        let id = j.id.clone();
        s.projects.push(j);
        s.save_project(&id).unwrap();
        s.save_pattern(crate::library::generate(4, Kind::Square)).unwrap();
        s.toggle_favourite("chevron").unwrap();
        assert!(!s.changed_outside());
        let t = Store::open(root.clone());
        assert_eq!(t.projects, s.projects);
        assert_eq!(t.patterns, s.patterns);
        assert!(t.favourites.contains("chevron"));
        s.delete_project(&id).unwrap();
        assert!(root.join("trash").read_dir().unwrap().count() == 1);
        assert!(Store::open(root.clone()).projects.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn edits_from_two_computers_are_both_kept() {
        let root = temp();
        let mut a = Store::open(root.clone());
        let j = sample();
        let id = j.id.clone();
        a.projects.push(j);
        a.save_project(&id).unwrap();
        let mut b = Store::open(root.clone());
        std::thread::sleep(std::time::Duration::from_millis(30));
        b.projects[0].count(9);
        b.save_project(&id).unwrap();
        assert!(a.changed_outside());
        a.projects[0].count(2);
        assert!(a.save_project(&id).unwrap().unwrap().contains("other computer"));
        let mut kept: Vec<_> = Store::open(root.clone()).projects.iter().map(|p| p.stitch).collect();
        kept.sort();
        assert_eq!(kept, [2, 9]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn broken_files_are_reported_and_kept() {
        let root = temp();
        std::fs::create_dir_all(root.join("projects")).unwrap();
        std::fs::write(root.join("projects/bad.json"), "{oops").unwrap();
        let s = Store::open(root.clone());
        assert_eq!(s.unreadable.len(), 1);
        assert!(root.join("projects/bad.json").exists());
        assert!(s.photo("../secret.jpg").is_none());
        std::fs::remove_dir_all(root).unwrap();
    }
}
