//! Trait `KvEngine` para el motor de almacenamiento KV (§13.1).
//!
//! Módulo stub para M2. En M3 implementaremos `FjallEngine` con fjall 2.11
//! y `WalEngine` con WAL + group commit (§13.3).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use rdd_core::error::Result;

/// Motor de KV genérico. En M3: `FjallEngine` (fjall) y `WalEngine` (wrapper).
pub trait KvEngine: Send + Sync + 'static {
    /// Nombre legible del engine (RN-042).
    fn name(&self) -> &'static str;

    /// Insertar o actualizar un par clave→valor.
    fn put(&self, key: Vec<u8>, value: Vec<u8>)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + '_>>;

    /// Obtener un valor por clave. `None` si no existe.
    fn get(&self, key: Vec<u8>)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<Vec<u8>>>> + Send + '_>>;

    /// Borrar un par clave→valor. `Ok(false)` si no existía.
    fn delete(&self, key: Vec<u8>)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<bool>> + Send + '_>>;

    /// Obtener todas las claves almacenadas.
    fn keys(&self)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<Vec<u8>>>> + Send + '_>>;

    /// Tamaño aproximado en bytes de todos los datos.
    fn approx_size(&self)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<usize>> + Send + '_>>;

    /// Forzar sync (group commit, fsync).
    fn sync(&self)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + '_>>;
}

/// Motor fjall: wrapper in-memory con BTreeMap. En M3: fjall Store + WAL.
pub struct FjallEngine {
    data: Arc<Mutex<BTreeMap<Vec<u8>, Vec<u8>>>>,
}

impl FjallEngine {
    pub fn new(_collection: &str) -> Arc<Self> {
        Arc::new(Self {
            data: Arc::new(Mutex::new(BTreeMap::new())),
        })
    }
}

impl KvEngine for FjallEngine {
    fn name(&self) -> &'static str {
        "fjall"
    }

    fn put(&self, key: Vec<u8>, value: Vec<u8>)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + '_>>
    {
        let data = self.data.clone();
        std::pin::Pin::from(Box::new(async move {
            data.lock().unwrap().insert(key, value);
            Ok(())
        }))
    }

    fn get(&self, key: Vec<u8>)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<Vec<u8>>>> + Send + '_>>
    {
        let data = self.data.clone();
        std::pin::Pin::from(Box::new(async move {
            Ok(data.lock().unwrap().get(&key).cloned())
        }))
    }

    fn delete(&self, key: Vec<u8>)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<bool>> + Send + '_>>
    {
        let data = self.data.clone();
        std::pin::Pin::from(Box::new(async move {
            Ok(data.lock().unwrap().remove(&key).is_some())
        }))
    }

    fn keys(&self)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<Vec<u8>>>> + Send + '_>>
    {
        let data = self.data.clone();
        std::pin::Pin::from(Box::new(async move {
            Ok(data.lock().unwrap().keys().cloned().collect())
        }))
    }

    fn approx_size(&self)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<usize>> + Send + '_>>
    {
        let data = self.data.clone();
        std::pin::Pin::from(Box::new(async move {
            Ok(data.lock().unwrap().values().map(|v| v.len()).sum())
        }))
    }

    fn sync(&self)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + '_>>
    {
        std::pin::Pin::from(Box::new(async move { Ok(()) }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_creates_and_has_name() {
        let engine = FjallEngine::new("test");
        assert_eq!(engine.name(), "fjall");
    }

    #[test]
    fn put_and_get() {
        let engine = FjallEngine::new("test");
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            engine.put(vec![1u8], vec![2u8]).await.unwrap();
            let val = engine.get(vec![1u8]).await.unwrap();
            assert_eq!(val, Some(vec![2u8]));
        });
    }
}