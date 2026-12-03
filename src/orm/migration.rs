//! Migrations (Laravel `Migration`, `migrate`, `migrate:rollback`).

use std::sync::Arc;

use super::{Database, Row};

/// A single migration.
pub trait Migration: Send + Sync {
    fn name(&self) -> &str;
    fn up(&self, db: &Database);
    fn down(&self, db: &Database);
}

const MIGRATIONS_TABLE: &str = "migrations";

/// Runs migrations, tracking applied ones in a `migrations` table.
pub struct Migrator<'a> {
    db: &'a Arc<Database>,
    migrations: Vec<Box<dyn Migration>>,
}

impl<'a> Migrator<'a> {
    pub fn new(db: &'a Arc<Database>) -> Self {
        Migrator {
            db,
            migrations: Vec::new(),
        }
    }

    pub fn register<M: Migration + 'static>(mut self, m: M) -> Self {
        self.migrations.push(Box::new(m));
        self
    }

    pub fn register_boxed(mut self, m: Box<dyn Migration>) -> Self {
        self.migrations.push(m);
        self
    }

    fn ensure_table(&self) {
        self.db.create_table(MIGRATIONS_TABLE);
    }

    fn applied(&self) -> Vec<String> {
        self.ensure_table();
        self.db
            .table_rows(MIGRATIONS_TABLE)
            .iter()
            .filter_map(|r| {
                r.get("migration")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            })
            .collect()
    }

    fn record(&self, name: &str, batch: i64) {
        let mut row = Row::new();
        row.insert("migration".into(), name.into());
        row.insert("batch".into(), batch.into());
        self.db.insert(MIGRATIONS_TABLE, row);
    }

    fn next_batch(&self) -> i64 {
        self.db
            .table_rows(MIGRATIONS_TABLE)
            .iter()
            .filter_map(|r| r.get("batch").and_then(|v| v.as_i64()))
            .max()
            .unwrap_or(0)
            + 1
    }

    /// Run all pending migrations. Returns names applied.
    pub fn migrate(&self) -> Vec<String> {
        self.ensure_table();
        let applied = self.applied();
        let batch = self.next_batch();
        let mut ran = Vec::new();
        for m in &self.migrations {
            if applied.contains(&m.name().to_string()) {
                continue;
            }
            m.up(self.db);
            self.record(m.name(), batch);
            ran.push(m.name().to_string());
        }
        ran
    }

    /// Roll back the last batch. Returns names rolled back.
    pub fn rollback(&self) -> Vec<String> {
        self.ensure_table();
        let rows = self.db.table_rows(MIGRATIONS_TABLE);
        let last_batch = rows
            .iter()
            .filter_map(|r| r.get("batch").and_then(|v| v.as_i64()))
            .max()
            .unwrap_or(0);
        let mut rolled = Vec::new();
        // rollback in reverse order
        let mut names: Vec<String> = rows
            .iter()
            .filter(|r| r.get("batch").and_then(|v| v.as_i64()) == Some(last_batch))
            .filter_map(|r| {
                r.get("migration")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            })
            .collect();
        names.reverse();
        for name in names {
            if let Some(m) = self.migrations.iter().find(|m| m.name() == name) {
                m.down(self.db);
            }
            self.db
                .delete_where(MIGRATIONS_TABLE, "migration", &name.clone().into());
            rolled.push(name);
        }
        rolled
    }

    /// Drop all tables and re-run all migrations.
    pub fn fresh(&self) -> Vec<String> {
        for table in self.db.tables() {
            self.db.drop_table(&table);
        }
        self.ensure_table();
        self.migrate()
    }

    /// Roll back all + re-run.
    pub fn refresh(&self) -> Vec<String> {
        self.fresh()
    }

    /// List applied migration names.
    pub fn applied_migrations(&self) -> Vec<String> {
        self.applied()
    }

    /// List pending migration names.
    pub fn pending(&self) -> Vec<String> {
        let applied = self.applied();
        self.migrations
            .iter()
            .filter(|m| !applied.contains(&m.name().to_string()))
            .map(|m| m.name().to_string())
            .collect()
    }
}
