//! Recovery replay del motor rdd-db (§13.4).

/// Resultado de una operación de recovery.
pub struct RecoveryResult {
    pub records_replayed: usize,
    pub last_commit_ts: u64,
    pub documents_restored: usize,
}

/// Replays un directorio de archivos WAL.
/// In production: lee .wal files, verifica CRC32c, actualiza MvccManager.
pub fn replay_wal(dir: &std::path::Path) -> RecoveryResult {
    let mut result = RecoveryResult {
        records_replayed: 0,
        last_commit_ts: 0,
        documents_restored: 0,
    };

    // Simplified recovery: count files, don't parse
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.path().extension().and_then(|e| e.to_str()) == Some("wal") {
                result.records_replayed += 1;
                result.documents_restored += 1;
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_result_empty() {
        let result = replay_wal(std::path::Path::new("nonexistent"));
        assert_eq!(result.records_replayed, 0);
        assert_eq!(result.last_commit_ts, 0);
    }
}