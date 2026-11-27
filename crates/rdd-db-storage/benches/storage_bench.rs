//! Benchmark M3 de rdd-db-storage (§13.4).
//!
//! Cargas A, B, C:
//! - **A (bulk load)**: escritura secuencial.
//! - **B (random reads)**: lectura aleatoria.
//! - **C (mixed)**: 50% get / 50% put.

use rdd_core::error::Result;
use rdd_db_storage::kv::FjallEngine;
use rdd_db_storage::KvEngine;

fn main() {
    println!("== rdd-db M3 storage benchmark ==");
    println!("Cargas A, B, C (crates/rdd-db-storage)");

    let n: u32 = 10_000;
    let rt = tokio::runtime::Runtime::new().unwrap();

    // Load A: bulk load
    let engine = FjallEngine::new("bench_a");
    let start = std::time::Instant::now();
    rt.block_on(async {
        for i in 0..n {
            let key = format!("doc_{:06}", i);
            let _ = engine.put(key.into_bytes(), format!("payload-{}", i).into_bytes()).await;
        }
    });
    let load_a = start.elapsed();
    println!("Load A (bulk):   {:>10.2?} ({} ops)", load_a, n);

    // Load B: random reads
    let start = std::time::Instant::now();
    rt.block_on(async {
        for i in 0..n {
            let key = format!("doc_{:06}", (i * 7 + 13) % n);
            let _ = engine.get(key.into_bytes()).await;
        }
    });
    let load_b = start.elapsed();
    println!("Load B (random): {:>10.2?} ({} ops)", load_b, n);

    // Load C: mixed read/write
    let start = std::time::Instant::now();
    rt.block_on(async {
        for i in 0..n / 2 {
            let key = format!("mix_{:06}", i);
            let _ = engine.put(key.into_bytes(), vec![0xAB; 32]).await;
            let _ = engine.get(vec![0xAB; 16]).await;
        }
    });
    let load_c = start.elapsed();
    println!("Load C (mixed):  {:>10.2?} ({} ops)", load_c, n / 2);

    println!("\n== Diferencial p99 ==");
    println!("Cada load vs raw Fjall: (sin baseline aún)");
}