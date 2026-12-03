//! Cache (Laravel `Cache`). In-memory + optional file persistence.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::RwLock;

#[derive(Clone)]
struct Entry {
    value: String,
    expires_at: Option<u64>, // epoch seconds
}

#[derive(Default)]
pub struct Cache {
    inner: RwLock<HashMap<String, Entry>>,
    path: Option<PathBuf>,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Cache {
    pub fn memory() -> Self {
        Cache::default()
    }

    /// File-backed cache directory.
    pub fn file(dir: impl Into<PathBuf>) -> Self {
        let path = dir.into();
        let _ = std::fs::create_dir_all(&path);
        let cache = Cache {
            inner: RwLock::new(HashMap::new()),
            path: Some(path),
        };
        cache.load();
        cache
    }

    fn load(&self) {
        if let Some(dir) = &self.path {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    if let Ok(content) = std::fs::read_to_string(e.path()) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) {
                            let key = e.file_name().to_string_lossy().to_string();
                            let value = v
                                .get("value")
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string();
                            let expires_at = v.get("expires_at").and_then(|x| x.as_u64());
                            self.inner
                                .write()
                                .unwrap()
                                .insert(key, Entry { value, expires_at });
                        }
                    }
                }
            }
        }
    }

    fn persist(&self, key: &str, entry: &Entry) {
        if let Some(dir) = &self.path {
            let safe: String = key
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let p = dir.join(safe);
            let body = serde_json::json!({"value": entry.value, "expires_at": entry.expires_at});
            let _ = std::fs::write(p, body.to_string());
        }
    }

    fn remove_persisted(&self, key: &str) {
        if let Some(dir) = &self.path {
            let safe: String = key
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let _ = std::fs::remove_file(dir.join(safe));
        }
    }

    fn expired(entry: &Entry) -> bool {
        match entry.expires_at {
            Some(t) => now_secs() >= t,
            None => false,
        }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        let mut inner = self.inner.write().unwrap();
        if let Some(entry) = inner.get(key).cloned() {
            if Self::expired(&entry) {
                inner.remove(key);
                drop(inner);
                self.remove_persisted(key);
                return None;
            }
            return Some(entry.value);
        }
        None
    }

    pub fn get_or(&self, key: &str, default: &str) -> String {
        self.get(key).unwrap_or_else(|| default.to_string())
    }

    /// Store a value with TTL in seconds. `ttl_seconds = 0` means forever.
    pub fn put(&self, key: &str, value: &str, ttl_seconds: u64) {
        let expires_at = if ttl_seconds == 0 {
            None
        } else {
            Some(now_secs() + ttl_seconds)
        };
        let entry = Entry {
            value: value.to_string(),
            expires_at,
        };
        self.inner
            .write()
            .unwrap()
            .insert(key.to_string(), entry.clone());
        self.persist(key, &entry);
    }

    /// Store forever.
    pub fn forever(&self, key: &str, value: &str) {
        self.put(key, value, 0);
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn forget(&self, key: &str) {
        self.inner.write().unwrap().remove(key);
        self.remove_persisted(key);
    }

    pub fn flush(&self) {
        self.inner.write().unwrap().clear();
        if let Some(dir) = &self.path {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }

    /// Get-and-set if absent, computing via `f`, caching for `ttl_seconds`.
    pub fn remember<F: FnOnce() -> String>(&self, key: &str, ttl_seconds: u64, f: F) -> String {
        if let Some(v) = self.get(key) {
            return v;
        }
        let v = f();
        self.put(key, &v, ttl_seconds);
        v
    }

    /// Atomically increment a numeric value.
    pub fn increment(&self, key: &str, amount: u64) -> u64 {
        let mut inner = self.inner.write().unwrap();
        let cur = inner
            .get(key)
            .and_then(|e| e.value.parse::<u64>().ok())
            .unwrap_or(0);
        let next = cur + amount;
        let expires_at = inner.get(key).and_then(|e| e.expires_at);
        let entry = Entry {
            value: next.to_string(),
            expires_at,
        };
        inner.insert(key.to_string(), entry.clone());
        self.persist(key, &entry);
        next
    }

    pub fn decrement(&self, key: &str, amount: u64) -> u64 {
        let mut inner = self.inner.write().unwrap();
        let cur = inner
            .get(key)
            .and_then(|e| e.value.parse::<u64>().ok())
            .unwrap_or(0);
        let next = cur.saturating_sub(amount);
        let expires_at = inner.get(key).and_then(|e| e.expires_at);
        let entry = Entry {
            value: next.to_string(),
            expires_at,
        };
        inner.insert(key.to_string(), entry.clone());
        self.persist(key, &entry);
        next
    }
}
