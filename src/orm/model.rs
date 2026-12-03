//! Eloquent-style `Model` trait.

use serde::Serialize;

use super::{db, QueryBuilder, Row};

fn now_ts() -> String {
    chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// An Eloquent-style model.
///
/// ```ignore
/// #[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
/// struct User { id: Option<i64>, name: String, email: String,
///   created_at: Option<String>, updated_at: Option<String> }
/// impl rusta::orm::Model for User {
///   fn table_name() -> &'static str { "users" }
///   fn id(&self) -> Option<String> { self.id.map(|i| i.to_string()) }
///   fn set_id(&mut self, id: &str) { self.id = id.parse().ok(); }
/// }
/// ```
pub trait Model: Sized + Send + Sync + Serialize + serde::de::DeserializeOwned + Clone {
    /// Table name.
    fn table_name() -> &'static str;
    /// Primary key column. Default `id`.
    fn primary_key() -> &'static str {
        "id"
    }
    /// Get primary key value as string.
    fn id(&self) -> Option<String>;
    /// Set primary key.
    fn set_id(&mut self, id: &str);

    /// Whether `created_at`/`updated_at` are managed. Default true.
    fn timestamps() -> bool {
        true
    }

    /// Convert from a DB row.
    fn from_row(row: Row) -> Option<Self> {
        serde_json::from_value(serde_json::Value::Object(row)).ok()
    }

    /// Convert to a DB row.
    fn to_row(&self) -> Row {
        match serde_json::to_value(self) {
            Ok(serde_json::Value::Object(map)) => map,
            _ => Row::new(),
        }
    }

    /// Whether this model uses soft deletes (`deleted_at`). Default false.
    fn soft_deletes() -> bool {
        false
    }

    /// Start a query (excludes soft-deleted by default).
    fn query() -> QueryBuilder {
        let q = crate::orm::table(Self::table_name());
        if Self::soft_deletes() {
            q.where_null("deleted_at")
        } else {
            q
        }
    }

    /// Query including soft-deleted rows.
    fn with_trashed() -> QueryBuilder {
        crate::orm::table(Self::table_name())
    }

    /// Query only soft-deleted rows.
    fn only_trashed() -> QueryBuilder {
        crate::orm::table(Self::table_name()).where_not_null("deleted_at")
    }

    fn all() -> Vec<Self> {
        Self::query()
            .get()
            .into_iter()
            .filter_map(Self::from_row)
            .collect()
    }

    fn find(id: impl Into<serde_json::Value>) -> Option<Self> {
        Self::query()
            .where_eq(Self::primary_key(), id.into())
            .first()
            .and_then(Self::from_row)
    }

    fn find_or_fail(id: impl Into<serde_json::Value>) -> Result<Self, String> {
        Self::find(id).ok_or_else(|| "model not found".to_string())
    }

    fn first() -> Option<Self> {
        Self::query().first().and_then(Self::from_row)
    }

    fn where_eq(col: &str, value: impl Into<serde_json::Value>) -> Vec<Self> {
        Self::query()
            .where_eq(col, value)
            .get()
            .into_iter()
            .filter_map(Self::from_row)
            .collect()
    }

    fn count() -> usize {
        Self::query().count()
    }

    /// Insert a new model from a row; returns the created model.
    fn create(row: Row) -> Option<Self> {
        let db = db();
        let mut row = row;
        if Self::timestamps() {
            let now = now_ts();
            row.entry("created_at".to_string())
                .or_insert_with(|| serde_json::Value::from(now.clone()));
            row.insert("updated_at".to_string(), serde_json::Value::from(now));
        }
        let id = db.insert(Self::table_name(), row);
        // reload
        let reload = Self::query()
            .where_eq(Self::primary_key(), id.clone())
            .first();
        reload.and_then(Self::from_row)
    }

    /// Persist (insert or update). Returns success.
    fn save(&mut self) -> bool {
        let db = db();
        let mut row = self.to_row();
        // drop null id
        if row
            .get(Self::primary_key())
            .map(|v| v.is_null())
            .unwrap_or(true)
        {
            row.remove(Self::primary_key());
        }
        if Self::timestamps() {
            let now = now_ts();
            row.insert("updated_at".into(), now.clone().into());
            if row.get("created_at").map(|v| v.is_null()).unwrap_or(true) {
                row.insert("created_at".into(), now.into());
            }
        }

        match self.id() {
            Some(id) => {
                // match id as number or string
                let id_val: serde_json::Value =
                    serde_json::from_str(&id).unwrap_or_else(|_| id.clone().into());
                // prefer original numeric
                let id_num = id
                    .parse::<i64>()
                    .map(serde_json::Value::from)
                    .unwrap_or_else(|_| id.clone().into());
                let key_val = if id_val.is_number() { id_val } else { id_num };
                db.update_where(Self::table_name(), Self::primary_key(), &key_val, row);
                true
            }
            None => {
                let id = db.insert(Self::table_name(), row);
                let id_str = match &id {
                    serde_json::Value::Number(n) => n.to_string(),
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                self.set_id(&id_str);
                true
            }
        }
    }

    /// Delete this model. Returns success. Uses soft delete if `soft_deletes()`.
    fn delete(&self) -> bool {
        match self.id() {
            Some(id) => {
                let id_val: serde_json::Value = id
                    .parse::<i64>()
                    .map(serde_json::Value::from)
                    .unwrap_or_else(|_| id.clone().into());
                if Self::soft_deletes() {
                    let ts = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
                    let mut changes = Row::new();
                    changes.insert("deleted_at".into(), ts.into());
                    db().update_where(Self::table_name(), Self::primary_key(), &id_val, changes) > 0
                } else {
                    db().delete_where(Self::table_name(), Self::primary_key(), &id_val) > 0
                }
            }
            None => false,
        }
    }

    /// Permanently delete (bypass soft delete).
    fn force_delete(&self) -> bool {
        match self.id() {
            Some(id) => {
                let id_val: serde_json::Value = id
                    .parse::<i64>()
                    .map(serde_json::Value::from)
                    .unwrap_or_else(|_| id.clone().into());
                db().delete_where(Self::table_name(), Self::primary_key(), &id_val) > 0
            }
            None => false,
        }
    }

    /// Restore a soft-deleted model.
    fn restore(&self) -> bool {
        match self.id() {
            Some(id) => {
                let id_val: serde_json::Value = id
                    .parse::<i64>()
                    .map(serde_json::Value::from)
                    .unwrap_or_else(|_| id.clone().into());
                let mut changes = Row::new();
                changes.insert("deleted_at".into(), serde_json::Value::Null);
                db().update_where(Self::table_name(), Self::primary_key(), &id_val, changes) > 0
            }
            None => false,
        }
    }

    /// Delete by id.
    fn destroy(id: impl Into<serde_json::Value>) -> bool {
        db().delete_where(Self::table_name(), Self::primary_key(), &id.into()) > 0
    }

    /// Reload from DB.
    fn refresh(&mut self) -> bool {
        match self.id() {
            Some(id) => {
                if let Some(fresh) = Self::find(id) {
                    *self = fresh;
                    true
                } else {
                    false
                }
            }
            None => false,
        }
    }
}

// keep `db` referenced
#[allow(dead_code)]
fn _db_ref() -> std::sync::Arc<super::Database> {
    db()
}
