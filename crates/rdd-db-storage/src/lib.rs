//! Almacenamiento KV, WAL y MVCC del motor rdd-db (hito M3).
//!
//! Módulos implementados:
//! - [`kv`]: Trait `KvEngine` + `FjallEngine` (prototipo).
//! - [`mvcc`]: Encoding de claves `[collection][doc_id][!commit_ts]` + `MvccManager`.
//! - [`wal`]: `WalEngine` (stub para M2).
//! - [`recovery`]: `replay_wal` + `RecoveryResult`.

pub mod kv;
pub mod mvcc;
pub mod recovery;
pub mod wal;

pub use kv::{FjallEngine, KvEngine};
pub use mvcc::{encode_mvcc_key, decode_mvcc_key, MvccManager};
pub use recovery::{replay_wal, RecoveryResult};
pub use wal::WalEngine;