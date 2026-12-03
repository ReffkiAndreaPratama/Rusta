//! Configuration + `.env` loading (Laravel `config`, `env()`).

use std::collections::HashMap;
use std::sync::RwLock;

#[derive(Default)]
pub struct Config {
    inner: RwLock<HashMap<String, String>>,
}

impl Config {
    pub fn new() -> Self {
        Config::default()
    }

    /// Load a `.env` file into the config (does not override existing keys set in process env).
    pub fn load_env_file(&self, path: &str) -> std::io::Result<()> {
        let content = std::fs::read_to_string(path)?;
        for (k, v) in parse_env(&content) {
            // Process env wins; then existing config; then file.
            if std::env::var(&k).is_err() {
                let mut inner = self.inner.write().unwrap();
                inner.entry(k).or_insert(v);
            }
        }
        Ok(())
    }

    /// Get a value: process env first, then loaded config.
    pub fn get(&self, key: &str) -> Option<String> {
        if let Ok(v) = std::env::var(key) {
            return Some(v);
        }
        let inner = self.inner.read().unwrap();
        inner.get(key).cloned()
    }

    pub fn get_or(&self, key: &str, default: &str) -> String {
        self.get(key).unwrap_or_else(|| default.to_string())
    }

    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        match self.get(key).as_deref() {
            Some("true") | Some("1") | Some("yes") | Some("on") | Some("TRUE") => true,
            Some("false") | Some("0") | Some("no") | Some("off") | Some("FALSE") => false,
            Some(_) => default,
            None => default,
        }
    }

    pub fn get_int(&self, key: &str, default: i64) -> i64 {
        self.get(key)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    pub fn set(&self, key: &str, value: &str) {
        let mut inner = self.inner.write().unwrap();
        inner.insert(key.to_string(), value.to_string());
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn all(&self) -> HashMap<String, String> {
        self.inner.read().unwrap().clone()
    }
}

/// `env(key, default)` helper reading process env.
pub fn env(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

/// Parse `.env` file contents into key/value pairs.
pub fn parse_env(content: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let eq = match line.find('=') {
            Some(i) => i,
            None => continue,
        };
        let key = line[..eq].trim().to_string();
        let mut value = line[eq + 1..].trim().to_string();

        // Strip inline comments for unquoted values.
        if !value.starts_with('"') && !value.starts_with('\'') {
            if let Some(c) = value.find(" #") {
                value = value[..c].trim().to_string();
            }
        }

        // Unquote.
        if value.len() >= 2 {
            let bytes = value.as_bytes();
            if (bytes[0] == b'"' && bytes[value.len() - 1] == b'"')
                || (bytes[0] == b'\'' && bytes[value.len() - 1] == b'\'')
            {
                value = value[1..value.len() - 1].to_string();
            }
        }

        // Expand \n in double-quoted... keep simple: unescape \n and \t.
        value = value.replace("\\n", "\n").replace("\\t", "\t");

        out.push((key, value));
    }
    out
}
