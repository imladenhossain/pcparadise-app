//! Files on the phone, inside the app's own private folder (other apps can't read it).
//! In the browser preview used for testing: the browser's local storage.
use serde::{Serialize, de::DeserializeOwned};

#[derive(Clone, Debug)]
pub struct Store {
    #[cfg(not(target_arch = "wasm32"))]
    dir: std::path::PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
impl Store {
    pub fn new(dir: impl Into<std::path::PathBuf>) -> Store {
        let dir = dir.into();
        let _ = std::fs::create_dir_all(&dir);
        Store { dir }
    }
    /// The app's private folder on Android, e.g. /data/user/0/com.pcparadisebd.app/files/shop
    #[cfg(target_os = "android")]
    pub fn on_phone() -> Store {
        let package = std::fs::read_to_string("/proc/self/cmdline").unwrap_or_default();
        let package = package.trim_matches('\0').split([':', '\0']).next().unwrap_or_default().to_string();
        // Each person on a shared phone has their own folder: Android user = uid / 100000.
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let uid = status.lines().find_map(|l| l.strip_prefix("Uid:")).and_then(|l| l.split_whitespace().next()?.parse::<u32>().ok()).unwrap_or(0);
        Store::new(format!("/data/user/{}/{package}/files/shop", uid / 100_000))
    }
    #[cfg(not(target_os = "android"))]
    pub fn on_phone() -> Store {
        Store::new(std::env::temp_dir().join("pc-paradise-app"))
    }
    fn file(&self, key: &str) -> std::path::PathBuf {
        let name: String = key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
        // Long addresses with filters: shorten, and keep them apart with a hash of the full key.
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        key.hash(&mut h);
        self.dir.join(format!("{}-{:016x}.json", name.chars().take(60).collect::<String>(), h.finish()))
    }
    fn read(&self, key: &str) -> Option<String> {
        std::fs::read_to_string(self.file(key)).ok()
    }
    /// Written next to the old file first, then swapped: a full phone or a crash never leaves half a file.
    fn write(&self, key: &str, text: &str) {
        let file = self.file(key);
        let new = file.with_extension("new");
        if std::fs::write(&new, text).is_ok() {
            let _ = std::fs::rename(&new, &file);
        }
    }
    pub fn remove(&self, key: &str) {
        let _ = std::fs::remove_file(self.file(key));
    }
}

#[cfg(target_arch = "wasm32")]
impl Store {
    pub fn on_phone() -> Store {
        Store {}
    }
    fn local() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }
    fn read(&self, key: &str) -> Option<String> {
        Self::local()?.get_item(&format!("app.{key}")).ok()?
    }
    fn write(&self, key: &str, text: &str) {
        if let Some(s) = Self::local() {
            let _ = s.set_item(&format!("app.{key}"), text);
        }
    }
    pub fn remove(&self, key: &str) {
        if let Some(s) = Self::local() {
            let _ = s.remove_item(&format!("app.{key}"));
        }
    }
}

impl Store {
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        serde_json::from_str(&self.read(key)?).ok()
    }
    pub fn set<T: Serialize>(&self, key: &str, value: &T) {
        if let Ok(text) = serde_json::to_string(value) {
            self.write(key, &text);
        }
    }
}
