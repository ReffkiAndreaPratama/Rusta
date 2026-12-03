//! Session store (Laravel `Session`). In-memory + optional file persistence.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::RwLock;

pub const SESSION_COOKIE: &str = "rusta_session";

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Session {
    pub id: String,
    pub data: HashMap<String, serde_json::Value>,
}

pub struct SessionStore {
    inner: RwLock<HashMap<String, Session>>,
    path: Option<PathBuf>,
}

impl Default for SessionStore {
    fn default() -> Self {
        SessionStore {
            inner: RwLock::new(HashMap::new()),
            path: None,
        }
    }
}

pub fn new_session_id() -> String {
    crate::hashing::random_token(32)
}

impl SessionStore {
    pub fn memory() -> Self {
        SessionStore::default()
    }

    pub fn file(dir: impl Into<PathBuf>) -> Self {
        let path = dir.into();
        let _ = std::fs::create_dir_all(&path);
        SessionStore {
            inner: RwLock::new(HashMap::new()),
            path: Some(path),
        }
    }

    fn file_path(&self, id: &str) -> Option<PathBuf> {
        self.path.as_ref().map(|d| d.join(format!("{id}.json")))
    }

    /// Ensure a session exists; return its data map.
    pub fn touch(&self, id: &str) {
        let mut inner = self.inner.write().unwrap();
        if !inner.contains_key(id) {
            // try load from disk
            if let Some(p) = self.file_path(id) {
                if let Ok(content) = std::fs::read_to_string(&p) {
                    if let Ok(sess) = serde_json::from_str::<Session>(&content) {
                        inner.insert(id.to_string(), sess);
                        return;
                    }
                }
            }
            inner.insert(
                id.to_string(),
                Session {
                    id: id.to_string(),
                    data: HashMap::new(),
                },
            );
        }
    }

    fn persist(&self, id: &str) {
        if let Some(p) = self.file_path(id) {
            let inner = self.inner.read().unwrap();
            if let Some(sess) = inner.get(id) {
                let _ = std::fs::write(p, serde_json::to_string(sess).unwrap_or_default());
            }
        }
    }

    /// All string key/value pairs for a session (strings only).
    pub fn get_all(&self, id: &str) -> HashMap<String, String> {
        self.touch(id);
        let inner = self.inner.read().unwrap();
        let mut out = HashMap::new();
        if let Some(sess) = inner.get(id) {
            for (k, v) in &sess.data {
                if let serde_json::Value::String(s) = v {
                    out.insert(k.clone(), s.clone());
                }
            }
        }
        out
    }

    /// Convenience `get(session_id, key)`. Provided as `get_value`.
    pub fn get_value(&self, id: &str, key: &str) -> Option<String> {
        self.touch(id);
        let inner = self.inner.read().unwrap();
        inner.get(id)?.data.get(key).and_then(|v| match v {
            serde_json::Value::String(s) => Some(s.clone()),
            other => Some(other.to_string()),
        })
    }

    // Note: middleware calls app.sessions.get(&sid, key) in some places; provide overload name `get`.
    pub fn get_key(&self, id: &str, key: &str) -> Option<String> {
        self.get_value(id, key)
    }

    pub fn get_json(&self, id: &str, key: &str) -> Option<serde_json::Value> {
        self.touch(id);
        let inner = self.inner.read().unwrap();
        inner.get(id)?.data.get(key).cloned()
    }

    pub fn put(&self, id: &str, key: &str, value: impl Into<serde_json::Value>) {
        self.touch(id);
        {
            let mut inner = self.inner.write().unwrap();
            if let Some(sess) = inner.get_mut(id) {
                sess.data.insert(key.to_string(), value.into());
            }
        }
        self.persist(id);
    }

    pub fn forget(&self, id: &str, key: &str) {
        let mut inner = self.inner.write().unwrap();
        if let Some(sess) = inner.get_mut(id) {
            sess.data.remove(key);
        }
        drop(inner);
        self.persist(id);
    }

    pub fn flush(&self, id: &str) {
        self.inner.write().unwrap().remove(id);
        if let Some(p) = self.file_path(id) {
            let _ = std::fs::remove_file(p);
        }
    }

    /// Regenerate id, preserving data.
    pub fn regenerate(&self, old_id: &str) -> String {
        let new_id = new_session_id();
        let mut inner = self.inner.write().unwrap();
        if let Some(mut sess) = inner.remove(old_id) {
            sess.id = new_id.clone();
            inner.insert(new_id.clone(), sess);
        }
        drop(inner);
        self.persist(&new_id);
        new_id
    }
}
