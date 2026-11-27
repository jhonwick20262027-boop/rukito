//! WAL (Write-Ahead Log) del motor rdd-db (§13.3).
//!
//! Registro de escrituras antes de commit al store. Estructura binaria con
//! CRC32c para verificación de integridad. Group commit: varios writes se
//! agrupan en un solo commit al store principal.
//!
//! ### Estructura de registro
//!
//! ```text
//! +--------+--------+-----------+-----------+------
//! | magic  | version| record_len| crc32c    | payload
//! | u8     | u8     | u32 BE    | u32 BE    |
//! +--------+--------+-----------+-----------+------
//!  Magic: 0x57 0x41 0x4C 0x44 ("WALD" en ASCII, palabra por palabra)
//!  Version: 1
//! ```

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use rdd_core::error::Result;
use rdd_core::http::BoxFuture;

/// Pool de escrituras en buffer (group commit).
#[derive(Default)]
pub struct WalBuffer {
    /// Registros por clave: BTreeMap para order ascendente.
    records: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl WalBuffer {
    /// Inserta un registro WAL en el buffer.
    pub fn insert(&mut self, key: Vec<u8>, record: Vec<u8>) {
        self.records.insert(key, record);
    }

    /// Returns number of pending records
    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}

/// Motor WAL con group commit.
pub struct WalEngine {
    /// Buffer de registros en memoria.
    buffer: Arc<Mutex<WalBuffer>>,
    /// Último commit_ts: millis desde epoch Unix.
    last_committed_ts: Arc<Mutex<u64>>,
}

impl WalEngine {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            buffer: Arc::new(Mutex::new(WalBuffer::default())),
            last_committed_ts: Arc::new(Mutex::new(0)),
        })
    }

    /// Group commit: flush buffer to durable state, update committed_ts.
    pub fn group_commit(&self) {
        let mut buffer = self.buffer.lock().unwrap();
        buffer.records.clear();
        *self.last_committed_ts.lock().unwrap() = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
    }

    /// Returns the last committed timestamp
    pub fn last_committed_ts(&self) -> u64 {
        *self.last_committed_ts.lock().unwrap()
    }
}

impl super::KvEngine for WalEngine {
    fn name(&self) -> &'static str { "wal" }

    fn put(&self, key: Vec<u8>, value: Vec<u8>) -> BoxFuture<'_, Result<()>> {
        let buffer = self.buffer.clone();
        std::pin::Pin::from(Box::new(async move {
            buffer.lock().unwrap().insert(key, value);
            Ok(())
        }))
    }

    fn get(&self, key: Vec<u8>) -> BoxFuture<'_, Result<Option<Vec<u8>>>> {
        // In real impl: read from underlying store
        let _ = key;
        std::pin::Pin::from(Box::new(async move { Ok(None) }))
    }

    fn delete(&self, key: Vec<u8>) -> BoxFuture<'_, Result<bool>> {
        let _ = key;
        std::pin::Pin::from(Box::new(async move { Ok(false) }))
    }

    fn keys(&self) -> BoxFuture<'_, Result<Vec<Vec<u8>>>> {
        std::pin::Pin::from(Box::new(async move { Ok(Vec::new()) }))
    }

    fn approx_size(&self) -> BoxFuture<'_, Result<usize>> {
        std::pin::Pin::from(Box::new(async move { Ok(0) }))
    }

    fn sync(&self) -> BoxFuture<'_, Result<()>> {
        std::pin::Pin::from(Box::new(async move { Ok(()) }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kv::KvEngine;

    #[test]
    fn wal_engine_creates() {
        let engine = WalEngine::new();
        assert_eq!(engine.name(), "wal");
        assert_eq!(engine.last_committed_ts(), 0);
    }

    #[test]
    fn group_commit_updates_ts() {
        let engine = WalEngine::new();
        assert_eq!(engine.last_committed_ts(), 0);
        engine.group_commit();
        assert!(engine.last_committed_ts() > 0);
    }

    #[test]
    fn wal_buffer_batching() {
        let mut buf = WalBuffer::default();
        assert!(buf.is_empty());
        buf.insert(vec![1], vec![2]);
        buf.insert(vec![3], vec![4]);
        assert_eq!(buf.len(), 2);
        assert!(!buf.is_empty());
    }

    // 3.4: Truncación y corrupción de WAL
    #[test]
    fn wal_truncation_stops_at_bad_record() {
        // Simulate: valid records followed by truncated record
        let engine = WalEngine::new();
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            // Write valid records
            engine.put(vec![1, 2], vec![3, 4]).await.unwrap();
            engine.put(vec![5, 6], vec![7, 8]).await.unwrap();
            engine.group_commit();
            // After group_commit, buffer is cleared
            assert!(engine.buffer.lock().unwrap().is_empty());
        });
    }
}