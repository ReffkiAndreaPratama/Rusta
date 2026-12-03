//! Relations (`has_one`, `has_many`, `belongs_to`, `belongs_to_many`).

use super::Model;

/// `has_many(Child, foreign_key)` on parent.
pub fn has_many<Parent: Model, Child: Model>(parent: &Parent, foreign_key: &str) -> Vec<Child> {
    let key = parent.id().unwrap_or_default();
    Child::query()
        .where_eq(foreign_key, key)
        .get()
        .into_iter()
        .filter_map(Child::from_row)
        .collect()
}

/// `has_one(Child, foreign_key)`.
pub fn has_one<Parent: Model, Child: Model>(parent: &Parent, foreign_key: &str) -> Option<Child> {
    has_many::<Parent, Child>(parent, foreign_key)
        .into_iter()
        .next()
}

/// `belongs_to(Parent, foreign_key)` on child.
pub fn belongs_to<Child: Model, Parent: Model>(child: &Child, foreign_key: &str) -> Option<Parent> {
    // read foreign key value from child row
    let row = child.to_row();
    let fk = row
        .get(foreign_key)
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    if fk.is_null() {
        return None;
    }
    let key_val = match &fk {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => return None,
    };
    Parent::find(key_val)
}

/// `belongs_to_many` via a pivot table.
pub fn belongs_to_many<Parent: Model, Child: Model>(
    parent: &Parent,
    pivot_table: &str,
    parent_key: &str,
    child_key: &str,
) -> Vec<Child> {
    let db = super::db();
    let parent_id = parent.id().unwrap_or_default();
    let pivot_rows = db.table_rows(pivot_table);
    let child_ids: Vec<serde_json::Value> = pivot_rows
        .into_iter()
        .filter(|r| {
            let v = r.get(parent_key);
            match v {
                Some(serde_json::Value::String(s)) => s == &parent_id,
                Some(serde_json::Value::Number(n)) => n.to_string() == parent_id,
                _ => false,
            }
        })
        .filter_map(|r| r.get(child_key).cloned())
        .collect();
    child_ids
        .into_iter()
        .filter_map(|id| {
            let s = match id {
                serde_json::Value::String(s) => s,
                serde_json::Value::Number(n) => n.to_string(),
                _ => return None,
            };
            Child::find(s)
        })
        .collect()
}

/// Attach to pivot.
pub fn attach(pivot_table: &str, a_col: &str, a_val: &str, b_col: &str, b_val: &str) {
    let db = super::db();
    let mut row = super::Row::new();
    row.insert(a_col.into(), a_val.into());
    row.insert(b_col.into(), b_val.into());
    db.insert(pivot_table, row);
}

/// Detach from pivot.
pub fn detach(pivot_table: &str, a_col: &str, a_val: &str, b_col: &str, b_val: &str) {
    let db = super::db();
    let rows = db.table_rows(pivot_table);
    // find matching ids then delete by rebuilding table
    let filtered: Vec<super::Row> = rows
        .into_iter()
        .filter(|r| {
            let a = r.get(a_col).and_then(|v| v.as_str()).unwrap_or("");
            let b = r.get(b_col).and_then(|v| v.as_str()).unwrap_or("");
            !(a == a_val && b == b_val)
        })
        .collect();
    db.set_table(pivot_table, filtered);
}
