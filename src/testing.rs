//! Testing helpers (Laravel `Feature::test`, `assertSee`, ...).

use std::sync::Arc;

use crate::app::App;
use crate::http::{Method, Request, Response};

pub struct TestCase {
    pub app: Arc<App>,
}

impl TestCase {
    pub fn new(app: Arc<App>) -> Self {
        TestCase { app }
    }

    pub fn get(&self, path: &str) -> TestResponse {
        self.request(Method::Get, path, Vec::new(), &[])
    }

    pub fn post(&self, path: &str, body: &[u8]) -> TestResponse {
        self.request(
            Method::Post,
            path,
            body.to_vec(),
            &[("content-type", "application/x-www-form-urlencoded")],
        )
    }

    pub fn post_json(&self, path: &str, json: &serde_json::Value) -> TestResponse {
        self.request(
            Method::Post,
            path,
            json.to_string().into_bytes(),
            &[("content-type", "application/json")],
        )
    }

    pub fn put_json(&self, path: &str, json: &serde_json::Value) -> TestResponse {
        self.request(
            Method::Put,
            path,
            json.to_string().into_bytes(),
            &[("content-type", "application/json")],
        )
    }

    pub fn delete(&self, path: &str) -> TestResponse {
        self.request(Method::Delete, path, Vec::new(), &[])
    }

    pub fn request(
        &self,
        method: Method,
        path: &str,
        body: Vec<u8>,
        headers: &[(&str, &str)],
    ) -> TestResponse {
        let mut req = Request::new(method, path);
        req.body = body;
        for (k, v) in headers {
            req.headers.set((*k).to_string(), (*v).to_string());
        }
        let resp = self.app.handle_request(req);
        TestResponse { response: resp }
    }
}

pub struct TestResponse {
    pub response: Response,
}

impl TestResponse {
    pub fn status(&self) -> u16 {
        self.response.status
    }
    pub fn body(&self) -> String {
        self.response.body_string()
    }

    pub fn assert_ok(&self) -> &Self {
        assert!(
            (200..300).contains(&self.response.status),
            "expected 2xx, got {} body={}",
            self.response.status,
            self.body()
        );
        self
    }

    pub fn assert_status(&self, status: u16) -> &Self {
        assert_eq!(self.response.status, status, "body={}", self.body());
        self
    }

    pub fn assert_see(&self, needle: &str) -> &Self {
        assert!(
            self.body().contains(needle),
            "body does not contain {needle:?}: {}",
            self.body()
        );
        self
    }

    pub fn assert_dont_see(&self, needle: &str) -> &Self {
        assert!(
            !self.body().contains(needle),
            "body should not contain {needle:?}"
        );
        self
    }

    pub fn assert_json(&self, key: &str, value: &serde_json::Value) -> &Self {
        let v: serde_json::Value = serde_json::from_str(&self.body()).expect("not json");
        let got = v.get(key).cloned().unwrap_or(serde_json::Value::Null);
        assert_eq!(&got, value, "json key {key} mismatch; body={}", self.body());
        self
    }

    pub fn assert_header(&self, key: &str, value: &str) -> &Self {
        assert_eq!(self.response.headers.get(key), Some(value), "header {key}");
        self
    }

    pub fn assert_redirect(&self, location: &str) -> &Self {
        assert!(
            (300..400).contains(&self.response.status),
            "expected redirect, got {}",
            self.response.status
        );
        assert_eq!(self.response.headers.get("location"), Some(location));
        self
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body()).unwrap_or(serde_json::Value::Null)
    }
}
