//! Eloquent-style ORM (Laravel `Model`, query builder, migrations).
//!
//! Storage is a built-in JSON document store (`JsonDatabase`) with an
//! in-memory driver; querying/filtering is performed in Rust so no external
//! database server is required. Schema/migration APIs mirror Laravel.

pub mod migration;
pub mod model;
pub mod relations;
pub mod schema;

pub use migration::{Migration, Migrator};
pub use model::Model;
pub use relations::{belongs_to, belongs_to_many, has_many, has_one};
pub use schema::{Blueprint, Column, Schema};

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};

/// A single database record.
pub type Row = serde_json::Map<String, serde_json::Value>;

/// Concrete database connection.
pub struct Database {
    tables: RwLock<BTreeMap<String, Vec<Row>>>,
    path: Option<PathBuf>,
}

impl Database {
    /// In-memory database.
    pub fn memory() -> Arc<Self> {
        Arc::new(Database {
            tables: RwLock::new(BTreeMap::new()),
            path: None,
        })
    }

    /// JSON-file-backed database.
    pub fn json_file(path: impl Into<PathBuf>) -> Arc<Self> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let db = Database {
            tables: RwLock::new(BTreeMap::new()),
            path: Some(path),
        };
        db.load();
        Arc::new(db)
    }

    fn load(&self) {
        if let Some(p) = &self.path {
            if let Ok(content) = std::fs::read_to_string(p) {
                if let Ok(map) = serde_json::from_str::<BTreeMap<String, Vec<Row>>>(&content) {
                    *self.tables.write().unwrap() = map;
                }
            }
        }
    }

    fn persist(&self) {
        if let Some(p) = &self.path {
            let inner = self.tables.read().unwrap();
            if let Ok(s) = serde_json::to_string_pretty(&*inner) {
                let _ = std::fs::write(p, s);
            }
        }
    }

    // ---- table ops ----

    pub fn has_table(&self, name: &str) -> bool {
        self.tables.read().unwrap().contains_key(name)
    }

    pub fn create_table(&self, name: &str) {
        self.tables
            .write()
            .unwrap()
            .entry(name.to_string())
            .or_default();
        self.persist();
    }

    pub fn drop_table(&self, name: &str) {
        self.tables.write().unwrap().remove(name);
        self.persist();
    }

    pub fn truncate(&self, name: &str) {
        if let Some(t) = self.tables.write().unwrap().get_mut(name) {
            t.clear();
        }
        self.persist();
    }

    pub fn tables(&self) -> Vec<String> {
        self.tables.read().unwrap().keys().cloned().collect()
    }

    pub fn table_rows(&self, name: &str) -> Vec<Row> {
        self.tables
            .read()
            .unwrap()
            .get(name)
            .cloned()
            .unwrap_or_default()
    }

    pub fn count(&self, name: &str) -> usize {
        self.tables
            .read()
            .unwrap()
            .get(name)
            .map(|t| t.len())
            .unwrap_or(0)
    }

    // ---- row ops ----

    /// Insert a row; returns assigned id (numeric auto-increment if absent).
    pub fn insert(&self, table: &str, mut row: Row) -> serde_json::Value {
        let mut tables = self.tables.write().unwrap();
        let entries = tables.entry(table.to_string()).or_default();
        let id = if row.get("id").map(|v| v.is_null()).unwrap_or(true) {
            let next = next_id(entries);
            row.insert("id".to_string(), serde_json::Value::from(next));
            serde_json::Value::from(next)
        } else {
            row.get("id").cloned().unwrap_or(serde_json::Value::Null)
        };
        entries.push(row);
        drop(tables);
        self.persist();
        id
    }

    /// Update rows matching `key == value` with `changes`. Returns rows affected.
    pub fn update_where(
        &self,
        table: &str,
        key: &str,
        value: &serde_json::Value,
        changes: Row,
    ) -> usize {
        let mut tables = self.tables.write().unwrap();
        let mut count = 0;
        if let Some(entries) = tables.get_mut(table) {
            for row in entries.iter_mut() {
                if value_eq(row.get(key), value) {
                    for (k, v) in &changes {
                        row.insert(k.clone(), v.clone());
                    }
                    count += 1;
                }
            }
        }
        drop(tables);
        if count > 0 {
            self.persist();
        }
        count
    }

    /// Delete rows matching `key == value`. Returns rows affected.
    pub fn delete_where(&self, table: &str, key: &str, value: &serde_json::Value) -> usize {
        let mut tables = self.tables.write().unwrap();
        let mut count = 0;
        if let Some(entries) = tables.get_mut(table) {
            let before = entries.len();
            entries.retain(|row| !value_eq(row.get(key), value));
            count = before - entries.len();
        }
        drop(tables);
        if count > 0 {
            self.persist();
        }
        count
    }

    /// Replace entire table contents.
    pub fn set_table(&self, table: &str, rows: Vec<Row>) {
        self.tables.write().unwrap().insert(table.to_string(), rows);
        self.persist();
    }

    /// Start a query builder for `table`.
    pub fn table_query(self: &Arc<Self>, name: &str) -> QueryBuilder {
        QueryBuilder::new_owned(self.clone(), name)
    }
}

fn next_id(entries: &[Row]) -> i64 {
    entries
        .iter()
        .filter_map(|r| r.get("id").and_then(|v| v.as_i64()))
        .max()
        .map(|m| m + 1)
        .unwrap_or(1)
}

/// Value equality (number-insensitive).
pub fn value_eq(a: Option<&serde_json::Value>, b: &serde_json::Value) -> bool {
    match (a, b) {
        (None, serde_json::Value::Null) => true,
        (None, _) => false,
        (Some(x), y) => values_equal(x, y),
    }
}

pub fn values_equal(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    if a == b {
        return true;
    }
    // number-insensitive compare
    match (a, b) {
        (serde_json::Value::Number(x), serde_json::Value::Number(y)) => x.as_f64() == y.as_f64(),
        (serde_json::Value::Number(x), serde_json::Value::String(s))
        | (serde_json::Value::String(s), serde_json::Value::Number(x)) => {
            s.parse::<f64>().ok() == x.as_f64()
        }
        (serde_json::Value::String(x), serde_json::Value::String(y)) => x == y,
        _ => false,
    }
}

// ---------- Global DB ----------

static DB: OnceLock<std::sync::RwLock<Option<Arc<Database>>>> = OnceLock::new();

fn db_lock() -> &'static std::sync::RwLock<Option<Arc<Database>>> {
    DB.get_or_init(|| std::sync::RwLock::new(None))
}

/// Set the global database (called by `App`).
pub fn set_global_db(db: Arc<Database>) {
    *db_lock().write().unwrap() = Some(db);
}

/// Global database handle.
pub fn db() -> Arc<Database> {
    db_lock()
        .read()
        .unwrap()
        .clone()
        .unwrap_or_else(Database::memory)
}

/// Start a query on `table` using the global DB.
pub fn table(name: &str) -> QueryBuilder {
    QueryBuilder::new_owned(db(), name)
}

// ---------- Query builder ----------

#[derive(Clone, Debug)]
pub enum Order {
    Asc,
    Desc,
}

#[derive(Clone, Debug)]
pub enum Where {
    Eq(String, serde_json::Value),
    NotEq(String, serde_json::Value),
    Gt(String, serde_json::Value),
    Gte(String, serde_json::Value),
    Lt(String, serde_json::Value),
    Lte(String, serde_json::Value),
    Like(String, String),
    NotLike(String, String),
    In(String, Vec<serde_json::Value>),
    NotIn(String, Vec<serde_json::Value>),
    Null(String),
    NotNull(String),
    Between(String, serde_json::Value, serde_json::Value),
    Or(Vec<Where>),
}

pub struct QueryBuilder {
    db: Arc<Database>,
    table: String,
    wheres: Vec<Where>,
    order: Vec<(String, Order)>,
    limit: Option<usize>,
    offset: usize,
    columns: Vec<String>,
    distinct: bool,
}

impl QueryBuilder {
    pub fn new_owned(db: Arc<Database>, table: &str) -> Self {
        QueryBuilder {
            db,
            table: table.to_string(),
            wheres: Vec::new(),
            order: Vec::new(),
            limit: None,
            offset: 0,
            columns: Vec::new(),
            distinct: false,
        }
    }

    pub fn where_eq(mut self, col: &str, value: impl Into<serde_json::Value>) -> Self {
        self.wheres.push(Where::Eq(col.to_string(), value.into()));
        self
    }

    /// `where(col, value)`.
    pub fn filter(self, col: &str, value: impl Into<serde_json::Value>) -> Self {
        self.where_eq(col, value)
    }

    pub fn where_ne(mut self, col: &str, value: impl Into<serde_json::Value>) -> Self {
        self.wheres
            .push(Where::NotEq(col.to_string(), value.into()));
        self
    }

    pub fn where_gt(mut self, col: &str, value: impl Into<serde_json::Value>) -> Self {
        self.wheres.push(Where::Gt(col.to_string(), value.into()));
        self
    }

    pub fn where_gte(mut self, col: &str, value: impl Into<serde_json::Value>) -> Self {
        self.wheres.push(Where::Gte(col.to_string(), value.into()));
        self
    }

    pub fn where_lt(mut self, col: &str, value: impl Into<serde_json::Value>) -> Self {
        self.wheres.push(Where::Lt(col.to_string(), value.into()));
        self
    }

    pub fn where_lte(mut self, col: &str, value: impl Into<serde_json::Value>) -> Self {
        self.wheres.push(Where::Lte(col.to_string(), value.into()));
        self
    }

    pub fn where_like(mut self, col: &str, pattern: &str) -> Self {
        self.wheres
            .push(Where::Like(col.to_string(), pattern.to_string()));
        self
    }

    pub fn where_in(mut self, col: &str, values: Vec<impl Into<serde_json::Value>>) -> Self {
        self.wheres.push(Where::In(
            col.to_string(),
            values.into_iter().map(Into::into).collect(),
        ));
        self
    }

    pub fn where_not_in(mut self, col: &str, values: Vec<impl Into<serde_json::Value>>) -> Self {
        self.wheres.push(Where::NotIn(
            col.to_string(),
            values.into_iter().map(Into::into).collect(),
        ));
        self
    }

    pub fn where_null(mut self, col: &str) -> Self {
        self.wheres.push(Where::Null(col.to_string()));
        self
    }

    pub fn where_not_null(mut self, col: &str) -> Self {
        self.wheres.push(Where::NotNull(col.to_string()));
        self
    }

    pub fn where_between(
        mut self,
        col: &str,
        lo: impl Into<serde_json::Value>,
        hi: impl Into<serde_json::Value>,
    ) -> Self {
        self.wheres
            .push(Where::Between(col.to_string(), lo.into(), hi.into()));
        self
    }

    pub fn or_where(mut self, col: &str, value: impl Into<serde_json::Value>) -> Self {
        self.wheres
            .push(Where::Or(vec![Where::Eq(col.to_string(), value.into())]));
        self
    }

    pub fn order_by(mut self, col: &str, order: Order) -> Self {
        self.order.push((col.to_string(), order));
        self
    }

    pub fn order_by_asc(self, col: &str) -> Self {
        self.order_by(col, Order::Asc)
    }
    pub fn order_by_desc(self, col: &str) -> Self {
        self.order_by(col, Order::Desc)
    }
    pub fn latest(self, col: &str) -> Self {
        self.order_by(col, Order::Desc)
    }
    pub fn oldest(self, col: &str) -> Self {
        self.order_by(col, Order::Asc)
    }

    pub fn limit(mut self, n: usize) -> Self {
        self.limit = Some(n);
        self
    }
    pub fn take(self, n: usize) -> Self {
        self.limit(n)
    }
    pub fn offset(mut self, n: usize) -> Self {
        self.offset = n;
        self
    }
    pub fn skip(self, n: usize) -> Self {
        self.offset(n)
    }

    pub fn select(mut self, cols: &[&str]) -> Self {
        self.columns = cols.iter().map(|s| s.to_string()).collect();
        self
    }

    pub fn distinct(mut self) -> Self {
        self.distinct = true;
        self
    }

    fn apply(&self) -> Vec<Row> {
        let mut rows = self.db.table_rows(&self.table);
        rows.retain(|row| self.wheres.iter().all(|w| match_where(row, w)));

        // ordering
        for (col, order) in self.order.iter().rev() {
            rows.sort_by(|a, b| {
                let av = a.get(col).cloned().unwrap_or(serde_json::Value::Null);
                let bv = b.get(col).cloned().unwrap_or(serde_json::Value::Null);
                let cmp = cmp_values(&av, &bv);
                match order {
                    Order::Asc => cmp,
                    Order::Desc => cmp.reverse(),
                }
            });
        }

        // distinct
        if self.distinct {
            let mut seen = Vec::new();
            rows.retain(|r| {
                let key = serde_json::to_string(r).unwrap_or_default();
                if seen.contains(&key) {
                    false
                } else {
                    seen.push(key);
                    true
                }
            });
        }

        // offset + limit
        let iter = rows.into_iter().skip(self.offset);
        let rows: Vec<Row> = match self.limit {
            Some(n) => iter.take(n).collect(),
            None => iter.collect(),
        };

        // column projection
        if !self.columns.is_empty() {
            rows.into_iter()
                .map(|r| {
                    let mut out = Row::new();
                    for c in &self.columns {
                        if let Some(v) = r.get(c) {
                            out.insert(c.clone(), v.clone());
                        }
                    }
                    out
                })
                .collect()
        } else {
            rows
        }
    }

    /// All matching rows.
    pub fn get(self) -> Vec<Row> {
        self.apply()
    }

    /// First matching row.
    pub fn first(self) -> Option<Row> {
        self.limit(1).apply().into_iter().next()
    }

    /// Find by primary key `id`.
    pub fn find(self, id: impl Into<serde_json::Value>) -> Option<Row> {
        self.where_eq("id", id).first()
    }

    pub fn count(self) -> usize {
        self.apply().len()
    }

    pub fn exists(self) -> bool {
        self.first().is_some()
    }

    pub fn is_empty(self) -> bool {
        !self.exists()
    }

    /// Pluck a single column into a vec.
    pub fn pluck(self, col: &str) -> Vec<serde_json::Value> {
        self.apply()
            .into_iter()
            .filter_map(|r| r.get(col).cloned())
            .collect()
    }

    /// Sum a numeric column.
    pub fn sum(self, col: &str) -> f64 {
        self.apply()
            .iter()
            .filter_map(|r| r.get(col).and_then(as_f64))
            .sum()
    }

    /// Average a numeric column.
    pub fn avg(self, col: &str) -> f64 {
        let vals: Vec<f64> = self
            .apply()
            .iter()
            .filter_map(|r| r.get(col).and_then(as_f64))
            .collect();
        if vals.is_empty() {
            0.0
        } else {
            vals.iter().sum::<f64>() / vals.len() as f64
        }
    }

    /// Min value of a column.
    pub fn min(self, col: &str) -> Option<serde_json::Value> {
        self.apply()
            .into_iter()
            .filter_map(|r| r.get(col).cloned())
            .min_by(|a, b| cmp_values(a, b))
    }

    /// Max value of a column.
    pub fn max(self, col: &str) -> Option<serde_json::Value> {
        self.apply()
            .into_iter()
            .filter_map(|r| r.get(col).cloned())
            .max_by(|a, b| cmp_values(a, b))
    }

    /// Insert a row into this table.
    pub fn insert_row(self, row: Row) -> serde_json::Value {
        self.db.insert(&self.table, row)
    }

    /// Update matching rows with `changes`.
    pub fn update(self, changes: Row) -> usize {
        // apply wheres by re-querying matching ids
        let matching = self.apply();
        let pk = "id";
        let mut count = 0;
        for row in matching {
            if let Some(id) = row.get(pk).cloned() {
                count += self.db.update_where(&self.table, pk, &id, changes.clone());
            }
        }
        count
    }

    /// Delete matching rows.
    pub fn delete(self) -> usize {
        let matching = self.apply();
        let mut count = 0;
        for row in matching {
            if let Some(id) = row.get("id").cloned() {
                count += self.db.delete_where(&self.table, "id", &id);
            }
        }
        count
    }

    /// Paginate. Returns (items, total, per_page, current_page, last_page).
    pub fn paginate(self, per_page: usize, page: usize) -> Paginator {
        let total = self.clone_count();
        let page = page.max(1);
        let items = {
            let q = self.offset((page - 1) * per_page).limit(per_page);
            q.apply()
        };
        Paginator {
            data: items,
            total,
            per_page,
            current_page: page,
            last_page: (total + per_page - 1) / per_page.max(1),
        }
    }

    fn clone_count(&self) -> usize {
        let mut rows = self.db.table_rows(&self.table);
        rows.retain(|row| self.wheres.iter().all(|w| match_where(row, w)));
        rows.len()
    }

    /// Generate SQL for inspection (`to_sql`). Not executed on the JSON store.
    pub fn to_sql(&self) -> String {
        let mut sql = format!(
            "SELECT {} FROM {}",
            if self.columns.is_empty() {
                "*".into()
            } else {
                self.columns.join(", ")
            },
            self.table
        );
        // (wheres omitted in generated SQL for brevity)
        if let Some(l) = self.limit {
            sql.push_str(&format!(" LIMIT {l}"));
        }
        if self.offset > 0 {
            sql.push_str(&format!(" OFFSET {}", self.offset));
        }
        sql
    }
}

/// Pagination result.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Paginator {
    pub data: Vec<Row>,
    pub total: usize,
    pub per_page: usize,
    pub current_page: usize,
    pub last_page: usize,
}

fn as_f64(v: &serde_json::Value) -> Option<f64> {
    match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn cmp_values(a: &serde_json::Value, b: &serde_json::Value) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    match (as_f64(a), as_f64(b)) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Equal),
        _ => {
            let sa = match a {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Null => String::new(),
                other => other.to_string(),
            };
            let sb = match b {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Null => String::new(),
                other => other.to_string(),
            };
            sa.cmp(&sb)
        }
    }
}

fn match_where(row: &Row, w: &Where) -> bool {
    match w {
        Where::Eq(col, val) => value_eq(row.get(col), val),
        Where::NotEq(col, val) => !value_eq(row.get(col), val),
        Where::Gt(col, val) => {
            cmp_values(row.get(col).unwrap_or(&serde_json::Value::Null), val).is_gt()
        }
        Where::Gte(col, val) => {
            !cmp_values(row.get(col).unwrap_or(&serde_json::Value::Null), val).is_lt()
        }
        Where::Lt(col, val) => {
            cmp_values(row.get(col).unwrap_or(&serde_json::Value::Null), val).is_lt()
        }
        Where::Lte(col, val) => {
            !cmp_values(row.get(col).unwrap_or(&serde_json::Value::Null), val).is_gt()
        }
        Where::Like(col, pat) => like_match(row.get(col), pat),
        Where::NotLike(col, pat) => !like_match(row.get(col), pat),
        Where::In(col, vals) => vals.iter().any(|v| value_eq(row.get(col), v)),
        Where::NotIn(col, vals) => !vals.iter().any(|v| value_eq(row.get(col), v)),
        Where::Null(col) => row.get(col).map(|v| v.is_null()).unwrap_or(true),
        Where::NotNull(col) => row.get(col).map(|v| !v.is_null()).unwrap_or(false),
        Where::Between(col, lo, hi) => {
            let v = row.get(col).unwrap_or(&serde_json::Value::Null);
            !cmp_values(v, lo).is_lt() && !cmp_values(v, hi).is_gt()
        }
        Where::Or(subs) => subs.iter().any(|s| match_where(row, s)),
    }
}

fn like_match(value: Option<&serde_json::Value>, pattern: &str) -> bool {
    let s = match value {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
        None => return false,
    };
    // SQL LIKE: % = any, _ = single. Case-insensitive.
    let s = s.to_lowercase();
    let p = pattern.to_lowercase();
    like_rec(s.as_bytes(), p.as_bytes())
}

fn like_rec(s: &[u8], p: &[u8]) -> bool {
    if p.is_empty() {
        return s.is_empty();
    }
    if p[0] == b'%' {
        // collapse consecutive %
        let mut i = 1;
        while i < p.len() && p[i] == b'%' {
            i += 1;
        }
        for skip in 0..=s.len() {
            if like_rec(&s[skip..], &p[i..]) {
                return true;
            }
        }
        return false;
    }
    if s.is_empty() {
        return false;
    }
    if p[0] == b'_' || p[0] == s[0] {
        return like_rec(&s[1..], &p[1..]);
    }
    false
}
