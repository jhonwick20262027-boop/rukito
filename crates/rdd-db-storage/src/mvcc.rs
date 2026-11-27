//! MVCC (Multi-Version Concurrency Control) del motor rdd-db (§13.4).
//!
//! Encodings de clave: `[collection_id u32 BE][doc_id 16 bytes][!commit_ts u64 BE]`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use rdd_db_core::doc::Doc;
use rdd_db_core::types::Value;

/// Encodifica una clave MVCC.
pub fn encode_mvcc_key(collection: &str, doc_id: &[u8; 16], commit_ts: u64) -> Vec<u8> {
    let mut key = Vec::with_capacity(29);
    key.extend_from_slice(&(collection.len() as u32).to_be_bytes());
    key.extend_from_slice(collection.as_bytes());
    key.extend_from_slice(doc_id);
    key.extend_from_slice(&commit_ts.to_be_bytes());
    key
}

/// Decodifica una clave MVCC retornando (collection, doc_id, commit_ts).
pub fn decode_mvcc_key(key: &[u8]) -> Option<(String, [u8; 16], u64)> {
    if key.len() < 4 { return None; }
    let coll_len = u32::from_be_bytes([key[0], key[1], key[2], key[3]]) as usize;
    if key.len() < 4 + coll_len + 16 + 8 { return None; }

    let collection = String::from_utf8(key[4..4 + coll_len].to_vec()).ok()?;
    let mut doc_id = [0u8; 16];
    doc_id.copy_from_slice(&key[4 + coll_len..4 + coll_len + 16]);
    let offset = 4 + coll_len + 16;
    let mut ts_bytes = [0u8; 8];
    ts_bytes.copy_from_slice(&key[offset..offset + 8]);
    let commit_ts = u64::from_be_bytes(ts_bytes);

    Some((collection, doc_id, commit_ts))
}

/// Gestor de snapshots MVCC.
pub struct MvccManager {
    versions: Arc<Mutex<BTreeMap<String, BTreeMap<u64, Doc>>>>,
}

impl MvccManager {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            versions: Arc::new(Mutex::new(BTreeMap::new())),
        })
    }

    pub fn write_version(&self, collection: String, doc: Doc, commit_ts: u64, ready: bool) {
        let mut versions = self.versions.lock().unwrap();
        let collection_entry = versions.entry(collection).or_default();
        collection_entry.insert(commit_ts, doc);
        let _ = ready;
    }

    pub fn read_version(&self, collection: &str, commit_ts: u64) -> Option<Doc> {
        let versions = self.versions.lock().unwrap();
        let entry = versions.get(collection)?;
        entry.range(..=commit_ts).next_back().map(|(_, doc)| doc.clone())
    }

    pub fn collections(&self) -> Vec<String> {
        self.versions.lock().unwrap().keys().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_key_roundtrip() {
        let key = encode_mvcc_key("proyectos", &[0u8; 16], 42);
        let (coll, _doc, ts) = decode_mvcc_key(&key).unwrap();
        assert_eq!(coll, "proyectos");
        assert_eq!(ts, 42);
    }

    #[test]
    fn read_snapshot() {
        let mvcc = MvccManager::new();
        let doc = Doc::new(1).with(1, Value::String("test".into()));
        mvcc.write_version("col".into(), doc, 5, true);
        assert!(mvcc.read_version("col", 5).is_some());
        assert!(mvcc.read_version("col", 3).is_none());
    }
}