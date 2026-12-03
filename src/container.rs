//! Service container (Laravel `App::bind` / `App::make` / `App::singleton`).

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

type Factory = Arc<dyn Fn(&Container) -> Arc<dyn Any + Send + Sync> + Send + Sync>;

#[derive(Clone, Default)]
pub struct Container {
    inner: Arc<RwLock<Inner>>,
}

#[derive(Default)]
struct Inner {
    bindings: HashMap<String, Factory>,
    instances: HashMap<String, Arc<dyn Any + Send + Sync>>,
    aliases: HashMap<String, String>,
}

impl Container {
    pub fn new() -> Self {
        Container::default()
    }

    /// Bind a factory under a name.
    pub fn bind<F>(&self, name: &str, factory: F)
    where
        F: Fn(&Container) -> Arc<dyn Any + Send + Sync> + Send + Sync + 'static,
    {
        let mut inner = self.inner.write().unwrap();
        inner.bindings.insert(name.to_string(), Arc::new(factory));
        inner.instances.remove(name);
    }

    /// Bind a typed factory.
    pub fn bind_typed<T, F>(&self, name: &str, factory: F)
    where
        T: Send + Sync + 'static,
        F: Fn(&Container) -> T + Send + Sync + 'static,
    {
        self.bind(name, move |c| {
            Arc::new(factory(c)) as Arc<dyn Any + Send + Sync>
        });
    }

    /// Register a singleton (factory runs once, cached).
    pub fn singleton<F>(&self, name: &str, factory: F)
    where
        F: Fn(&Container) -> Arc<dyn Any + Send + Sync> + Send + Sync + 'static,
    {
        self.bind(name, factory);
    }

    /// Register an existing instance.
    pub fn instance<T: Send + Sync + 'static>(&self, name: &str, value: Arc<T>) {
        let mut inner = self.inner.write().unwrap();
        inner
            .instances
            .insert(name.to_string(), value as Arc<dyn Any + Send + Sync>);
    }

    /// Register an alias.
    pub fn alias(&self, alias: &str, target: &str) {
        let mut inner = self.inner.write().unwrap();
        inner.aliases.insert(alias.to_string(), target.to_string());
    }

    fn resolve_name(&self, name: &str) -> String {
        let inner = self.inner.read().unwrap();
        inner
            .aliases
            .get(name)
            .cloned()
            .unwrap_or_else(|| name.to_string())
    }

    /// Resolve a named service as a concrete type.
    pub fn make<T: Send + Sync + 'static>(&self, name: &str) -> Option<Arc<T>> {
        let name = self.resolve_name(name);
        // check cached instance
        {
            let inner = self.inner.read().unwrap();
            if let Some(inst) = inner.instances.get(&name) {
                return inst.clone().downcast::<T>().ok();
            }
        }
        // build from binding
        let factory = {
            let inner = self.inner.read().unwrap();
            inner.bindings.get(&name).cloned()
        };
        if let Some(factory) = factory {
            let built = factory(self);
            // cache as singleton
            let mut inner = self.inner.write().unwrap();
            inner.instances.insert(name.clone(), built.clone());
            return built.downcast::<T>().ok();
        }
        None
    }

    /// Whether a binding exists.
    pub fn bound(&self, name: &str) -> bool {
        let name = self.resolve_name(name);
        let inner = self.inner.read().unwrap();
        inner.bindings.contains_key(&name) || inner.instances.contains_key(&name)
    }

    /// Remove a binding/instance.
    pub fn forget(&self, name: &str) {
        let mut inner = self.inner.write().unwrap();
        inner.bindings.remove(name);
        inner.instances.remove(name);
    }

    /// Re-resolve (drop cached instance).
    pub fn forget_instance(&self, name: &str) {
        let mut inner = self.inner.write().unwrap();
        inner.instances.remove(name);
    }
}
