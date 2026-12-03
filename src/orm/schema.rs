//! Schema builder (Laravel `Schema`, `Blueprint`).

use super::Database;

/// A table blueprint collecting columns.
#[derive(Default)]
pub struct Blueprint {
    pub table: String,
    pub columns: Vec<Column>,
    pub primary_key: Option<String>,
    pub indexes: Vec<String>,
    pub unique: Vec<String>,
    pub sql: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Column {
    pub name: String,
    pub column_type: String,
    pub nullable: bool,
    pub default: Option<String>,
    pub auto_increment: bool,
    pub primary: bool,
    pub unique: bool,
    pub index: bool,
}

impl Column {
    pub fn new(name: &str, column_type: &str) -> Self {
        Column {
            name: name.to_string(),
            column_type: column_type.to_string(),
            nullable: false,
            default: None,
            auto_increment: false,
            primary: false,
            unique: false,
            index: false,
        }
    }
    pub fn nullable(&mut self) -> &mut Self {
        self.nullable = true;
        self
    }
    pub fn default(&mut self, v: &str) -> &mut Self {
        self.default = Some(v.to_string());
        self
    }
    pub fn auto_increment(&mut self) -> &mut Self {
        self.auto_increment = true;
        self
    }
    pub fn primary(&mut self) -> &mut Self {
        self.primary = true;
        self
    }
    pub fn unique(&mut self) -> &mut Self {
        self.unique = true;
        self
    }
    pub fn index(&mut self) -> &mut Self {
        self.index = true;
        self
    }
}

macro_rules! col_method {
    ($name:ident, $ty:expr) => {
        pub fn $name(&mut self, name: &str) -> &mut Column {
            let c = Column::new(name, $ty);
            self.columns.push(c);
            self.columns.last_mut().unwrap()
        }
    };
}

impl Blueprint {
    pub fn new(table: &str) -> Self {
        Blueprint {
            table: table.to_string(),
            ..Default::default()
        }
    }

    // integer id primary key + auto increment
    pub fn id(&mut self) -> &mut Column {
        let mut c = Column::new("id", "INTEGER");
        c.primary = true;
        c.auto_increment = true;
        self.columns.push(c);
        self.primary_key = Some("id".into());
        self.columns.last_mut().unwrap()
    }

    pub fn increments(&mut self, name: &str) -> &mut Column {
        let mut c = Column::new(name, "INTEGER");
        c.primary = true;
        c.auto_increment = true;
        self.columns.push(c);
        self.primary_key = Some(name.into());
        self.columns.last_mut().unwrap()
    }

    col_method!(string, "VARCHAR");
    col_method!(text, "TEXT");
    col_method!(long_text, "TEXT");
    col_method!(integer, "INTEGER");
    col_method!(big_integer, "BIGINT");
    col_method!(unsigned_integer, "INTEGER");
    col_method!(big_increments, "BIGINT");
    col_method!(float, "FLOAT");
    col_method!(double, "DOUBLE");
    col_method!(decimal, "DECIMAL");
    col_method!(boolean, "BOOLEAN");
    col_method!(date, "DATE");
    col_method!(datetime, "DATETIME");
    col_method!(timestamp, "TIMESTAMP");
    col_method!(time, "TIME");
    col_method!(binary, "BLOB");
    col_method!(json, "JSON");
    col_method!(jsonb, "JSON");
    col_method!(uuid, "VARCHAR");
    col_method!(ip_address, "VARCHAR");

    pub fn enumeration(&mut self, name: &str, _values: &[&str]) -> &mut Column {
        let c = Column::new(name, "VARCHAR");
        self.columns.push(c);
        self.columns.last_mut().unwrap()
    }

    pub fn nullable_timestamps(&mut self) {
        self.timestamp("created_at").nullable();
        self.timestamp("updated_at").nullable();
    }

    /// `timestamps()` — created_at + updated_at.
    pub fn timestamps(&mut self) {
        self.nullable_timestamps();
    }

    /// `softDeletes()` — deleted_at nullable.
    pub fn soft_deletes(&mut self) {
        self.timestamp("deleted_at").nullable();
    }

    pub fn remember_token(&mut self) {
        self.string("remember_token").nullable();
    }

    /// Generate CREATE TABLE SQL (SQLite-ish; inspection only).
    pub fn to_create_sql(&self) -> String {
        let mut cols = Vec::new();
        for c in &self.columns {
            let mut def = format!("{} {}", c.name, c.column_type);
            if c.primary {
                def.push_str(" PRIMARY KEY");
            }
            if c.auto_increment {
                def.push_str(" AUTOINCREMENT");
            }
            if !c.nullable && !c.primary {
                def.push_str(" NOT NULL");
            }
            if c.unique {
                def.push_str(" UNIQUE");
            }
            if let Some(d) = &c.default {
                def.push_str(&format!(" DEFAULT {d}"));
            }
            cols.push(def);
        }
        format!(
            "CREATE TABLE IF NOT EXISTS {} ({})",
            self.table,
            cols.join(", ")
        )
    }
}

/// Schema facade.
pub struct Schema;

impl Schema {
    /// Create a table. `f(&mut Blueprint)`.
    pub fn create<F: FnOnce(&mut Blueprint)>(db: &Database, name: &str, f: F) {
        let mut bp = Blueprint::new(name);
        f(&mut bp);
        db.create_table(name);
        // ensure columns exist by touching? JSON store is schemaless; nothing else needed.
    }

    /// Drop a table.
    pub fn drop(db: &Database, name: &str) {
        db.drop_table(name);
    }

    pub fn drop_if_exists(db: &Database, name: &str) {
        db.drop_table(name);
    }

    pub fn has_table(db: &Database, name: &str) -> bool {
        db.has_table(name)
    }

    /// Rename a table.
    pub fn rename(db: &Database, from: &str, to: &str) {
        let rows = db.table_rows(from);
        db.drop_table(from);
        db.set_table(to, rows);
    }

    /// Also expose generated SQL for a table definition.
    pub fn create_sql<F: FnOnce(&mut Blueprint)>(name: &str, f: F) -> String {
        let mut bp = Blueprint::new(name);
        f(&mut bp);
        bp.to_create_sql()
    }
}
