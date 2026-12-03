//! Events (Laravel `Event`). Named events with JSON payloads + listeners.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

pub type Listener = Arc<dyn Fn(&serde_json::Value) + Send + Sync + 'static>;

#[derive(Default)]
pub struct EventDispatcher {
    listeners: RwLock<HashMap<String, Vec<Listener>>>,
}

impl EventDispatcher {
    pub fn new() -> Self {
        EventDispatcher::default()
    }

    /// Register a listener for an event name.
    pub fn listen<F>(&self, name: &str, listener: F)
    where
        F: Fn(&serde_json::Value) + Send + Sync + 'static,
    {
        let mut map = self.listeners.write().unwrap();
        map.entry(name.to_string())
            .or_default()
            .push(Arc::new(listener));
    }

    /// Dispatch an event by name with a JSON payload; returns number of listeners invoked.
    pub fn dispatch(&self, name: &str, payload: &serde_json::Value) -> usize {
        let listeners = {
            let map = self.listeners.read().unwrap();
            map.get(name).cloned().unwrap_or_default()
        };
        let n = listeners.len();
        for l in listeners {
            l(payload);
        }
        n
    }

    /// Dispatch any serializable event; name derived from type or provided.
    pub fn dispatch_event<E: serde::Serialize>(&self, name: &str, event: &E) -> usize {
        let payload = serde_json::to_value(event).unwrap_or(serde_json::Value::Null);
        self.dispatch(name, &payload)
    }

    pub fn forget(&self, name: &str) {
        self.listeners.write().unwrap().remove(name);
    }

    pub fn has_listeners(&self, name: &str) -> bool {
        self.listeners.read().unwrap().contains_key(name)
    }
}

/// Trait for strongly-typed events.
pub trait Event: serde::Serialize + Send + Sync {
    fn name(&self) -> &str {
        std::any::type_name::<Self>()
    }
}
