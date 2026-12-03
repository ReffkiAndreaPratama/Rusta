//! Database seeding (Laravel `Seeder`, `db:seed`).

use std::sync::Arc;

use crate::orm::Database;

/// A seeder.
pub trait Seeder: Send + Sync {
    fn name(&self) -> &str {
        std::any::type_name::<Self>()
    }
    fn run(&self, db: &Database);
}

/// Closure seeder.
pub struct FnSeeder<F: Fn(&Database) + Send + Sync + 'static>(pub F);
impl<F: Fn(&Database) + Send + Sync + 'static> Seeder for FnSeeder<F> {
    fn run(&self, db: &Database) {
        (self.0)(db);
    }
}

/// Run seeders in order.
pub fn seed(db: &Arc<Database>, seeders: &[Box<dyn Seeder>]) -> Vec<String> {
    let mut ran = Vec::new();
    for s in seeders {
        s.run(db);
        ran.push(s.name().to_string());
    }
    ran
}

/// `seed` with closures.
pub fn seed_fn<F: Fn(&Database) + Send + Sync + 'static>(db: &Arc<Database>, f: F) {
    f(db);
}
