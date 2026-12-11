//! Offline storage: %APPDATA%\StickyFrog\notes.json (metadata) +
//! %APPDATA%\StickyFrog\notes\<id>.rtf (content). Writes are atomic (tmp + rename).
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct NoteMeta {
    pub id: u64,
    pub slug: String,
    #[serde(default)]
    pub color: usize,
    #[serde(default)]
    pub topmost: bool,
    #[serde(default)]
    pub open: bool,
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    #[serde(default)]
    pub w: i32,
    #[serde(default)]
    pub h: i32,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub updated: u64,
}

fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize, Default)]
pub struct Index {
    #[serde(default)]
    pub next_id: u64,
    #[serde(default)]
    pub notes: Vec<NoteMeta>,
    /// Old names -> id, so links created before a rename keep working.
    #[serde(default)]
    pub aliases: BTreeMap<String, u64>,
    /// Use the Direct2D RichEdit (colour emoji). Set to false if there are rendering issues.
    #[serde(default = "default_true")]
    pub d2d: bool,
}

pub struct Store {
    dir: PathBuf,
    pub index: Index,
}

fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}

/// Normalises a name into a slug: lowercase, spaces -> '-', only letters/digits/'-'/'_'.
pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in s.trim().chars().flat_map(|c| c.to_lowercase()) {
        if ch.is_alphanumeric() || ch == '_' {
            out.push(ch);
            dash = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '.' || ch == '/')
            && !out.is_empty()
            && !dash
        {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out.chars().take(60).collect()
}

impl Store {
    pub fn load() -> Store {
        let base = std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        let dir = base.join("StickyFrog");
        // Migrate data from the previous version (when the app was called Sticky Rust).
        let old = base.join("StickyRust");
        if !dir.exists() && old.exists() {
            let _ = fs::rename(&old, &dir);
        }
        let _ = fs::create_dir_all(dir.join("notes"));
        let index = fs::read(dir.join("notes.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Index>(&b).ok())
            .unwrap_or_else(|| Index {
                d2d: true,
                ..Default::default()
            });
        let mut s = Store { dir, index };
        let max = s.index.notes.iter().map(|n| n.id).max().unwrap_or(0);
        if s.index.next_id <= max {
            s.index.next_id = max + 1;
        }
        if s.index.next_id == 0 {
            s.index.next_id = 1;
        }
        s
    }

    pub fn save_index(&self) {
        if let Ok(json) = serde_json::to_vec_pretty(&self.index) {
            let _ = write_atomic(&self.dir.join("notes.json"), &json);
        }
    }

    fn content_path(&self, id: u64) -> PathBuf {
        self.dir.join("notes").join(format!("{id}.rtf"))
    }

    pub fn load_content(&self, id: u64) -> Option<Vec<u8>> {
        fs::read(self.content_path(id))
            .ok()
            .filter(|b| !b.is_empty())
    }

    pub fn save_content(&mut self, id: u64, data: &[u8]) {
        let _ = write_atomic(&self.content_path(id), data);
        if let Some(m) = self.meta_mut(id) {
            m.updated = crate::util::now_secs();
        }
    }

    pub fn meta(&self, id: u64) -> Option<&NoteMeta> {
        self.index.notes.iter().find(|n| n.id == id)
    }

    pub fn meta_mut(&mut self, id: u64) -> Option<&mut NoteMeta> {
        self.index.notes.iter_mut().find(|n| n.id == id)
    }

    /// Looks up the current slug first; if not found, an old name (alias).
    pub fn find_by_slug(&self, slug: &str) -> Option<u64> {
        let s = slugify(slug);
        self.index
            .notes
            .iter()
            .find(|n| n.slug == s)
            .map(|n| n.id)
            .or_else(|| {
                self.index
                    .aliases
                    .get(&s)
                    .copied()
                    .filter(|id| self.meta(*id).is_some())
            })
    }

    fn slug_taken(&self, slug: &str, except: u64) -> bool {
        self.index
            .notes
            .iter()
            .any(|n| n.id != except && n.slug == slug)
    }

    pub fn unique_slug(&self, base: &str, except: u64) -> String {
        let base = if base.is_empty() {
            "nota".to_string()
        } else {
            base.to_string()
        };
        if !self.slug_taken(&base, except) {
            return base;
        }
        (2..)
            .map(|i| format!("{base}-{i}"))
            .find(|s| !self.slug_taken(s, except))
            .unwrap()
    }

    pub fn create(&mut self, slug: Option<&str>, x: i32, y: i32, w: i32, h: i32) -> u64 {
        let id = self.index.next_id;
        self.index.next_id += 1;
        let wanted = slug
            .map(slugify)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("nota-{id}"));
        let slug = self.unique_slug(&wanted, id);
        self.index.aliases.remove(&slug);
        let now = crate::util::now_secs();
        self.index.notes.push(NoteMeta {
            id,
            slug,
            color: 0,
            topmost: false,
            open: false,
            x,
            y,
            w,
            h,
            created: now,
            updated: now,
        });
        self.save_index();
        id
    }

    /// Renames a note. Returns the final slug (normalised and unique).
    pub fn rename(&mut self, id: u64, name: &str) -> Option<String> {
        let wanted = slugify(name);
        if wanted.is_empty() {
            return None;
        }
        let new = self.unique_slug(&wanted, id);
        let old = self.meta(id)?.slug.clone();
        if old == new {
            return Some(new);
        }
        self.index.aliases.insert(old, id);
        self.index.aliases.remove(&new);
        self.meta_mut(id)?.slug = new.clone();
        self.save_index();
        Some(new)
    }

    pub fn delete(&mut self, id: u64) {
        self.index.notes.retain(|n| n.id != id);
        self.index.aliases.retain(|_, v| *v != id);
        let _ = fs::remove_file(self.content_path(id));
        self.save_index();
    }

    /// Notes sorted from most to least recently updated.
    pub fn by_recent(&self) -> Vec<(u64, String)> {
        let mut v: Vec<&NoteMeta> = self.index.notes.iter().collect();
        v.sort_by_key(|n| std::cmp::Reverse(n.updated));
        v.into_iter().map(|n| (n.id, n.slug.clone())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::slugify;

    #[test]
    fn slugs() {
        assert_eq!(slugify("  Lista de Compras "), "lista-de-compras");
        assert_eq!(slugify("Ideias / Projeto X!"), "ideias-projeto-x");
        assert_eq!(slugify("Coração--ação"), "coração-ação");
        assert_eq!(slugify("---"), "");
    }
}
