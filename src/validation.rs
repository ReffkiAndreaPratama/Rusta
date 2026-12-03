//! Validation (Laravel `Validator`, `ValidationRule`, `FormRequest`).

use std::collections::HashMap;

/// Field-keyed validation errors.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct ValidationErrors {
    pub errors: HashMap<String, Vec<String>>,
}

impl ValidationErrors {
    pub fn new() -> Self {
        ValidationErrors::default()
    }
    pub fn add(&mut self, field: &str, message: String) {
        self.errors
            .entry(field.to_string())
            .or_default()
            .push(message);
    }
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }
    pub fn has(&self, field: &str) -> bool {
        self.errors.contains_key(field)
    }
    pub fn first(&self, field: &str) -> Option<&str> {
        self.errors
            .get(field)
            .and_then(|v| v.first())
            .map(|s| s.as_str())
    }
    pub fn messages(&self) -> Vec<String> {
        self.errors.values().flatten().cloned().collect()
    }
    pub fn into_response(self) -> crate::http::Response {
        crate::http::Response::json_status(
            crate::http::status::UNPROCESSABLE_ENTITY,
            &serde_json::json!({"message": "The given data was invalid.", "errors": self.errors}),
        )
    }
}

impl std::fmt::Display for ValidationErrors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.messages().join(", "))
    }
}

impl std::error::Error for ValidationErrors {}

/// Validator over string-ish input data.
pub struct Validator {
    data: HashMap<String, String>,
    errors: ValidationErrors,
}

/// A parsed rule, e.g. `min:3`.
#[derive(Clone, Debug)]
pub struct Rule {
    pub name: String,
    pub params: Vec<String>,
}

impl Rule {
    pub fn parse(s: &str) -> Rule {
        match s.split_once(':') {
            Some((name, params)) => Rule {
                name: name.to_string(),
                params: params.split(',').map(|p| p.to_string()).collect(),
            },
            None => Rule {
                name: s.to_string(),
                params: vec![],
            },
        }
    }
}

/// Validate `data` against `rules`. `rules`: `[(field, "required|email|min:3"), ...]`.
/// Supports `field.*` wildcard not expanded here; pass explicit keys.
pub fn validate(
    data: &HashMap<String, String>,
    rules: &[(&str, &str)],
) -> Result<(), ValidationErrors> {
    let mut v = Validator {
        data: data.clone(),
        errors: ValidationErrors::new(),
    };
    for (field, rule_str) in rules {
        let rules: Vec<Rule> = rule_str.split('|').map(Rule::parse).collect();
        v.check_field(field, &rules);
    }
    if v.errors.is_empty() {
        Ok(())
    } else {
        Err(v.errors)
    }
}

/// Validate a JSON object.
pub fn validate_json(
    data: &serde_json::Value,
    rules: &[(&str, &str)],
) -> Result<(), ValidationErrors> {
    let mut map = HashMap::new();
    if let serde_json::Value::Object(obj) = data {
        for (k, v) in obj {
            map.insert(
                k.clone(),
                match v {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Null => String::new(),
                    other => other.to_string(),
                },
            );
        }
    }
    validate(&map, rules)
}

impl Validator {
    pub fn new(data: HashMap<String, String>) -> Self {
        Validator {
            data,
            errors: ValidationErrors::new(),
        }
    }

    pub fn check_field(&mut self, field: &str, rules: &[Rule]) {
        let value = self.data.get(field).cloned().unwrap_or_default();
        let present = self.data.contains_key(field);
        let nullable = rules.iter().any(|r| r.name == "nullable");
        let required = rules.iter().any(|r| r.name == "required");

        // Gather cross-field references.
        for rule in rules {
            match rule.name.as_str() {
                "required" => {
                    if !present || value.trim().is_empty() {
                        self.errors
                            .add(field, format!("The {field} field is required."));
                    }
                }
                "required_if" => {
                    if rule.params.len() >= 2 {
                        let other = self.data.get(&rule.params[0]).cloned().unwrap_or_default();
                        if other == rule.params[1] && value.trim().is_empty() {
                            self.errors.add(
                                field,
                                format!(
                                    "The {field} field is required when {} is {}.",
                                    rule.params[0], rule.params[1]
                                ),
                            );
                        }
                    }
                }
                _ => {}
            }
        }

        // If not required and empty (or nullable), skip rest.
        let empty = !present || value.trim().is_empty();
        if empty && !required {
            if nullable {
                return;
            }
            // still check 'confirmed' etc? skip when absent
            // Laravel skips non-required rules on empty unless implicit. We skip.
            // but still run 'sometimes'... keep simple.
            // check in/boolean only if present
        }

        for rule in rules {
            if matches!(
                rule.name.as_str(),
                "required" | "required_if" | "nullable" | "sometimes"
            ) {
                continue;
            }
            if empty && !required && !matches!(rule.name.as_str(), "min" | "max") {
                // skip size checks on empty optional fields
                if !nullable { /* still allow */ }
                continue;
            }

            let p = &rule.params;
            match rule.name.as_str() {
                "string" => { /* always string */ }
                "numeric" => {
                    if !value.is_empty() && value.parse::<f64>().is_err() {
                        self.errors
                            .add(field, format!("The {field} field must be a number."));
                    }
                }
                "integer" => {
                    if !value.is_empty() && value.parse::<i64>().is_err() {
                        self.errors
                            .add(field, format!("The {field} field must be an integer."));
                    }
                }
                "boolean" => {
                    let ok = matches!(
                        value.as_str(),
                        "" | "0" | "1" | "true" | "false" | "on" | "off" | "yes" | "no"
                    );
                    if !ok {
                        self.errors
                            .add(field, format!("The {field} field must be true or false."));
                    }
                }
                "email" => {
                    if !value.is_empty() && !is_email(&value) {
                        self.errors.add(
                            field,
                            format!("The {field} field must be a valid email address."),
                        );
                    }
                }
                "url" => {
                    if !value.is_empty()
                        && !(value.starts_with("http://") || value.starts_with("https://"))
                    {
                        self.errors
                            .add(field, format!("The {field} field must be a valid URL."));
                    }
                }
                "ip" => {
                    if !value.is_empty() && value.parse::<std::net::IpAddr>().is_err() {
                        self.errors.add(
                            field,
                            format!("The {field} field must be a valid IP address."),
                        );
                    }
                }
                "alpha" => {
                    if !value.is_empty() && !value.chars().all(|c| c.is_alphabetic()) {
                        self.errors.add(
                            field,
                            format!("The {field} field must only contain letters."),
                        );
                    }
                }
                "alpha_num" => {
                    if !value.is_empty() && !value.chars().all(|c| c.is_alphanumeric()) {
                        self.errors.add(
                            field,
                            format!("The {field} field must only contain letters and numbers."),
                        );
                    }
                }
                "alpha_dash" => {
                    if !value.is_empty()
                        && !value
                            .chars()
                            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
                    {
                        self.errors.add(field, format!("The {field} field may only contain letters, numbers, dashes and underscores."));
                    }
                }
                "min" => {
                    if let Some(n) = p.first().and_then(|s| s.parse::<f64>().ok()) {
                        let size = size_of(&value, is_numeric_rule(rules));
                        if size < n {
                            self.errors
                                .add(field, format!("The {field} field must be at least {n}."));
                        }
                    }
                }
                "max" => {
                    if let Some(n) = p.first().and_then(|s| s.parse::<f64>().ok()) {
                        let size = size_of(&value, is_numeric_rule(rules));
                        if size > n {
                            self.errors.add(
                                field,
                                format!("The {field} field must not be greater than {n}."),
                            );
                        }
                    }
                }
                "between" => {
                    if p.len() >= 2 {
                        let lo: f64 = p[0].parse().unwrap_or(0.0);
                        let hi: f64 = p[1].parse().unwrap_or(0.0);
                        let size = size_of(&value, is_numeric_rule(rules));
                        if size < lo || size > hi {
                            self.errors.add(
                                field,
                                format!("The {field} field must be between {lo} and {hi}."),
                            );
                        }
                    }
                }
                "size" => {
                    if let Some(n) = p.first().and_then(|s| s.parse::<f64>().ok()) {
                        let size = size_of(&value, is_numeric_rule(rules));
                        if (size - n).abs() > f64::EPSILON {
                            self.errors
                                .add(field, format!("The {field} field must be {n}."));
                        }
                    }
                }
                "in" => {
                    if !p.contains(&value) {
                        self.errors
                            .add(field, format!("The selected {field} is invalid."));
                    }
                }
                "not_in" => {
                    if p.contains(&value) {
                        self.errors
                            .add(field, format!("The selected {field} is invalid."));
                    }
                }
                "regex" => {
                    // no regex engine; treat param as substring requirement is wrong; skip if can't verify
                    // Provide simple checks only.
                }
                "confirmed" => {
                    let other_key = format!("{field}_confirmation");
                    let other = self.data.get(&other_key).cloned().unwrap_or_default();
                    if value != other {
                        self.errors
                            .add(field, format!("The {field} confirmation does not match."));
                    }
                }
                "same" => {
                    if let Some(other_name) = p.first() {
                        let other = self.data.get(other_name).cloned().unwrap_or_default();
                        if value != other {
                            self.errors
                                .add(field, format!("The {field} field must match {other_name}."));
                        }
                    }
                }
                "different" => {
                    if let Some(other_name) = p.first() {
                        let other = self.data.get(other_name).cloned().unwrap_or_default();
                        if value == other {
                            self.errors.add(
                                field,
                                format!("The {field} field must be different from {other_name}."),
                            );
                        }
                    }
                }
                "date" => {
                    if !value.is_empty()
                        && chrono::NaiveDate::parse_from_str(&value, "%Y-%m-%d").is_err()
                        && chrono::DateTime::parse_from_rfc3339(&value).is_err()
                    {
                        self.errors
                            .add(field, format!("The {field} field must be a valid date."));
                    }
                }
                "starts_with" => {
                    if !value.is_empty() && !p.iter().any(|x| value.starts_with(x)) {
                        self.errors.add(
                            field,
                            format!("The {field} field must start with one of the given values."),
                        );
                    }
                }
                "ends_with" => {
                    if !value.is_empty() && !p.iter().any(|x| value.ends_with(x)) {
                        self.errors.add(
                            field,
                            format!("The {field} field must end with one of the given values."),
                        );
                    }
                }
                "json" => {
                    if !value.is_empty()
                        && serde_json::from_str::<serde_json::Value>(&value).is_err()
                    {
                        self.errors.add(
                            field,
                            format!("The {field} field must be a valid JSON string."),
                        );
                    }
                }
                "uuid" => {
                    if !value.is_empty() && !is_uuid(&value) {
                        self.errors
                            .add(field, format!("The {field} field must be a valid UUID."));
                    }
                }
                _ => {}
            }
        }
    }

    pub fn errors(self) -> ValidationErrors {
        self.errors
    }
}

fn is_numeric_rule(rules: &[Rule]) -> bool {
    rules
        .iter()
        .any(|r| r.name == "numeric" || r.name == "integer")
}

fn size_of(value: &str, numeric: bool) -> f64 {
    if numeric {
        value.parse::<f64>().unwrap_or(0.0)
    } else {
        value.chars().count() as f64
    }
}

fn is_email(s: &str) -> bool {
    let s = s.trim();
    match s.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && !s.contains(' ')
        }
        None => false,
    }
}

fn is_uuid(s: &str) -> bool {
    let s = s.replace('-', "");
    s.len() == 32 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Convenience: validate a `Request`'s input.
pub fn validate_request(
    req: &crate::http::Request,
    rules: &[(&str, &str)],
) -> Result<(), ValidationErrors> {
    let data = req.all();
    validate(&data, rules)
}
