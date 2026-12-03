//! API resources (Laravel `JsonResource`, `ResourceCollection`).

use serde_json::Value;

/// Transform a model/value into JSON output.
pub trait JsonResource {
    fn to_json(&self) -> Value;
}

/// Wrap a resource with `data` key.
pub fn to_response<T: JsonResource>(r: &T) -> crate::http::Response {
    let v = r.to_json();
    crate::http::Response::json(&serde_json::json!({ "data": v }))
}

/// A collection of resources.
pub struct ResourceCollection<T: JsonResource> {
    pub items: Vec<T>,
    pub meta: Option<Value>,
}

impl<T: JsonResource> ResourceCollection<T> {
    pub fn new(items: Vec<T>) -> Self {
        ResourceCollection { items, meta: None }
    }
    pub fn meta(mut self, meta: Value) -> Self {
        self.meta = Some(meta);
        self
    }

    pub fn to_json(&self) -> Value {
        let data: Vec<Value> = self.items.iter().map(|i| i.to_json()).collect();
        match &self.meta {
            Some(m) => serde_json::json!({ "data": data, "meta": m }),
            None => serde_json::json!({ "data": data }),
        }
    }

    pub fn into_response(self) -> crate::http::Response {
        crate::http::Response::json(&self.to_json())
    }
}

/// Wrap a serializable value as a resource passthrough.
pub struct AnonymousResource(pub Value);
impl JsonResource for AnonymousResource {
    fn to_json(&self) -> Value {
        self.0.clone()
    }
}

/// Build a `data`-wrapped response from a raw JSON value.
pub fn data_response(v: Value) -> crate::http::Response {
    crate::http::Response::json(&serde_json::json!({ "data": v }))
}
